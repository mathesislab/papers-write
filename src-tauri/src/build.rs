//! Builds: a saved Markdown document made into a PDF by texmark (Build), and a marked-up PDF of it against an earlier
//! version (Marked-up PDF…): the earlier text and the current one each converted to LaTeX by texmark, compared by
//! latexdiff, compiled by latexmk.
//!
//! A Markdown document of a project whose `write.toml` says `engine = "quarto"`, and any `.qmd`, is built by Quarto
//! instead (`quarto render --to pdf`, the LaTeX kept, no TeX package installed or updated by a build). Quarto writes
//! `name.tex` (and, when LaTeX fails, `name.log`) beside the document: they are moved into the build folder, and a
//! `name.tex` that is there before the build (not Quarto's) stops it. Code cells run as Quarto runs them, without a
//! time limit; caching them is the document's (`execute: freeze: auto`).
//!
//! A Markdown document whose front matter says `marp: true` (a deck of Marp slides) is built by the Marp CLI, whatever
//! its project's engine: `marp --pdf --allow-local-files`, the PDF in the build folder (`build/name.pdf`), what Marp said
//! kept as its log (`build/name.log`). Marp has no marked-up PDF.
//!
//! A LaTeX document (`name.tex`) is built by latexmk itself, in its folder, with `-outdir` the build folder (as texmark's, so
//! `build/name.pdf` and `build/name.log`) and `-file-line-error`, so that the log's errors are `file:line:` and
//! the ones in the document are lines of the editor's text. Its marked-up PDF is latexdiff of the earlier `.tex` and
//! the current one (no texmark), compiled by latexmk in the folder with its output in `build/diff/`.
//!
//! Where things land: in the build folder of the document's project (`build` of `write.toml`, relative to the
//! project's folder), else in `build/` beside the document. Called `build/` below. For the document `name.md`: texmark's `build/name.tex`, `build/name.pdf` and `build/name.log`
//! (its folder holds the journal's class files and the bibliography too); for the marked-up PDF `build/diff/old/`
//! (the earlier text as LaTeX), `build/diff/new/` (the current text, built, and `diff.tex` with what latexmk makes of
//! it) and the PDF `build/diff/name-diff-<earlier>.pdf`.
//!
//! One build per document at a time: a request that comes while one runs waits for it, then runs once more (several
//! waiting are one). The page is told only the status (`build-status`): building, done (the time), failed with the
//! first errors of the LaTeX log. The page writes the document before it asks.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, EventTarget, Manager, Webview};
use tauri_plugin_dialog::DialogExt;
use write_core::profiles::{Profile, Run};
use write_core::project;

use crate::documents;
// the git helpers live in `git`; `exchange` reaches them through here
pub(crate) use crate::git::{Revision, git_show};
use crate::git;

/// The most errors of a LaTeX log that are kept.
const MAX_ERRORS: usize = 20;

/// The builds going on, by document.
#[derive(Default)]
pub struct Builds(Mutex<HashMap<PathBuf, Queue>>);

#[derive(Default)]
struct Queue {
    /// a build of the document is going on
    running: bool,
    /// what is to run once it ends
    pending: Option<Job>,
}

#[derive(Clone, Debug, PartialEq)]
enum Job {
    /// the document built to the output `to` (a format: `pdf`, `revealjs`, Marp's `html`)
    Build { show: bool, to: String },
    Diff(Earlier),
    /// a build profile's command, run in its project's folder (`profiles.rs`)
    Profile { profile: Profile, root: PathBuf, show: bool },
}

/// The earlier version of a marked-up PDF.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Earlier {
    /// a tag or commit of the document's git repository (`label` names it in the PDF's name)
    Git { rev: String, label: String },
    /// another file
    File { path: String },
}

/// What a document is built by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Markdown (`.md`, `.markdown`) by texmark
    Texmark,
    /// Markdown by Quarto: a `.qmd`, or the project's `engine = "quarto"`
    Quarto,
    /// Markdown slides by the Marp CLI: `marp: true` in the front matter
    Marp,
    /// LaTeX (`.tex`) by latexmk
    Latex,
}

/// What builds the document `path`, by its extension and its project; none for one that cannot be built.
pub fn kind_of(path: &Path) -> Option<Kind> {
    if write_core::files::is_markdown(path) {
        if is_marp(path) {
            return Some(Kind::Marp);
        }
        return Some(match project::engine_of(path) {
            project::Engine::Texmark => Kind::Texmark,
            project::Engine::Quarto => Kind::Quarto,
        });
    }
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("tex")).then_some(Kind::Latex)
}

/// Whether the Markdown document `path` is a deck of Marp slides: `marp: true` in its front matter (read from the
/// start of the file; none when it cannot be read).
fn is_marp(path: &Path) -> bool {
    use std::io::Read;
    let mut head = Vec::new();
    let read = fs::File::open(path).and_then(|f| f.take(4096).read_to_end(&mut head));
    read.is_ok() && marp_front(&String::from_utf8_lossy(&head))
}

/// Whether `text` begins with a front matter that says `marp: true`.
fn marp_front(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("---").and_then(|r| r.trim_start_matches([' ', '\t']).strip_prefix('\n').or_else(|| r.trim_start_matches([' ', '\t']).strip_prefix("\r\n"))) else {
        return false;
    };
    for line in rest.lines() {
        let line = line.trim_end();
        if line == "---" || line == "..." {
            return false;
        }
        if let Some(value) = line.strip_prefix("marp:") {
            return value.trim().trim_matches(['"', '\'']) == "true";
        }
    }
    false
}

/// An error of a LaTeX log: a line that starts with `! ` or, with `-file-line-error`, `file:line: `, and the line of
/// the `.tex` it was found at.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LatexError {
    pub message: String,
    pub line: Option<u32>,
    /// the file the log names (with `-file-line-error`)
    pub file: Option<String>,
    /// the line is one of the document the window shows (a LaTeX document's own, not an input file's, nor a
    /// Markdown document's converted one)
    pub here: bool,
    /// the text of the line at the error, as the log shows it
    pub context: Option<String>,
    /// for a Markdown document's build: the line of the Markdown the `.tex` line was matched to (none when no
    /// line is clearly the one; texmark keeps no source map)
    pub md_line: Option<u32>,
}

/// What a build came to, told to the page as `build-status`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Status {
    /// "build" or "diff"
    pub what: &'static str,
    /// "building", "done" or "failed"
    pub state: &'static str,
    pub seconds: Option<f64>,
    /// the PDF, when there is one
    pub pdf: Option<String>,
    /// the output made when it is no PDF (an HTML page, slides, a PowerPoint file)
    pub output: Option<String>,
    /// the LaTeX log
    pub log: Option<String>,
    pub errors: Vec<LatexError>,
    /// what went wrong where the log does not say (no texmark, a command that failed)
    pub message: Option<String>,
}

// ---- the tools

/// The folders searched for the tools, after PATH: a GUI app has hardly any PATH, and texmark is a Python script of
/// conda or pip, latexmk and pdflatex are in MacTeX's.
fn extra_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = [
        "/Library/TeX/texbin",
        "/opt/homebrew/bin",
        "/opt/homebrew/Caskroom/miniforge/base/bin",
        "/usr/local/bin",
        "/Applications/quarto/bin",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join("miniforge3/bin"));
        // npm's global commands (the Marp CLI) of nvm's Node versions, the newest first
        let mut nodes: Vec<PathBuf> = fs::read_dir(home.join(".nvm/versions/node")).into_iter().flatten().flatten().map(|e| e.path().join("bin")).collect();
        nodes.sort_by_key(|p| std::cmp::Reverse(version_of(p)));
        dirs.extend(nodes);
        dirs.push(home.join(".npm-global/bin"));
    }
    dirs
}

/// The version in a path of nvm's (`…/v24.22.1/bin`), to sort them: its numbers.
fn version_of(path: &Path) -> Vec<u32> {
    let name = path.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    name.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for dir in extra_dirs() {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// PATH for the commands run: the folders searched, so texmark finds pandoc and its filters and the engine.
pub(crate) fn search_path(extra: Option<&Path>) -> OsString {
    let mut dirs = search_dirs();
    if let Some(dir) = extra {
        dirs.insert(0, dir.to_path_buf());
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The first of `dirs` that holds the file `name`.
fn find_in(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().map(|d| d.join(name)).find(|p| p.is_file())
}

/// The tool to run: the file the settings name for it (an error when it is not a file), else as found.
pub(crate) fn find_tool(name: &str) -> Result<PathBuf, String> {
    chosen(crate::settings::get().tool(name), name, || found_tool(name))
}

/// `set`, the file the settings name for the tool `name`, if there is one; else what `found` gives.
fn chosen(set: Option<PathBuf>, name: &str, found: impl FnOnce() -> Result<PathBuf, String>) -> Result<PathBuf, String> {
    match set {
        Some(path) if path.is_file() => Ok(path),
        Some(path) => Err(format!("{name}: {} (set in Settings) is not a file", path.display())),
        None => found(),
    }
}

/// The tool as it is found without the settings: on PATH, else in the folders searched.
pub(crate) fn found_tool(name: &str) -> Result<PathBuf, String> {
    find_in(name, &search_dirs()).ok_or_else(|| match name {
        "texmark" => "texmark is not installed (pip install texmark); it was not found on PATH, in /opt/homebrew/Caskroom/miniforge/base/bin or ~/.local/bin".to_string(),
        "latexmk" | "latexdiff" | "pdflatex" => format!("{name} was not found: install MacTeX (https://tug.org/mactex/), which has it in /Library/TeX/texbin"),
        "pandoc" => "pandoc is not installed: brew install pandoc".to_string(),
        "quarto" => "Quarto is not installed: https://quarto.org/docs/get-started/ (or brew install --cask quarto)".to_string(),
        "marp" => "The Marp CLI is not installed: npm install -g @marp-team/marp-cli (https://github.com/marp-team/marp-cli)".to_string(),
        _ => format!("{name} was not found"),
    })
}

// ---- the commands, and what is read of their output

/// The arguments of texmark: `input` (relative to where it runs) to LaTeX and, with `pdf`, to a PDF; `tex` the
/// name of the LaTeX file, if not `<build>/<input's name>.tex`.
fn texmark_args(input: &str, build: &str, tex: Option<&str>, pdf: bool) -> Vec<String> {
    let mut args = vec![input.to_string(), "-d".to_string(), build.to_string()];
    if let Some(tex) = tex {
        args.extend(["--tex".to_string(), tex.to_string()]);
    }
    if pdf {
        args.push("--pdf".to_string());
    }
    args
}

/// The arguments of `quarto render`: `input` (relative to where it runs) to `to` (`pdf`, `latex`) in `outdir`, the
/// LaTeX kept, and no TeX package installed or updated by the build (Quarto's default is to run tlmgr).
fn quarto_args(input: &str, to: &str, outdir: &str) -> Vec<String> {
    ["render", input, "--to", to, "--output-dir", outdir, "-M", "keep-tex:true", "-M", "latex-auto-install:false"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// The arguments of latexmk for `diff.tex`, the job named `job` (so that the PDF is `<job>.pdf`), with `engine`
/// (`-pdf`, `-lualatex`, `-xelatex`). `-f` goes on after an error: a PDF with what could be set is better than none.
fn latexmk_args(job: &str, engine: &str) -> Vec<String> {
    [engine, "-f", "-interaction=nonstopmode"]
        .iter()
        .map(|s| s.to_string())
        .chain([format!("-jobname={job}"), "diff.tex".to_string()])
        .collect()
}

/// The arguments of latexmk for the LaTeX document `source` (relative to where it runs): its PDF and log in `outdir`,
/// the errors as `file:line:`. With `force`, it goes on after an error (a PDF with what could be set is better than
/// none); `job` names the output, else it is the source's name.
fn latexmk_document_args(source: &str, outdir: &str, job: Option<&str>, force: bool) -> Vec<String> {
    let mut args: Vec<String> = ["-pdf", "-interaction=nonstopmode", "-file-line-error"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if force {
        args.push("-f".into());
    }
    args.push(format!("-outdir={outdir}"));
    if let Some(job) = job {
        args.push(format!("-jobname={job}"));
    }
    args.push(source.to_string());
    args
}

/// The arguments of latexdiff; `--flatten` when the LaTeX reads other files.
fn latexdiff_args(old: &str, new: &str, flatten: bool) -> Vec<String> {
    let mut args = Vec::new();
    if flatten {
        args.push("--flatten".to_string());
    }
    args.extend([old.to_string(), new.to_string()]);
    args
}

fn needs_flatten(tex: &str) -> bool {
    tex.lines().any(|l| {
        let l = l.trim_start();
        !l.starts_with('%') && (l.contains("\\input{") || l.contains("\\include{"))
    })
}

/// A name for a file made of what names an earlier version: letters, digits, `-` and `_` kept, the rest `_`.
fn safe_label(label: &str) -> String {
    let s: String = label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() { "earlier".into() } else { s }
}

/// A line of a log of `-file-line-error`: `./paper.tex:42: Undefined control sequence.` as file, line and message.
fn file_line_error(line: &str) -> Option<(&str, u32, &str)> {
    let (file, rest) = line.split_once(':')?;
    if file.is_empty() || file.contains(char::is_whitespace) || !file.contains('.') {
        return None;
    }
    let (digits, message) = rest.split_once(": ")?;
    Some((file, digits.parse().ok()?, message.trim()))
}

/// The errors of a LaTeX log: each line that starts with `! ` or is `file:line: message` (`-file-line-error`), with
/// the line number and text of the `l.<n> ` line that follows it (within a few lines, before another error). The same
/// error twice is one.
fn parse_log_errors(log: &str) -> Vec<LatexError> {
    let lines: Vec<&str> = log.lines().collect();
    let mut errors: Vec<LatexError> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let located = file_line_error(line);
        let Some(message) = line.strip_prefix("! ").or(located.map(|(_, _, m)| m)) else {
            continue;
        };
        let mut error = LatexError {
            message: message.trim().to_string(),
            line: located.map(|(_, n, _)| n),
            file: located.map(|(f, _, _)| f.trim_start_matches("./").to_string()),
            here: false,
            context: None,
            md_line: None,
        };
        for next in lines.iter().skip(i + 1).take(8) {
            if next.starts_with("! ") || file_line_error(next).is_some() {
                break;
            }
            if let Some(rest) = next.strip_prefix("l.") {
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(n) = digits.parse() {
                    error.line.get_or_insert(n);
                    let text = rest[digits.len()..].trim();
                    if !text.is_empty() {
                        error.context = Some(text.to_string());
                    }
                    break;
                }
            }
        }
        if !errors.contains(&error) {
            errors.push(error);
        }
        if errors.len() == MAX_ERRORS {
            break;
        }
    }
    errors
}

/// The last lines of what a command printed to stderr (or else stdout), for a message.
fn tail(bytes: &[u8], stdout: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = if text.trim().is_empty() {
        String::from_utf8_lossy(stdout)
    } else {
        text
    };
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(6)..].join("\n")
}

// ---- running

fn run(program: &Path, args: &[String], cwd: &Path) -> Result<std::process::Output, String> {
    Command::new(program)
        .args(args)
        .current_dir(cwd)
        .env("PATH", search_path(program.parent()))
        // what is said is read, not shown in a terminal (Quarto colours it otherwise)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{}: {e}", program.display()))
}

/// A command that must succeed: its output, else what it said.
fn run_ok(program: &Path, args: &[String], cwd: &Path) -> Result<std::process::Output, String> {
    let out = run(program, args, cwd)?;
    if out.status.success() {
        Ok(out)
    } else {
        let name = program.file_name().unwrap_or_default().to_string_lossy();
        Err(format!(
            "{name} failed:\n{}",
            tail(&out.stderr, &out.stdout)
        ))
    }
}

fn s(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn modified_since(path: &Path, start: SystemTime) -> bool {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t >= start)
}

/// The PDF a build leaves: after a success the one there, made now or left as it was (latexmk with nothing to do
/// does not write it again); after a failure only one made now, not an earlier one.
fn built_pdf(ok: bool, pdf: &Path, start: SystemTime) -> Option<String> {
    let there = if ok { pdf.is_file() } else { modified_since(pdf, start) };
    there.then(|| s(pdf))
}

/// The status of an ended build: the log's errors (as long as the log is of this build), and its PDF (`built_pdf`).
fn finish(
    what: &'static str,
    ok: bool,
    log: &Path,
    pdf: &Path,
    start: SystemTime,
    took: Duration,
    message: Option<String>,
) -> Status {
    let log_text = if modified_since(log, start) {
        fs::read_to_string(log).ok()
    } else {
        None
    };
    let errors = log_text
        .as_deref()
        .map(parse_log_errors)
        .unwrap_or_default();
    Status {
        what,
        state: if ok { "done" } else { "failed" },
        seconds: Some(took.as_secs_f64()),
        pdf: built_pdf(ok, pdf, start),
        log: log_text.is_some().then(|| s(log)),
        message: if ok || !errors.is_empty() {
            None
        } else {
            message
        },
        errors,
        output: None,
    }
}

fn failed(what: &'static str, message: String) -> Status {
    Status {
        what,
        state: "failed",
        message: Some(message),
        ..Default::default()
    }
}

/// `file` (a LaTeX document) into `build/` beside it by latexmk; the errors of the document's own lines are marked
/// `here`.
fn run_latex_build(file: &Path) -> Status {
    let (Some(folder), Some(name), Some(stem)) = (file.parent(), file.file_name(), file.file_stem()) else {
        return failed("build", format!("{}: not a file", file.display()));
    };
    let latexmk = match find_tool("latexmk") {
        Ok(t) => t,
        Err(e) => return failed("build", e),
    };
    let (start, clock) = (SystemTime::now() - Duration::from_secs(1), Instant::now());
    let (name, stem) = (name.to_string_lossy(), stem.to_string_lossy());
    let build = project::build_dir_of(file);
    let out = run(&latexmk, &latexmk_document_args(&name, &s(&build), None, false), folder);
    let took = clock.elapsed();
    let (log, pdf) = (build.join(format!("{stem}.log")), build.join(format!("{stem}.pdf")));
    match out {
        Ok(out) => {
            let mut status = finish(
                "build",
                out.status.success(),
                &log,
                &pdf,
                start,
                took,
                Some(format!("latexmk failed:\n{}", tail(&out.stderr, &out.stdout))),
            );
            mark_here(&mut status, &name);
            status
        }
        Err(e) => failed("build", e),
    }
}

/// The errors of a texmark build with the line of the Markdown they came from (`md_line`): the `.tex` line at the error
/// (the text of `tex`, else the log's context) matched against the lines of `markdown`
/// (`write_core::srcmap::markdown_line`).
fn mark_markdown_lines(errors: &mut [LatexError], markdown: &str, tex: &str) {
    let tex_lines: Vec<&str> = tex.lines().collect();
    for e in errors {
        let Some(n) = e.line else { continue };
        let text = tex_lines.get((n as usize).wrapping_sub(1)).copied().or(e.context.as_deref());
        // a line that cannot be matched: the error without it, the build's status kept
        e.md_line = text.and_then(|t| papers_guard::isolated(format!("the build error at line {n}"), || write_core::srcmap::markdown_line(markdown, t)).flatten());
    }
}

/// The errors at lines of the file `name` marked `here`.
fn mark_here(status: &mut Status, name: &str) {
    for e in &mut status.errors {
        e.here = e.file.as_deref() == Some(name) && e.line.is_some();
    }
}

/// `file` built to the output `to` (one of `outputs_of`): a PDF into its build folder, another output (Quarto's HTML,
/// Marp's HTML or PowerPoint) where its tool puts it. texmark and latexmk make PDFs only.
pub fn run_build_to(file: &Path, to: &str) -> Status {
    match kind_of(file) {
        Some(Kind::Latex) => run_latex_build(file),
        Some(Kind::Quarto) => run_quarto_build(file, to),
        Some(Kind::Marp) => run_marp_build(file, to),
        _ => run_texmark_build(file),
    }
}

/// The outputs `file` can be built to, the first its default: Quarto's formats of its front matter (a PDF without
/// any), Marp's PDF, HTML and PowerPoint, else a PDF.
pub fn outputs_of(file: &Path) -> Vec<String> {
    match kind_of(file) {
        Some(Kind::Quarto) => {
            let formats = fs::read_to_string(file).map(|t| write_core::frontmatter::formats(&t)).unwrap_or_default();
            if formats.is_empty() { vec!["pdf".into()] } else { formats }
        }
        Some(Kind::Marp) => ["pdf", "html", "pptx"].map(String::from).to_vec(),
        _ => vec!["pdf".into()],
    }
}

/// The file extension of what the format `format` makes: an extension's format by the one it is made from
/// (`talk-revealjs`: `revealjs`, an HTML page).
pub fn extension_of(format: &str) -> &'static str {
    match format.rsplit('-').next().unwrap_or(format) {
        "pdf" | "beamer" | "typst" => "pdf",
        "pptx" => "pptx",
        "docx" => "docx",
        "odt" => "odt",
        "epub" => "epub",
        "latex" => "tex",
        "gfm" | "commonmark" | "markdown" => "md",
        _ => "html",
    }
}

/// The output chosen for `file` in the Build menu, if it can still make it; else its first.
fn output_chosen(app: &AppHandle, file: &Path) -> String {
    let outputs = outputs_of(file);
    let chosen = crate::projects::with_saved(app, |saved| saved.outputs.get(file).cloned());
    chosen.filter(|c| outputs.contains(c)).unwrap_or_else(|| outputs[0].clone())
}

/// The outputs of a document, and the one Build makes.
#[derive(Serialize)]
pub struct Outputs {
    pub outputs: Vec<String>,
    pub chosen: String,
}

/// The outputs the page's document can be built to (the Build menu).
#[papers_guard::command]
pub fn build_outputs(window: Webview) -> Result<Outputs, String> {
    let file = document_of(&window)?;
    let chosen = output_chosen(window.app_handle(), &file);
    Ok(Outputs { outputs: outputs_of(&file), chosen })
}

/// The output Build makes of the page's document, chosen in the Build menu.
#[papers_guard::command]
pub fn set_build_output(window: Webview, to: String) -> Result<Outputs, String> {
    let file = document_of(&window)?;
    crate::projects::with_saved(window.app_handle(), |saved| saved.outputs.insert(file.clone(), to));
    build_outputs(window)
}

/// An output that is no PDF opened in its own app (the browser for HTML): Build ▸ Show Output, Open in Browser.
#[papers_guard::command]
pub fn open_output(path: String) -> Result<(), String> {
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| format!("{path}: {e}"))
}

/// What a build of an output that is no PDF came to: done when the command succeeded and wrote `output` now.
fn finish_output(ok: bool, output: &Path, start: SystemTime, took: Duration, message: String) -> Status {
    let made = ok && modified_since(output, start);
    Status {
        what: "build",
        state: if made { "done" } else { "failed" },
        seconds: Some(took.as_secs_f64()),
        output: made.then(|| s(output)),
        message: (!made).then_some(message),
        ..Default::default()
    }
}

/// `file` (a Markdown document) into its build folder by Quarto, to a PDF; its LaTeX, and the log of a failure, moved
/// there from beside the document.
fn run_quarto_build(file: &Path, to: &str) -> Status {
    let (Some(folder), Some(name), Some(stem)) = (file.parent(), file.file_name(), file.file_stem()) else {
        return failed("build", format!("{}: not a file", file.display()));
    };
    let (name, stem) = (name.to_string_lossy(), stem.to_string_lossy());
    let quarto = match find_tool("quarto") {
        Ok(t) => t,
        Err(e) => return failed("build", e),
    };
    // an output that is no PDF (HTML, reveal.js slides): rendered beside the document, where Quarto puts it and where
    // its images are found from
    if extension_of(to) != "pdf" {
        let output = folder.join(format!("{stem}.{}", extension_of(to)));
        let (start, clock) = (SystemTime::now() - Duration::from_secs(1), Instant::now());
        let args: Vec<String> = ["render", &name, "--to", to].iter().map(|s| s.to_string()).collect();
        return match run(&quarto, &args, folder) {
            Ok(out) => finish_output(out.status.success(), &output, start, clock.elapsed(), format!("quarto failed:\n{}", tail(&out.stderr, &out.stdout))),
            Err(e) => failed("build", e),
        };
    }
    // what Quarto writes beside the document
    let (tex_here, log_here, aux_here) = (folder.join(format!("{stem}.tex")), folder.join(format!("{stem}.log")), folder.join(format!("{stem}.aux")));
    if tex_here.exists() {
        return failed(
            "build",
            format!("{}: Quarto writes this file as it builds {name}, over the one there: rename or move it", tex_here.display()),
        );
    }
    let build = project::build_dir_of(file);
    let (start, clock) = (SystemTime::now() - Duration::from_secs(1), Instant::now());
    let out = run(&quarto, &quarto_args(&name, to, &s(&build)), folder);
    let took = clock.elapsed();
    let (tex, log, pdf) = (build.join(format!("{stem}.tex")), build.join(format!("{stem}.log")), build.join(format!("{stem}.pdf")));
    for (here, there) in [(&tex_here, &tex), (&log_here, &log)] {
        if modified_since(here, start) {
            let _ = fs::create_dir_all(&build).and_then(|()| fs::rename(here, there));
        }
    }
    if modified_since(&aux_here, start) {
        let _ = fs::remove_file(&aux_here);
    }
    match out {
        Ok(out) => {
            let mut status = finish("build", out.status.success(), &log, &pdf, start, took, Some(format!("quarto failed:\n{}", tail(&out.stderr, &out.stdout))));
            if !status.errors.is_empty()
                && let (Ok(markdown), Ok(tex)) = (fs::read_to_string(file), fs::read_to_string(&tex))
            {
                mark_markdown_lines(&mut status.errors, &markdown, &tex);
            }
            status
        }
        Err(e) => failed("build", e),
    }
}

/// The arguments of the Marp CLI: `input` (relative to where it runs) to the PDF `pdf`, its local images allowed.
fn marp_args(input: &str, pdf: &str) -> Vec<String> {
    ["--pdf", "--allow-local-files", input, "-o", pdf].iter().map(|s| s.to_string()).collect()
}

/// The arguments of the Marp CLI for the output `to` that is no PDF (`html`, `pptx`): `input` to the file `output`.
fn marp_output_args(input: &str, to: &str, output: &str) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    if to == "pptx" {
        args.push("--pptx".into());
    }
    args.extend(["--allow-local-files", input, "-o", output].map(String::from));
    args
}

/// `file` (a deck of Marp slides) into its build folder by the Marp CLI, to a PDF; what Marp said kept as its log.
fn run_marp_build(file: &Path, to: &str) -> Status {
    let (Some(folder), Some(name), Some(stem)) = (file.parent(), file.file_name(), file.file_stem()) else {
        return failed("build", format!("{}: not a file", file.display()));
    };
    let marp = match find_tool("marp") {
        Ok(t) => t,
        Err(e) => return failed("build", e),
    };
    let stem = stem.to_string_lossy();
    let build = project::build_dir_of(file);
    if let Err(e) = fs::create_dir_all(&build) {
        return failed("build", format!("{}: {e}", build.display()));
    }
    let (log, pdf) = (build.join(format!("{stem}.log")), build.join(format!("{stem}.pdf")));
    let (start, clock) = (SystemTime::now() - Duration::from_secs(1), Instant::now());
    if to != "pdf" {
        // HTML beside the document (its images found from there), PowerPoint in the build folder
        let output = if to == "html" { folder.join(format!("{stem}.html")) } else { build.join(format!("{stem}.{}", extension_of(to))) };
        return match run(&marp, &marp_output_args(&name.to_string_lossy(), to, &s(&output)), folder) {
            Ok(out) => finish_output(out.status.success(), &output, start, clock.elapsed(), format!("marp failed:\n{}", tail(&out.stderr, &out.stdout))),
            Err(e) => failed("build", e),
        };
    }
    let out = run(&marp, &marp_args(&name.to_string_lossy(), &s(&pdf)), folder);
    let took = clock.elapsed();
    match out {
        Ok(out) => {
            let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            let _ = fs::write(&log, &said);
            let mut status = finish("build", out.status.success(), &log, &pdf, start, took, Some(format!("marp failed:\n{}", tail(&out.stderr, &out.stdout))));
            // Marp's log has no LaTeX errors to read: what it said is the message
            status.errors.clear();
            status
        }
        Err(e) => failed("build", e),
    }
}

/// `file` (a Markdown document) into its build folder by texmark, to LaTeX and a PDF.
fn run_texmark_build(file: &Path) -> Status {
    let (Some(folder), Some(name), Some(stem)) =
        (file.parent(), file.file_name(), file.file_stem())
    else {
        return failed("build", format!("{}: not a file", file.display()));
    };
    let texmark = match find_tool("texmark") {
        Ok(t) => t,
        Err(e) => return failed("build", e),
    };
    let (start, clock) = (SystemTime::now() - Duration::from_secs(1), Instant::now());
    let stem = stem.to_string_lossy();
    let build = project::build_dir_of(file);
    let out = run(
        &texmark,
        &texmark_args(&name.to_string_lossy(), &s(&build), None, true),
        folder,
    );
    let took = clock.elapsed();
    let (log, pdf) = (
        build.join(format!("{stem}.log")),
        build.join(format!("{stem}.pdf")),
    );
    match out {
        Ok(out) => {
            let mut status = finish(
                "build",
                out.status.success(),
                &log,
                &pdf,
                start,
                took,
                Some(format!(
                    "texmark failed:\n{}",
                    tail(&out.stderr, &out.stdout)
                )),
            );
            if !status.errors.is_empty()
                && let (Ok(markdown), Ok(tex)) = (fs::read_to_string(file), fs::read_to_string(build.join(format!("{stem}.tex"))))
            {
                mark_markdown_lines(&mut status.errors, &markdown, &tex);
            }
            status
        }
        Err(e) => failed("build", e),
    }
}

/// A file made for a while: removed when it goes out of scope.
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The name of the PDF of a marked-up document: `<stem>-diff-<label of the earlier version>`.
fn diff_job(stem: &str, earlier: &Earlier) -> String {
    let label = match earlier {
        Earlier::Git { label, .. } => safe_label(label),
        Earlier::File { path } => safe_label(&Path::new(path).file_stem().unwrap_or_default().to_string_lossy()),
    };
    format!("{stem}-diff-{label}")
}

/// The marked-up PDF of the LaTeX document `file` against `earlier`: latexdiff of the two `.tex` files, run in the
/// document's folder (what it reads is found as the document's own is), the result `build/diff/diff.tex` compiled by
/// latexmk there into `build/diff/<job>.pdf`.
fn run_latex_diff(file: &Path, earlier: &Earlier) -> Status {
    let (clock, start) = (Instant::now(), SystemTime::now() - Duration::from_secs(1));
    let (Some(folder), Some(name), Some(stem)) = (file.parent(), file.file_name(), file.file_stem()) else {
        return failed("diff", format!("{}: not a file", file.display()));
    };
    let (name, stem) = (name.to_string_lossy().into_owned(), stem.to_string_lossy().into_owned());
    let job = diff_job(&stem, earlier);
    let diff = project::build_dir_of(file).join("diff");
    let log = diff.join(format!("{job}.log"));
    let pdf = diff.join(format!("{job}.pdf"));
    let result = (|| -> Result<(), String> {
        let (latexdiff, latexmk) = (find_tool("latexdiff")?, find_tool("latexmk")?);
        fs::create_dir_all(&diff).map_err(|e| format!("{}: {e}", diff.display()))?;
        let old = match earlier {
            Earlier::Git { rev, .. } => {
                let old = diff.join("old.tex");
                fs::write(&old, git_show(folder, &name, rev)?).map_err(|e| format!("{}: {e}", old.display()))?;
                old
            }
            Earlier::File { path } => PathBuf::from(path),
        };
        let flatten = needs_flatten(&fs::read_to_string(file).unwrap_or_default());
        let marked = run_ok(&latexdiff, &latexdiff_args(&s(&old), &name, flatten), folder)?;
        fs::write(diff.join("diff.tex"), marked.stdout).map_err(|e| format!("diff.tex: {e}"))?;
        // `-f`: latexmk goes on after errors, and the PDF is its result
        run(&latexmk, &latexmk_document_args(&s(&diff.join("diff.tex")), &s(&diff), Some(&job), true), folder)?;
        if !modified_since(&pdf, start) {
            return Err("latexmk made no PDF".into());
        }
        Ok(())
    })();
    diff_status(result, &log, &pdf, start, clock)
}

/// The marked-up PDF of `file` against `earlier`; see the module.
pub fn run_diff(file: &Path, earlier: &Earlier) -> Status {
    match kind_of(file) {
        Some(Kind::Latex) => run_latex_diff(file, earlier),
        Some(Kind::Quarto) => run_markdown_diff(file, earlier, Kind::Quarto),
        Some(Kind::Marp) => failed("diff", "A marked-up PDF of Marp slides cannot be made: Marp writes no LaTeX to compare".into()),
        _ => run_markdown_diff(file, earlier, Kind::Texmark),
    }
}

/// latexmk's option for the LaTeX engine Quarto uses for `markdown`: its `pdf-engine` (lualatex, Quarto's default;
/// xelatex; pdflatex).
fn quarto_engine(markdown: &str) -> &'static str {
    match write_core::frontmatter::value(markdown, "pdf-engine").as_deref() {
        Some("xelatex") => "-xelatex",
        Some("pdflatex") => "-pdf",
        _ => "-lualatex",
    }
}

/// The marked-up PDF of the Markdown document `file` against `earlier`, by texmark or Quarto (`by`): each version
/// converted to LaTeX, the earlier one in `build/diff/old`, the current one in `build/diff/new` (texmark builds it, which
/// brings the journal's class files and the bibliography there; Quarto's LaTeX has its figures copied beside it), then
/// latexdiff and latexmk there (`mark_up`).
fn run_markdown_diff(file: &Path, earlier: &Earlier, by: Kind) -> Status {
    let (clock, start) = (Instant::now(), SystemTime::now() - Duration::from_secs(1));
    let (Some(folder), Some(name), Some(stem)) = (file.parent(), file.file_name(), file.file_stem()) else {
        return failed("diff", format!("{}: not a file", file.display()));
    };
    let (name, stem) = (name.to_string_lossy().into_owned(), stem.to_string_lossy().into_owned());
    let ext = file.extension().unwrap_or_default().to_string_lossy().into_owned();
    let job = diff_job(&stem, earlier);
    let diff = project::build_dir_of(file).join("diff");
    let (old_dir, new_dir) = (diff.join("old"), diff.join("new"));
    let log = new_dir.join(format!("{job}.log"));
    let result = (|| -> Result<(), String> {
        let tool = find_tool(if by == Kind::Quarto { "quarto" } else { "texmark" })?;
        fs::create_dir_all(&old_dir).map_err(|e| format!("{}: {e}", old_dir.display()))?;
        if by == Kind::Quarto && folder.join(format!("{stem}.tex")).exists() {
            return Err(format!("{}: Quarto writes this file as it builds {name}, over the one there: rename or move it", folder.join(format!("{stem}.tex")).display()));
        }
        // the earlier text, as a file: beside the document (its figures are found as the document's are) when it comes
        // from git, else where it is
        let _kept;
        let earlier_input = match earlier {
            Earlier::Git { rev, .. } => {
                let text = git_show(folder, &name, rev)?;
                let temporary = folder.join(format!(".{stem}.earlier.{ext}"));
                fs::write(&temporary, text).map_err(|e| format!("{}: {e}", temporary.display()))?;
                _kept = Temporary(temporary.clone());
                s(&temporary)
            }
            Earlier::File { path } => path.clone(),
        };
        let (old_tex, new_tex, engine) = if by == Kind::Quarto {
            run_ok(&tool, &quarto_args(&earlier_input, "latex", &s(&old_dir)), folder).map_err(|e| format!("The earlier version:\n{e}"))?;
            run_ok(&tool, &quarto_args(&name, "latex", &s(&new_dir)), folder).map_err(|e| format!("The current version:\n{e}"))?;
            let earlier_stem = Path::new(&earlier_input).file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let engine = quarto_engine(&fs::read_to_string(file).unwrap_or_default());
            (old_dir.join(format!("{earlier_stem}.tex")), new_dir.join(format!("{stem}.tex")), engine)
        } else {
            let (old_tex, new_tex) = (old_dir.join("old.tex"), new_dir.join("new.tex"));
            run_ok(&tool, &texmark_args(&earlier_input, &s(&old_dir), Some(&s(&old_tex)), false), folder)
                .map_err(|e| format!("The earlier version:\n{e}"))?;
            run_ok(&tool, &texmark_args(&name, &s(&new_dir), Some(&s(&new_tex)), true), folder)
                .map_err(|e| format!("The current version:\n{e}"))?;
            (old_tex, new_tex, "-pdf")
        };
        mark_up(&old_tex, &new_tex, &new_dir, &diff, &job, engine, folder, start)
    })();
    diff_status(result, &log, &diff.join(format!("{job}.pdf")), start, clock)
}

/// `old_tex` against `new_tex` marked up by latexdiff (run in the document's `folder`) as `diff.tex` in `new_dir`,
/// compiled there by latexmk with `engine` (`-pdf`, `-lualatex`, `-xelatex`) into `<job>.pdf`, and copied (not moved:
/// a PDF tab showing it keeps its place) to `diff`.
#[allow(clippy::too_many_arguments)]
fn mark_up(old_tex: &Path, new_tex: &Path, new_dir: &Path, diff: &Path, job: &str, engine: &str, folder: &Path, start: SystemTime) -> Result<(), String> {
    let (latexdiff, latexmk) = (find_tool("latexdiff")?, find_tool("latexmk")?);
    let flatten = needs_flatten(&fs::read_to_string(new_tex).unwrap_or_default());
    let marked = run_ok(&latexdiff, &latexdiff_args(&s(old_tex), &s(new_tex), flatten), folder)?;
    fs::write(new_dir.join("diff.tex"), marked.stdout).map_err(|e| format!("diff.tex: {e}"))?;
    // latexmk's own result is the PDF's: with `-f` it goes on after errors
    run(&latexmk, &latexmk_args(job, engine), new_dir)?;
    let made = new_dir.join(format!("{job}.pdf"));
    if !modified_since(&made, start) {
        return Err("latexmk made no PDF".into());
    }
    fs::copy(&made, diff.join(format!("{job}.pdf"))).map_err(|e| format!("{}: {e}", made.display()))?;
    Ok(())
}

/// The status of a marked-up PDF that was made (`result`), or not: a PDF of an earlier try is not this one's.
fn diff_status(result: Result<(), String>, log: &Path, pdf: &Path, start: SystemTime, clock: Instant) -> Status {
    match result {
        Ok(()) => finish("diff", true, log, pdf, start, clock.elapsed(), None),
        Err(e) => {
            let mut status = finish("diff", false, log, pdf, start, clock.elapsed(), Some(e));
            status.pdf = None;
            status
        }
    }
}

// ---- the page's side

fn tell(app: &AppHandle, label: &str, status: Status) {
    let _ = app.emit_to(EventTarget::webview(label), "build-status", status);
}

/// A request: run it, or keep it for when the build of the document going on ends.
fn request(app: &AppHandle, window: &Webview, file: PathBuf, job: Job) {
    let state = app.state::<Builds>();
    {
        let mut builds = state.0.lock().unwrap();
        let queue = builds.entry(file.clone()).or_default();
        if queue.running {
            queue.pending = Some(match (queue.pending.take(), job) {
                (Some(Job::Build { show: a, .. }), Job::Build { show: b, to }) => {
                    Job::Build { show: a || b, to }
                }
                (Some(Job::Profile { show: a, .. }), Job::Profile { profile, root, show: b }) => {
                    Job::Profile { profile, root, show: a || b }
                }
                (_, job) => job,
            });
            return;
        }
        queue.running = true;
    }
    let (app, label) = (app.clone(), window.label().to_string());
    tauri::async_runtime::spawn_blocking(move || {
        let mut job = job;
        loop {
            let what = if matches!(job, Job::Build { .. } | Job::Profile { .. }) {
                "build"
            } else {
                "diff"
            };
            tell(
                &app,
                &label,
                Status {
                    what,
                    state: "building",
                    ..Default::default()
                },
            );
            let status = match &job {
                Job::Build { to, .. } => run_build_to(&file, to),
                Job::Diff(earlier) => run_diff(&file, earlier),
                Job::Profile { profile, root, .. } => run_profile(profile, root),
            };
            let show = matches!(job, Job::Build { show: true, .. } | Job::Diff(_) | Job::Profile { show: true, .. });
            if show
                && status.state != "failed"
                && let Some(pdf) = &status.pdf
                && let Err(e) = documents::open_file(&app, Path::new(pdf))
            {
                eprintln!("{e}");
            }
            // an output that is no PDF (HTML, slides, PowerPoint): in its own app, the browser for HTML
            if show
                && status.state != "failed"
                && let Some(output) = &status.output
                && let Err(e) = tauri_plugin_opener::open_path(output, None::<&str>)
            {
                eprintln!("{output}: {e}");
            }
            tell(&app, &label, status);
            let queues = app.state::<Builds>();
            let mut builds = queues.0.lock().unwrap();
            match builds.get_mut(&file).and_then(|q| q.pending.take()) {
                Some(next) => job = next,
                None => {
                    builds.remove(&file);
                    break;
                }
            }
        }
    });
}

/// The document of the window, to build: Markdown (texmark or Quarto) or LaTeX (latexmk).
fn document_of(window: &Webview) -> Result<PathBuf, String> {
    let path = documents::path_of(window.app_handle(), window.label())
        .ok_or_else(|| format!("{}: a file is built", documents::SAVE_FIRST))?;
    if kind_of(&path).is_some() {
        Ok(path)
    } else {
        Err("Build is for Markdown (.md, by texmark or Quarto; .qmd, by Quarto) and LaTeX (.tex, by latexmk) documents".into())
    }
}

/// Build (⇧⌘B), or with `show` Build and Show (⌥⇧⌘B). The page has written the document. With a build profile
/// active (`profiles.rs`: Build with), what it says: its command run (one at a time per project), or nothing but its
/// PDF shown; without, the document in front built by texmark, Quarto or latexmk.
#[papers_guard::command]
pub fn build(app: AppHandle, window: Webview, show: bool) -> Result<(), String> {
    // a PDF's tab builds with the project's Build With profile (it has no text of its own to build)
    let file = match document_of(&window) {
        Ok(file) => file,
        Err(e) => match documents::path_of(&app, window.label()).filter(|p| documents::is_pdf(p)) {
            Some(pdf) if crate::profiles::active(&app, &pdf).is_some() => pdf,
            Some(_) => return Err("A PDF is built from its text, or with a Build With profile of its project".into()),
            None => return Err(e),
        },
    };
    let Some((profile, root)) = crate::profiles::active(&app, &file) else {
        // the document's own PDF kept up to date by a watch in the background (texmark watch): shown, not built again
        if let Some(root) = project::find(&file)
            && let Some(kept) = crate::profiles::kept_pdf(&app, &root)
        {
            let own = project::build_dir_of(&file).join(format!("{}.pdf", file.file_stem().unwrap_or_default().to_string_lossy()));
            if root.join(&kept) == own {
                if show && own.is_file() {
                    let _ = documents::open_file(&app, &own);
                }
                tell(&app, window.label(), Status {
                    what: "build",
                    state: "kept",
                    pdf: Some(s(&own)),
                    message: Some("kept up to date by the watch in the background".into()),
                    ..Default::default()
                });
                return Ok(());
            }
        }
        let to = output_chosen(&app, &file);
        request(&app, &window, file, Job::Build { show, to });
        return Ok(());
    };
    let profile = profile.for_document_with(&root, &file, &crate::profiles::tools())?;
    let pdf = profile.pdf.as_ref().map(|p| root.join(p));
    let show_pdf = |pdf: &Option<PathBuf>| {
        if show && let Some(pdf) = pdf.as_ref().filter(|p| p.is_file()) {
            let _ = documents::open_file(&app, pdf);
        }
    };
    // the same PDF kept up to date by the watch running in the background: not built again (its command would clash
    // with the watch's, texmark refusing a build folder a watch uses), the PDF shown
    if profile.run == Run::Build && profile.pdf.is_some() && crate::profiles::kept_pdf(&app, &root) == profile.pdf {
        show_pdf(&pdf);
        tell(&app, window.label(), Status {
            what: "build",
            state: "kept",
            pdf: pdf.map(|p| s(&p)),
            message: Some(format!("{}: kept up to date by the watch in the background", profile.name)),
            ..Default::default()
        });
        return Ok(());
    }
    match profile.run {
        Run::Build => request(&app, &window, root.clone(), Job::Profile { profile, root, show }),
        // a background profile (`profiles::active` gives none)
        Run::Watch => return Err(format!("{}: chosen under In the background, not built", profile.name)),
        Run::External => {
            show_pdf(&pdf);
            tell(&app, window.label(), Status {
                what: "build",
                state: "external",
                pdf: pdf.map(|p| s(&p)),
                message: Some(format!("{}: built elsewhere", profile.name)),
                ..Default::default()
            });
        }
    }
    Ok(())
}

/// A build profile's command run in its project's folder, waited for: the PDF it says, when it succeeded.
fn run_profile(profile: &Profile, root: &Path) -> Status {
    let start = SystemTime::now();
    let out = crate::profiles::shell(&profile.command, root).output();
    let seconds = Some(start.elapsed().map(|d| d.as_secs_f64()).unwrap_or(0.0));
    match out {
        Ok(out) if out.status.success() => {
            let pdf = profile.pdf.as_ref().and_then(|p| built_pdf(true, &root.join(p), start));
            Status { what: "build", state: "done", seconds, pdf, ..Default::default() }
        }
        Ok(out) => Status {
            what: "build",
            state: "failed",
            seconds,
            message: Some(format!("{} failed:\n{}", profile.command, tail(&out.stderr, &out.stdout))),
            ..Default::default()
        },
        Err(e) => Status { what: "build", state: "failed", seconds, message: Some(format!("{}: {e}", profile.command)), ..Default::default() },
    }
}

/// The marked-up PDF of the document against `earlier`.
#[papers_guard::command]
pub fn marked_up(app: AppHandle, window: Webview, earlier: Earlier) -> Result<(), String> {
    let file = document_of(&window)?;
    request(&app, &window, file, Job::Diff(earlier));
    Ok(())
}

/// The versions of the window's document in git: the tags, and the last 30 commits that touched it (`git`); none
/// when it is not in a repository.
#[papers_guard::command]
pub async fn revisions(window: Webview) -> Result<Vec<Revision>, String> {
    let file = document_of(&window)?;
    tauri::async_runtime::spawn_blocking(move || git::revisions_of(&file))
        .await
        .map_err(|e| e.to_string())
}

/// The file to compare with, chosen in a dialog; none when it was cancelled.
#[papers_guard::command]
pub async fn earlier_file(app: AppHandle, window: Webview) -> Result<Option<String>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Earlier version")
        .add_filter("Markdown", &write_core::files::MARKDOWN);
    if let Ok(file) = document_of(&window)
        && let Some(folder) = file.parent()
    {
        dialog = dialog.set_directory(folder);
    }
    Ok(dialog
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
        .map(|p| s(&p)))
}

/// The file shown in Finder.
#[papers_guard::command]
pub fn reveal(path: String) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if shown_in_files(Path::new(&path), false).is_ok() {
        return Ok(());
    }
    tauri_plugin_opener::reveal_item_in_dir(&path).map_err(|e| format!("{path}: {e}"))
}

/// The file (`folder`: the folder itself, opened) shown by the file manager, its window brought forward even when it
/// is open already: the file managers' D-Bus interface (Nautilus, Dolphin, Nemo…) given the activation token GTK
/// makes for the window in front (GNOME on Wayland raises no window opened without one). On the main thread (GTK's).
#[cfg(target_os = "linux")]
pub fn shown_in_files(path: &Path, folder: bool) -> Result<(), String> {
    use gtk::prelude::*;
    use gtk::{gdk, gio};
    let uri = gio::File::for_path(path).uri().to_string();
    let token = gdk::Display::default()
        .and_then(|display| {
            let context = display.app_launch_context()?;
            let manager = gio::AppInfo::default_for_type("inode/directory", false)?;
            context.startup_notify_id(&manager, &[])
        })
        .map(|t| t.to_string())
        .unwrap_or_default();
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).map_err(|e| e.to_string())?;
    bus.call_sync(
        Some("org.freedesktop.FileManager1"),
        "/org/freedesktop/FileManager1",
        "org.freedesktop.FileManager1",
        if folder { "ShowFolders" } else { "ShowItems" },
        Some(&(vec![uri], token).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// A file opened in a tab (the LaTeX log as text).
#[papers_guard::command]
pub fn open_document(app: AppHandle, path: String) -> Result<(), String> {
    documents::open_file(&app, Path::new(&path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::git_lines;

    #[test]
    fn a_tool_of_the_settings_is_used_when_it_is_a_file_else_it_is_found() {
        let file = std::env::temp_dir().join(format!("pw-tool-{}", std::process::id()));
        std::fs::write(&file, "").unwrap();
        let found = || Ok(PathBuf::from("/found/texmark"));
        assert_eq!(chosen(None, "texmark", found), Ok(PathBuf::from("/found/texmark")));
        assert_eq!(chosen(Some(file.clone()), "texmark", || panic!("searched")), Ok(file.clone()));
        let missing = PathBuf::from("/nowhere/texmark");
        assert!(chosen(Some(missing), "texmark", found).unwrap_err().contains("set in Settings"));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn texmark_in_the_documents_folder() {
        assert_eq!(
            texmark_args("paper.md", "build", None, true),
            ["paper.md", "-d", "build", "--pdf"]
        );
        assert_eq!(
            texmark_args(
                "paper.md",
                "build/diff/old",
                Some("build/diff/old/old.tex"),
                false
            ),
            [
                "paper.md",
                "-d",
                "build/diff/old",
                "--tex",
                "build/diff/old/old.tex"
            ]
        );
    }

    #[test]
    fn latexmk_and_latexdiff() {
        assert_eq!(
            latexmk_args("p-diff-v1", "-pdf"),
            [
                "-pdf",
                "-f",
                "-interaction=nonstopmode",
                "-jobname=p-diff-v1",
                "diff.tex"
            ]
        );
        assert_eq!(latexdiff_args("a.tex", "b.tex", false), ["a.tex", "b.tex"]);
        assert_eq!(
            latexdiff_args("a.tex", "b.tex", true),
            ["--flatten", "a.tex", "b.tex"]
        );
        assert!(needs_flatten("\\begin{document}\n\\input{body}\n"));
        assert!(!needs_flatten("% \\input{body}\ntext"));
    }

    #[test]
    fn latexmk_of_a_tex_document() {
        assert_eq!(
            latexmk_document_args("paper.tex", "build", None, false),
            ["-pdf", "-interaction=nonstopmode", "-file-line-error", "-outdir=build", "paper.tex"]
        );
        assert_eq!(
            latexmk_document_args("build/diff/diff.tex", "build/diff", Some("p-diff-v1"), true),
            ["-pdf", "-interaction=nonstopmode", "-file-line-error", "-f", "-outdir=build/diff", "-jobname=p-diff-v1", "build/diff/diff.tex"]
        );
    }

    #[test]
    fn kinds_of_documents() {
        assert_eq!(kind_of(Path::new("/nowhere/a/p.md")), Some(Kind::Texmark));
        assert_eq!(kind_of(Path::new("/nowhere/a/p.qmd")), Some(Kind::Quarto));
        assert_eq!(kind_of(Path::new("p.TEX")), Some(Kind::Latex));
        assert_eq!(kind_of(Path::new("p.txt")), None);
    }

    #[test]
    fn marp_decks_by_their_front_matter() {
        assert!(marp_front("---\nmarp: true\ntheme: gaia\n---\n# Hi\n"));
        assert!(marp_front("---\r\ntitle: x\r\nmarp: \"true\"\r\n---\r\n"));
        assert!(!marp_front("---\nmarp: false\n---\n"));
        assert!(!marp_front("---\ntitle: x\n---\nmarp: true\n"));
        assert!(!marp_front("marp: true\n"));
        let dir = std::env::temp_dir().join(format!("pw-marp-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let deck = dir.join("deck.md");
        fs::write(&deck, "---\nmarp: true\n---\n\n# Slide\n").unwrap();
        assert_eq!(kind_of(&deck), Some(Kind::Marp));
        assert_eq!(marp_args("deck.md", "build/deck.pdf"), ["--pdf", "--allow-local-files", "deck.md", "-o", "build/deck.pdf"]);
        assert_eq!(outputs_of(&deck), ["pdf", "html", "pptx"]);
        assert_eq!(marp_output_args("deck.md", "pptx", "build/deck.pptx"), ["--pptx", "--allow-local-files", "deck.md", "-o", "build/deck.pptx"]);
        let talk = dir.join("talk.qmd");
        fs::write(&talk, "---\nformat:\n  talk-revealjs:\n    theme: x\n  pdf: default\n---\n").unwrap();
        assert_eq!(outputs_of(&talk), ["talk-revealjs", "pdf"]);
        assert_eq!(extension_of("talk-revealjs"), "html");
        assert_eq!(extension_of("beamer"), "pdf");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn quarto_renders_into_the_build_folder_and_installs_nothing() {
        assert_eq!(
            quarto_args("paper.qmd", "pdf", "build"),
            ["render", "paper.qmd", "--to", "pdf", "--output-dir", "build", "-M", "keep-tex:true", "-M", "latex-auto-install:false"]
        );
    }

    #[test]
    fn errors_with_file_and_line() {
        let log = "(./paper.tex\n./paper.tex:12: Undefined control sequence.\nl.12 Some \\foo\n\n./paper.tex:30: LaTeX Error: Environment bar undefined.\n\nSee the LaTeX manual.\nl.30 \\begin{bar}\n\n(./chap/one.tex\n./chap/one.tex:3: Missing $ inserted.\n\n! Emergency stop.\n<*> paper.tex\n\nOutput written on build/paper.pdf (1 page, 2:3: x).\n";
        let mut status = Status { errors: parse_log_errors(log), ..Default::default() };
        mark_here(&mut status, "paper.tex");
        let e = &status.errors;
        assert_eq!(e.len(), 4);
        assert_eq!((e[0].message.as_str(), e[0].line, e[0].file.as_deref(), e[0].here), ("Undefined control sequence.", Some(12), Some("paper.tex"), true));
        assert_eq!(e[0].context.as_deref(), Some("Some \\foo"));
        assert_eq!((e[1].line, e[1].here), (Some(30), true));
        assert_eq!(e[1].context.as_deref(), Some("\\begin{bar}"));
        // in another file: not a line of the document
        assert_eq!((e[2].file.as_deref(), e[2].line, e[2].here), (Some("chap/one.tex"), Some(3), false));
        assert_eq!((e[3].message.as_str(), e[3].line, e[3].here), ("Emergency stop.", None, false));
    }

    #[test]
    fn errors_get_their_markdown_line() {
        let mut errors = parse_log_errors("! Undefined control sequence.\nl.3 This paragraph has an \\bad\n\n! Emergency stop.\n");
        let tex = "\\begin{document}\n\nThis paragraph has an \\bad problem and more words\n\\end{document}\n";
        let md = "# T\n\nThis paragraph has an \\bad problem and **more** words\n";
        mark_markdown_lines(&mut errors, md, tex);
        assert_eq!(errors[0].md_line, Some(3));
        // no line number, no Markdown line
        assert_eq!(errors[1].md_line, None);
        // a line that matches two lines of the Markdown equally is none
        let mut errors = parse_log_errors("! Oops.\nl.1 Same words here\n");
        mark_markdown_lines(&mut errors, "Same words here\nSame words here\n", "Same words here\n");
        assert_eq!(errors[0].md_line, None);
    }

    #[test]
    fn names_of_versions() {
        assert_eq!(safe_label("v1.0/rc 2"), "v1_0_rc_2");
        assert_eq!(safe_label("a1b2c3d"), "a1b2c3d");
        assert_eq!(safe_label(""), "earlier");
    }

    #[test]
    fn errors_of_a_log() {
        let log = "This is pdfTeX\n(./paper.tex\n! Undefined control sequence.\nl.42 Some \\foo\n                 text here\n\n! LaTeX Error: File `x.sty' not found.\n\nType X to quit\nl.7 \\usepackage{x}\n\n! Undefined control sequence.\nl.42 Some \\foo\n\n! Emergency stop.\n<*> paper.tex\n\nNo pages of output.\n";
        let errors = parse_log_errors(log);
        assert_eq!(errors.len(), 3);
        assert_eq!(errors[0].message, "Undefined control sequence.");
        assert_eq!(errors[0].line, Some(42));
        assert_eq!(errors[0].context.as_deref(), Some("Some \\foo"));
        assert_eq!(errors[1].message, "LaTeX Error: File `x.sty' not found.");
        assert_eq!(errors[1].line, Some(7));
        // the same error at the same line is one; an error with no line has none
        assert_eq!(errors[2].message, "Emergency stop.");
        assert_eq!(errors[2].line, None);
        assert!(parse_log_errors("all fine\n").is_empty());
    }

    #[test]
    fn errors_stop_at_the_next() {
        // the l. line after another error is not this one's
        let errors = parse_log_errors("! First.\n! Second.\nl.3 x\n");
        assert_eq!(errors[0].line, None);
        assert_eq!(errors[1].line, Some(3));
    }

    #[test]
    fn tools_found_in_folders() {
        let dir = std::env::temp_dir().join(format!("pw-tools-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("texmark"), "").unwrap();
        let dirs = [PathBuf::from("/nonexistent"), dir.clone()];
        assert_eq!(find_in("texmark", &dirs), Some(dir.join("texmark")));
        assert_eq!(find_in("latexmk", &dirs), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tail_of_output() {
        assert_eq!(tail(b"a\n\nb\n", b""), "a\nb");
        assert_eq!(tail(b"", b"from stdout"), "from stdout");
        assert_eq!(tail(b"1\n2\n3\n4\n5\n6\n7\n8", b"").lines().count(), 6);
    }

    /// A real build and a real marked-up PDF of a small paper in a git repository of the scratch area (needs texmark,
    /// latexdiff, latexmk and pdflatex): `cargo test -p papers-write real_ -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_build_and_marked_up() {
        let dir = std::env::temp_dir().join(format!("pw-real-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let paper = dir.join("paper.md");
        let text = "---\ntitle: \"A small test\"\nauthors:\n  - firstname: A.\n    lastname: Author\n    affiliation: 1\n    email: a@b.org\naffiliations:\n  - \"Institute, Place\"\ndate: \"2026\"\nbibliography: references.bib\njournal:\n  template: copernicus\n  short: tc\n---\n\n# Abstract\n\nShort abstract.\n\n# Introduction\n\nIce sheets matter [@lisiecki2005].\n\n$$a = b + c$$\n\n# Methods\n\nWe used a model.\n";
        fs::write(&paper, text).unwrap();
        fs::write(dir.join("references.bib"), "@article{lisiecki2005, author={Lisiecki, L. and Raymo, M.}, title={A stack}, journal={Paleoceanography}, year={2005}}\n").unwrap();
        let git = |args: &[&str]| {
            let ok = Command::new("git")
                .args(["-c", "user.name=T", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(&dir)
                .status()
                .unwrap();
            assert!(ok.success());
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "First"]);
        git(&["tag", "v1"]);
        fs::write(
            &paper,
            text.replace("We used a model.", "We used a new model, and ran it twice."),
        )
        .unwrap();

        let built = run_build_to(&paper, "pdf");
        println!(
            "build: {} in {:.1} s, pdf {:?}, errors {:?}, {:?}",
            built.state,
            built.seconds.unwrap_or(0.0),
            built.pdf,
            built.errors,
            built.message
        );
        assert_eq!(built.state, "done");
        assert!(dir.join("build/paper.pdf").is_file());

        let revisions = {
            let tags = git_lines(
                &dir,
                &[
                    "tag",
                    "--format=%(refname:short)%1f%(creatordate:short)%1f%(subject)",
                ],
            )
            .unwrap();
            git::parse_tags(&tags)
        };
        assert_eq!(revisions[0].label, "v1");
        let diffed = run_diff(
            &paper,
            &Earlier::Git {
                rev: "v1".into(),
                label: "v1".into(),
            },
        );
        println!(
            "diff: {} in {:.1} s, pdf {:?}, errors {:?}, {:?}",
            diffed.state,
            diffed.seconds.unwrap_or(0.0),
            diffed.pdf,
            diffed.errors,
            diffed.message
        );
        assert_eq!(diffed.state, "done");
        assert!(dir.join("build/diff/paper-diff-v1.pdf").is_file());
        // another file, in another folder
        let other = std::env::temp_dir().join(format!("pw-real-other-{}", std::process::id()));
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("draft1.md"), text).unwrap();
        let from_file = run_diff(
            &paper,
            &Earlier::File {
                path: s(&other.join("draft1.md")),
            },
        );
        println!(
            "diff against a file: {} in {:.1} s, pdf {:?}, errors {:?}, {:?}",
            from_file.state,
            from_file.seconds.unwrap_or(0.0),
            from_file.pdf,
            from_file.errors,
            from_file.message
        );
        assert_eq!(from_file.state, "done");
        assert!(dir.join("build/diff/paper-diff-draft1.pdf").is_file());
        println!("kept in {}", dir.display());
    }

    /// A real build and marked-up PDF of a small .tex document (needs latexmk, latexdiff, pdflatex, bibtex):
    /// `cargo test -p papers-write real_latex -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_latex_build_and_marked_up() {
        let dir = std::env::temp_dir().join(format!("pw-real-tex-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let paper = dir.join("paper.tex");
        let text = "\\documentclass{article}\n\\usepackage{amsmath}\n\\begin{document}\nIce sheets matter \\cite{lisiecki2005}.\n\\begin{equation}\\label{eq:a} a = b + c \\end{equation}\nSee \\eqref{eq:a}.\n\\bibliographystyle{plain}\n\\bibliography{references}\n\\end{document}\n";
        fs::write(&paper, text).unwrap();
        fs::write(dir.join("references.bib"), "@article{lisiecki2005, author={Lisiecki, L. and Raymo, M.}, title={A stack}, journal={Paleoceanography}, year={2005}}\n").unwrap();
        let git = |args: &[&str]| {
            let ok = Command::new("git").args(["-c", "user.name=T", "-c", "user.email=t@t"]).args(args).current_dir(&dir).status().unwrap();
            assert!(ok.success());
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "First"]);
        git(&["tag", "v1"]);
        fs::write(&paper, text.replace("Ice sheets matter", "Ice sheets matter a lot")).unwrap();
        let built = run_build_to(&paper, "pdf");
        println!("build: {} in {:.1} s, pdf {:?}, errors {:?}, {:?}", built.state, built.seconds.unwrap_or(0.0), built.pdf, built.errors, built.message);
        assert_eq!(built.state, "done");
        assert!(dir.join("build/paper.pdf").is_file());
        let again = run_build_to(&paper, "pdf");
        println!("build again: {:.1} s", again.seconds.unwrap_or(0.0));
        let diffed = run_diff(&paper, &Earlier::Git { rev: "v1".into(), label: "v1".into() });
        println!("diff: {} in {:.1} s, pdf {:?}, errors {:?}, {:?}", diffed.state, diffed.seconds.unwrap_or(0.0), diffed.pdf, diffed.errors, diffed.message);
        assert_eq!(diffed.state, "done");
        assert!(dir.join("build/diff/paper-diff-v1.pdf").is_file());
        // an error at its line
        fs::write(&paper, text.replace("Ice sheets", "Ice \\oops sheets")).unwrap();
        let broken = run_build_to(&paper, "pdf");
        println!("broken: {} {:?}", broken.state, broken.errors);
        assert_eq!(broken.state, "failed");
        assert!(broken.errors.iter().any(|e| e.here && e.line == Some(4)));
        println!("kept in {}", dir.display());
    }

    /// A real texmark build of a Markdown sample with an error in a paragraph and one in math: the errors come with
    /// the Markdown line (needs texmark, latexmk, pdflatex): `cargo test -p papers-write real_markdown_errors -- --ignored`.
    #[test]
    #[ignore]
    fn real_markdown_errors_at_their_line() {
        let dir = std::env::temp_dir().join(format!("pw-real-md-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let paper = dir.join("p.md");
        fs::write(&paper, "---\ntitle: Sample\nbibliography: r.bib\n---\n\n# Intro\n\nSome **bold** text and *emph* with a citation [@key1] in the first paragraph.\n\nThis paragraph has an \\undefinedmacro problem and more words to follow after it.\n\nThe equation is $a = \\badmath{b}$ in the middle of a sentence here.\n\nFinal paragraph with nothing wrong.\n").unwrap();
        fs::write(dir.join("r.bib"), "@article{key1, author={A, B}, title={T}, year={2000}, journal={J}}\n").unwrap();
        let built = run_build_to(&paper, "pdf");
        println!("{:?}", built.errors);
        assert_eq!(built.errors.len(), 2, "{:?}", built.errors);
        assert_eq!(built.errors[0].md_line, Some(10));
        assert_eq!(built.errors[1].md_line, Some(12));
    }

    #[test]
    #[ignore]
    fn real_quarto_build_and_errors_at_their_line() {
        let dir = std::env::temp_dir().join(format!("pw-real-quarto-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let paper = dir.join("p.qmd");
        fs::write(&paper, "---\ntitle: Sample\n---\n\n# Intro {#sec-intro}\n\nSee @eq-a in @sec-intro.\n\n$$\na = b\n$$ {#eq-a}\n").unwrap();
        let built = run_build_to(&paper, "pdf");
        assert_eq!(built.state, "done", "{built:?}");
        assert_eq!(built.pdf.as_deref(), Some(s(&dir.join("build/p.pdf")).as_str()));
        // the LaTeX kept in the build folder, nothing left beside the document
        assert!(dir.join("build/p.tex").is_file());
        assert!(!dir.join("p.tex").exists() && !dir.join("p.log").exists() && !dir.join("p.aux").exists());

        fs::write(&paper, "---\ntitle: Sample\n---\n\n# Intro\n\nSome text.\n\nThis paragraph has an \\undefinedmacro problem in it.\n").unwrap();
        let built = run_build_to(&paper, "pdf");
        assert_eq!(built.state, "failed", "{built:?}");
        assert_eq!(built.errors.first().and_then(|e| e.md_line), Some(9), "{:?}", built.errors);
        assert!(dir.join("build/p.log").is_file() && !dir.join("p.tex").exists() && !dir.join("p.log").exists());

        // marked up against an earlier file
        fs::write(&paper, "---\ntitle: Sample\n---\n\n# Intro\n\nThe line retreats slowly.\n").unwrap();
        let earlier = dir.join("earlier.qmd");
        fs::write(&earlier, "---\ntitle: Sample\n---\n\n# Intro\n\nThe line retreats rapidly.\n").unwrap();
        let marked = run_diff(&paper, &Earlier::File { path: s(&earlier) });
        assert_eq!(marked.state, "done", "{marked:?}");
        assert!(dir.join("build/diff/p-diff-earlier.pdf").is_file());
        assert!(fs::read_to_string(dir.join("build/diff/new/diff.tex")).unwrap().contains("\\DIFadd"));

        // a .tex of the user's beside it: not written over
        fs::write(dir.join("p.tex"), "mine").unwrap();
        let built = run_build_to(&paper, "pdf");
        assert!(built.message.as_deref().is_some_and(|m| m.contains("rename or move it")), "{built:?}");
        assert_eq!(fs::read_to_string(dir.join("p.tex")).unwrap(), "mine");
        let _ = fs::remove_dir_all(&dir);
    }
}
