//! The quick preview: the Markdown as typed rendered by pandoc to an HTML fragment, for the pane beside the text.
//! MathML for the math (WebKit renders it natively: no MathJax, no network), `--citeproc` for the citations (the
//! default CSL, after a Lua filter that numbers the equations, figures, tables and sections and resolves their
//! references, as pandoc-crossref does: `crates/core/lua/crossref.lua`), run in the document's folder so `bibliography:` and the images resolve. One run per window at a
//! time: a request while one runs supersedes it, and the process of the old one is killed.
//!
//! Images: the local ones are rewritten to base64 data URIs here, after pandoc, when the file is under 5 MB. Not
//! `asset://`: the preview is a sandboxed `srcdoc` frame, whose origin is opaque, so it would need the asset
//! protocol enabled, scoped to every document's folder (it is only known at run time), and a CSP for the frame;
//! data URIs need none of these, and a figure shown stays as it was when the text was typed. A PDF figure, which
//! pandoc writes as `<embed>`, is made an `<img>`: WebKit shows a PDF in one on macOS, and the page draws its first
//! page as a PNG elsewhere (pdfImage.ts).

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, EventTarget, Manager, Webview};

use crate::documents;

/// What a run gives the page.
#[derive(Serialize, Debug, Clone)]
pub struct Preview {
    pub html: String,
    /// what pandoc said that went wrong; the html is what could be made of it
    pub error: Option<String>,
    pub ms: u64,
}

/// The generation of the latest request of each window (by label): a run whose number is not it any more is
/// superseded.
#[derive(Default)]
pub struct Runs(Mutex<HashMap<String, Arc<AtomicU64>>>);

/// A request's place among its window's (`Runs`): its number, and the generation of the window's latest.
#[derive(Clone, Copy)]
pub struct Turn<'a> {
    generation: &'a AtomicU64,
    mine: u64,
}

impl Turn<'_> {
    /// A newer request was made: this one's pandoc is stopped, its result dropped.
    fn superseded(&self) -> bool {
        self.generation.load(Ordering::SeqCst) != self.mine
    }
}

const TIMEOUT: Duration = Duration::from_secs(10);

/// The table of the labels of a whole document (a thesis or book: its main document and `chapters:`), for a chapter's
/// references to the others: made by the cross-reference filter over the files as they are on disk, kept in a file
/// with what the files were then (`files_stamp`), and made again, aside, when one of them changed.
struct LabelTable {
    stamp: Vec<(PathBuf, Option<std::time::SystemTime>, u64)>,
    file: PathBuf,
    making: bool,
}

static TABLES: std::sync::LazyLock<Mutex<HashMap<PathBuf, LabelTable>>> = std::sync::LazyLock::new(Mutex::default);

/// The file of the table of the document `files` make (none yet: being made), made again aside when they changed;
/// the page `page` told when a new one is there (`preview-labels`: it previews again).
fn label_table(app: &AppHandle, page: &str, files: Vec<PathBuf>) -> Option<PathBuf> {
    let stamp = write_core::refs::files_stamp(&files);
    let main = files.first()?.clone();
    let mut tables = TABLES.lock().unwrap();
    let table = tables.entry(main.clone()).or_insert_with(|| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        main.hash(&mut h);
        LabelTable { stamp: Vec::new(), file: std::env::temp_dir().join(format!("papers-write-labels-{:016x}.tsv", h.finish())), making: false }
    });
    if table.stamp != stamp && !table.making {
        table.making = true;
        let (app, page, file) = (app.clone(), page.to_string(), table.file.clone());
        std::thread::spawn(move || {
            // once the files are still a moment (an autosave every few seconds while one types: one pass in a pause)
            quiet(&files);
            let stamp = write_core::refs::files_stamp(&files);
            let made = make_table(&files, &file);
            let mut tables = TABLES.lock().unwrap();
            if let Some(table) = tables.get_mut(&main) {
                table.making = false;
                if made {
                    table.stamp = stamp;
                }
            }
            drop(tables);
            if made {
                let _ = app.emit_to(EventTarget::webview(&page), "preview-labels", ());
            }
        });
    }
    table.file.is_file().then(|| table.file.clone())
}

/// How long the files of a document are left unchanged before their table is made again.
const QUIET: std::time::Duration = std::time::Duration::from_secs(5);

/// Back once none of `files` changed for `QUIET` (at most a minute: a file always changing does not hold it back).
fn quiet(files: &[PathBuf]) {
    let start = std::time::Instant::now();
    loop {
        let newest = files.iter().filter_map(|f| std::fs::metadata(f).ok()?.modified().ok()).max();
        let still = newest.and_then(|t| t.elapsed().ok()).unwrap_or(QUIET);
        if still >= QUIET || start.elapsed() > std::time::Duration::from_secs(60) {
            return;
        }
        std::thread::sleep(QUIET - still);
    }
}

/// The table of the labels of the document `files` make written to `file` (the filter's PAPERS_WRITE_LABELS_OUT);
/// whether it was.
fn make_table(files: &[PathBuf], file: &Path) -> bool {
    let (Ok(pandoc), Some(filter)) = (pandoc(), crossref_filter()) else {
        return false;
    };
    let dir = files.first().and_then(|m| m.parent()).map(Path::to_path_buf).unwrap_or_else(home);
    let part = file.with_extension("tsv.part");
    let headings_part = file.with_extension("headings.part");
    let Ok(mut child) = Command::new(pandoc)
        .args(["-f", "markdown", "-t", "json"])
        .arg(format!("--lua-filter={}", filter.display()))
        .env("PAPERS_WRITE_LABELS_OUT", &part)
        .env("PAPERS_WRITE_HEADINGS_OUT", &headings_part)
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let whole = write_core::refs::whole_text(files);
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(whole.as_bytes());
    }
    child.wait().is_ok_and(|s| s.success()) && std::fs::rename(&headings_part, headings_of(file)).is_ok() && std::fs::rename(&part, file).is_ok()
}

/// Where the headings of a table's document are kept, beside its labels.
fn headings_of(table: &Path) -> PathBuf {
    table.with_extension("headings.tsv")
}

/// A heading of a whole document: the file it is in (by its place in `files`), its level, number (none: unnumbered,
/// or the document numbers no sections) and text.
#[derive(Serialize)]
pub struct OutlineHeading {
    file: usize,
    level: u8,
    number: String,
    title: String,
}

/// The outline of the whole document the asking text is part of (a thesis or book: its main document and chapters):
/// its files and their headings, as the last made table has them (made again aside when they changed: the page is
/// told, `preview-labels`). None for a text of no such document, or before a table was made.
#[derive(Serialize)]
pub struct WholeOutline {
    files: Vec<String>,
    headings: Vec<OutlineHeading>,
}

#[papers_guard::command]
pub fn document_outline(window: Webview) -> Option<WholeOutline> {
    let path = documents::path_of(window.app_handle(), window.label())?;
    let files = write_core::refs::document_files(&path)?;
    let table = label_table(window.app_handle(), window.label(), files.clone())?;
    let text = std::fs::read_to_string(headings_of(&table)).ok()?;
    let headings = text
        .lines()
        .filter_map(|l| {
            let mut f = l.splitn(4, '\t');
            Some(OutlineHeading { file: f.next()?.parse().ok()?, level: f.next()?.parse().ok()?, number: f.next()?.to_string(), title: f.next()?.to_string() })
        })
        .collect();
    Some(WholeOutline { files: files.iter().map(|f| f.to_string_lossy().into_owned()).collect(), headings })
}

/// Where the `nth` heading (from 0) of the text `title` is in the Markdown file `path`, by its line's offset (UTF-16): for a
/// heading of another file of the outline to be gone to. Its `#`s and attributes (`{#sec:x}`) left out; fenced code
/// passed over.
#[papers_guard::command]
pub fn heading_place(path: String, title: String, nth: usize) -> Option<usize> {
    let text = std::fs::read_to_string(&path).ok()?;
    let want = title.trim();
    let (mut at, mut fenced, mut seen) = (0usize, false, 0usize);
    for line in text.split_inclusive('\n') {
        let t = line.trim_end();
        if t.trim_start().starts_with("```") || t.trim_start().starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced && t.starts_with('#') {
            let body = t.trim_start_matches('#').trim();
            let body = body.rfind('{').filter(|_| body.ends_with('}')).map_or(body, |i| body[..i].trim_end());
            let plain: String = body.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect();
            if plain.trim() == want || body == want {
                if seen == nth {
                    // as the editor counts (UTF-16), as the project's search gives its places
                    return Some(text[..at].encode_utf16().count());
                }
                seen += 1;
            }
        }
        at += line.len();
    }
    None
}
/// the largest image embedded
const LARGEST: u64 = 5 * 1024 * 1024;
pub const SUPERSEDED: &str = "superseded";

/// The preview of `text`, as the document of this window reads it.
#[papers_guard::command]
pub async fn preview(window: Webview, text: String) -> Result<Preview, String> {
    // made ahead for this very text (a chapter beside the one read: `prepare_preview`)
    if let Some(path) = documents::path_of(window.app_handle(), window.label())
        && let Some(made) = READY.lock().unwrap().get(&path).filter(|(hash, _)| *hash == hash_of(&text)).map(|(_, p)| p.clone())
    {
        return Ok(made);
    }
    let runs = window.state::<Runs>();
    let generation = runs.0.lock().unwrap().entry(window.label().to_string()).or_default().clone();
    let mine = generation.fetch_add(1, Ordering::SeqCst) + 1;
    let path = documents::path_of(window.app_handle(), window.label());
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    tauri::async_runtime::spawn_blocking(move || {
        let (dir, saved) = match path.as_deref().and_then(Path::parent) {
            Some(dir) => (dir.to_path_buf(), true),
            None => (home(), false),
        };
        // a chapter naming no bibliography: its main document's
        let bibs = path.as_deref().map(|p| write_core::refs::main_bibliography(p, &text)).unwrap_or_default();
        // a chapter of a thesis or book: the labels of the other chapters from the whole document's table
        let labels = path.as_deref().and_then(write_core::refs::document_files).and_then(|files| label_table(&app, &label, files));
        // the project's folder, from which a path from the root (`/images/a.png`) is read when it is no file
        let root = crate::tabs::project_of_page(&app, &label).or_else(|| path.as_deref().and_then(write_core::project::find));
        render(&text, &dir, root.as_deref(), saved, &bibs, labels.as_deref(), Turn { generation: &generation, mine })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Blocks of the text rendered each on its own, for the preview to show the paragraph being typed at each letter
/// (the whole text is made again at a pause: half a second for a paper with its bibliography, some 15 ms for a
/// paragraph). No filter nor citeproc: what these make of a block (the citations, the numbers of the references)
/// the page takes from the block of the last whole run (`previewQuick.ts`), which is why the block as it was then
/// is asked too. The footnotes pandoc lists after a block are left out. None for a block that failed.
#[papers_guard::command]
pub async fn preview_blocks(window: Webview, texts: Vec<String>) -> Vec<Option<String>> {
    let path = documents::path_of(window.app_handle(), window.label());
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    let n = texts.len();
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(pandoc) = pandoc() else { return vec![None; texts.len()] };
        let dir = path.as_deref().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_else(home);
        let root = crate::tabs::project_of_page(&app, &label).or_else(|| path.as_deref().and_then(write_core::project::find));
        let changes = crate::settings::get().preview_changes;
        std::thread::scope(|scope| {
            let runs: Vec<_> = texts
                .iter()
                .map(|text| {
                    let (pandoc, dir, root) = (&pandoc, &dir, root.as_deref());
                    scope.spawn(move || {
                        let text = write_core::review::critic::view::shown(text, changes);
                        // a run of its own: nothing supersedes it
                        let generation = AtomicU64::new(1);
                        let html = run(pandoc, &text, dir, None, None, None, Turn { generation: &generation, mine: 1 }).ok()?;
                        let html = html.find("<section id=\"footnotes\"").map_or(html.as_str(), |at| &html[..at]);
                        Some(embed(html.trim_end(), dir, root))
                    })
                })
                .collect();
            runs.into_iter().map(|run| run.join().ok().flatten()).collect()
        })
    })
    .await
    .unwrap_or_else(|_| vec![None; n])
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// pandoc: the file of the settings (given to the core as they change), else searched.
pub(crate) use write_core::exchange::{crossref_filter, pandoc};

/// The text rendered in `dir`. An untitled document (`saved` false) has no citeproc unless it names a bibliography.
pub fn render(text: &str, dir: &Path, root: Option<&Path>, saved: bool, bibs: &[PathBuf], labels: Option<&Path>, turn: Turn) -> Result<Preview, String> {
    render_with(text, dir, root, saved, bibs, labels, turn, crossref_filter())
}

/// `render` with the Lua `filter`. What fails is dropped in turn, the filter first (an error that speaks of Lua or
/// a filter), then the citations (a bibliography that is missing, or one that does not parse): the text still shows.
#[allow(clippy::too_many_arguments)]
fn render_with(text: &str, dir: &Path, root: Option<&Path>, saved: bool, bibs: &[PathBuf], labels: Option<&Path>, turn: Turn, filter: Option<&Path>) -> Result<Preview, String> {
    let start = Instant::now();
    // the suggestions in the text itself marked, accepted or rejected, as the settings say; what is drawn of a
    // mark says where the mark is (`data-critic`), for Live Preview to accept or reject it
    let text = &write_core::review::critic::view::shown_placed(text, crate::settings::get().preview_changes);
    let pandoc = pandoc()?;
    let mut citeproc = saved || text.contains("bibliography") || text.contains("references:");
    let mut filter = filter;
    let mut error = None;
    let html = loop {
        match run(&pandoc, text, dir, filter, citeproc.then_some(bibs), labels, turn) {
            Ok(html) => break html,
            Err(e) if e == SUPERSEDED => return Err(e),
            Err(e) => {
                let lower = e.to_lowercase();
                let filtered = filter.is_some() && (lower.contains("lua") || lower.contains("filter"));
                if error.is_none() {
                    error = Some(e.clone());
                }
                if filtered {
                    filter = None;
                } else if citeproc {
                    citeproc = false;
                } else {
                    return Err(e);
                }
            }
        }
    };
    Ok(Preview { html: embed(&html, dir, root), error, ms: start.elapsed().as_millis() as u64 })
}

/// One run of pandoc: its HTML, or what it said when it failed.
/// `citeproc`: the citations resolved, with these `.bib` files besides those the text names.
fn run(pandoc: &Path, text: &str, dir: &Path, filter: Option<&Path>, citeproc: Option<&[PathBuf]>, labels: Option<&Path>, turn: Turn) -> Result<String, String> {
    let mut command = Command::new(pandoc);
    command
        .args(["-f", "markdown", "-t", "html5", "--mathml", "--wrap=none"])
        .arg(format!("--resource-path={}", dir.display()))
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // the filter before citeproc: the references are resolved before citeproc takes them for citations
    if let Some(filter) = filter {
        command.arg(format!("--lua-filter={}", filter.display()));
        // the whole document's labels, for a chapter's references to the others
        if let Some(labels) = labels {
            command.env("PAPERS_WRITE_LABELS", labels);
        }
    }
    if let Some(bibs) = citeproc {
        for bib in bibs {
            command.arg(format!("--bibliography={}", bib.display()));
        }
        command.arg("--citeproc");
    }
    let mut child = command.spawn().map_err(|e| format!("pandoc did not start: {e}"))?;
    // the pipes are served by threads, or a full one would stop pandoc while this waits
    let mut stdin = child.stdin.take().unwrap();
    let input = text.as_bytes().to_vec();
    let feed = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let out = drain(child.stdout.take().unwrap());
    let err = drain(child.stderr.take().unwrap());
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => return Err(e.to_string()),
        }
        let stop = if turn.superseded() {
            Some(SUPERSEDED.to_string())
        } else if start.elapsed() > TIMEOUT {
            Some(format!("pandoc took more than {} s", TIMEOUT.as_secs()))
        } else {
            None
        };
        if let Some(why) = stop {
            let _ = child.kill();
            let _ = child.wait();
            return Err(why);
        }
        std::thread::sleep(Duration::from_millis(4));
    };
    let _ = feed.join();
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if turn.superseded() {
        return Err(SUPERSEDED.into());
    }
    if status.success() { Ok(out) } else { Err(err.trim().to_string()) }
}

fn drain(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// The local images of the fragment named by a key (`src="pw-image:<key>"`) that the page asks the image of once
/// (`preview_image`) and keeps: the key is of the file's path, date and size, so a figure drawn again has another.
/// The images are not written in the HTML, which is made again at each pause of the typing: a paper's figures are
/// megabytes. Pandoc writes a PDF figure as `<embed>`, which shows nothing in the frame: it is made an `<img>`
/// (the page draws its first page).
fn embed(html: &str, dir: &Path, root: Option<&Path>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = [rest.find("<img "), rest.find("<embed ")].into_iter().flatten().min() {
        let (before, tag_on) = rest.split_at(at);
        out.push_str(before);
        let end = tag_on.find('>').map_or(tag_on.len(), |i| i + 1);
        let (tag, after) = tag_on.split_at(end);
        let tag = match tag.strip_prefix("<embed ") {
            Some(attributes) => format!("<img alt=\"\" {attributes}"),
            None => tag.to_string(),
        };
        out.push_str(&embed_tag(&tag, dir, root));
        rest = after;
    }
    out.push_str(rest);
    out
}

fn embed_tag(tag: &str, dir: &Path, root: Option<&Path>) -> String {
    let Some(from) = tag.find(" src=\"").map(|i| i + 6) else { return tag.into() };
    let Some(len) = tag[from..].find('"') else { return tag.into() };
    let src = &tag[from..from + len];
    if src.is_empty() || src.contains(':') || src.starts_with("//") {
        return tag.into();
    }
    let name = percent_decode(&src.replace("&amp;", "&"));
    let file = image_file(name.split(['?', '#']).next().unwrap_or(""), dir, root);
    match image_key(&file) {
        Some(key) => format!("{}{IMAGE}{key}{}", &tag[..from], &tag[from + len..]),
        None => tag.into(),
    }
}

/// What the source of an image of the preview starts with, before its key.
const IMAGE: &str = "pw-image:";
/// The images the previews name, by key: only these are given to a page (`preview_image`).
static IMAGES: std::sync::LazyLock<Mutex<HashMap<String, PathBuf>>> = std::sync::LazyLock::new(Default::default);
/// The most kept: past it the map is emptied (a key asked again after that is of a preview made again).
const IMAGES_MOST: usize = 2000;

/// The key of an image file the preview can show (a known type, under 5 MB), kept with its file; None for another.
fn image_key(file: &Path) -> Option<String> {
    use std::hash::{Hash, Hasher};
    mime_of(file)?;
    let meta = std::fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > LARGEST {
        return None;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (file, meta.len(), meta.modified().ok()).hash(&mut h);
    let key = format!("{:016x}", h.finish());
    let mut images = IMAGES.lock().unwrap();
    if images.len() >= IMAGES_MOST && !images.contains_key(&key) {
        images.clear();
    }
    images.insert(key.clone(), file.to_path_buf());
    Some(key)
}

/// The image a preview names by `key`, as a data URI; None when no preview named it or its file is gone.
#[papers_guard::command]
pub async fn preview_image(key: String) -> Option<String> {
    let file = IMAGES.lock().unwrap().get(&key).cloned()?;
    tauri::async_runtime::spawn_blocking(move || data_uri(&file)).await.ok().flatten()
}

/// The file of an image's path, from the document's folder `dir`. A path from the root (`/images/a.png`) is the
/// computer's, else, when there is no such file, from the folder of the document's project (`root`), as a site
/// writes its paths from its own root.
fn image_file(name: &str, dir: &Path, root: Option<&Path>) -> PathBuf {
    let file = dir.join(name);
    match root {
        Some(root) if name.starts_with('/') && !file.exists() => root.join(name.trim_start_matches('/')),
        _ => file,
    }
}

fn mime_of(file: &Path) -> Option<&'static str> {
    Some(match file.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        _ => return None,
    })
}

/// An image file as a data URI: a known type (a PDF too), under 5 MB; None for any other file or one that cannot be read.
pub(crate) fn data_uri(file: &Path) -> Option<String> {
    let mime = mime_of(file)?;
    if std::fs::metadata(file).ok()?.len() > LARGEST {
        return None;
    }
    Some(format!("data:{mime};base64,{}", base64(&std::fs::read(file).ok()?)))
}

pub(crate) fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%' && i + 2 < b.len())
            .then(|| std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        match hex {
            Some(v) => (out.push(v), i += 3),
            None => (out.push(b[i]), i += 1),
        };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the key of the first image of `html`
    fn key_in(html: &str) -> String {
        let from = html.find(IMAGE).expect(html) + IMAGE.len();
        html[from..from + 16].to_string()
    }
    /// what `preview_image` gives for a key
    fn given(key: &str) -> Option<String> {
        data_uri(&IMAGES.lock().unwrap().get(key).cloned()?)
    }

    #[test]
    fn base64_pads() {
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
    }

    #[test]
    fn a_pdf_figure_is_embedded_as_an_image() {
        let dir = std::env::temp_dir().join(format!("preview-embed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("f.pdf"), b"%PDF").unwrap();
        let html = embed(r#"<figure><embed src="f.pdf" /><figcaption>x</figcaption></figure>"#, &dir, None);
        let key = key_in(&html);
        assert_eq!(html, format!(r#"<figure><img alt="" src="pw-image:{key}" /><figcaption>x</figcaption></figure>"#));
        assert_eq!(given(&key).as_deref(), Some("data:application/pdf;base64,JVBERg=="));
    }

    #[test]
    fn images_from_the_project_root() {
        let root = std::env::temp_dir().join(format!("pw-root-images-{}", std::process::id()));
        let (dir, images) = (root.join("sources"), root.join("images"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&images).unwrap();
        std::fs::write(images.join("a.png"), b"Man").unwrap();
        let html = embed(r#"<img src="/images/a.png" />"#, &dir, Some(&root));
        let uri = given(&key_in(&html));
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(uri.as_deref(), Some("data:image/png;base64,TWFu"), "{html}");
    }

    #[test]
    fn images_embedded() {
        let dir = std::env::temp_dir().join(format!("pw-preview-img-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a b.png"), b"Man").unwrap();
        let html = embed(r#"<p><img src="a%20b.png" alt="x" /><img src="https://x/y.png" /><img src="none.png" /></p>"#, &dir, None);
        assert_eq!(given(&key_in(&html)).as_deref(), Some("data:image/png;base64,TWFu"));
        assert!(html.contains("https://x/y.png") && html.contains("none.png"));
        // the file written again: another key, so the page asks for the new image
        std::fs::write(dir.join("a b.png"), b"Many").unwrap();
        assert_ne!(key_in(&embed(r#"<img src="a%20b.png" />"#, &dir, None)), key_in(&html));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn paper_with_math_and_citation() {
        if pandoc().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("pw-preview-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("refs.bib"),
            "@article{schoof2007,\n author={Schoof, Christian},\n title={Ice sheet grounding line dynamics},\n journal={J. Geophys. Res.},\n year={2007}\n}\n",
        )
        .unwrap();
        let mut text = String::from("---\nbibliography: refs.bib\n---\n\n# Intro\n\nIce flows [@schoof2007]. Inline $a^2$.\n\n$$\\frac{\\partial H}{\\partial t} = -\\nabla\\cdot q$$\n\n");
        for i in 0..400 {
            text.push_str(&format!("Paragraph {i} of words repeated to make a long text, with a citation @schoof2007 and some math $x_{i}$.\n\n"));
        }
        let generation = AtomicU64::new(1);
        let p = render(&text, &dir, None, true, &[], None, Turn { generation: &generation, mine: 1 }).unwrap();
        println!("preview of {} words: {} ms, error {:?}", text.split_whitespace().count(), p.ms, p.error);
        assert!(p.error.is_none(), "{:?}", p.error);
        assert!(p.html.contains("<math"), "MathML");
        assert!(p.html.contains("Schoof"), "citeproc");
        // a missing bibliography: the text still shows, the message too
        let missing = text.replace("refs.bib", "none.bib");
        let p = render(&missing, &dir, None, true, &[], None, Turn { generation: &generation, mine: 1 }).unwrap();
        assert!(p.error.is_some() && p.html.contains("<h1"));
        // superseded: a newer generation
        assert_eq!(render(&text, &dir, None, true, &[], None, Turn { generation: &generation, mine: 0 }).unwrap_err(), SUPERSEDED);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    const SAMPLE: &str = r#"# Intro {#sec:intro}

$$
\frac{\partial H}{\partial t} = -\nabla\cdot(\mathbf{u}H) + \dot{a}
$$ {#eq:mass}

\begin{equation}
  \tau_b = C |u_b|^{m-1} u_b \label{eq:friction}
\end{equation}

Equation @eq:mass and \eqref{eq:friction} give Fig. @fig:loop, see @sec:intro and @tbl:params.

![The hysteresis loop](figures/loop.png){#fig:loop}

| a | b |
|---|---|
| 1 | 2 |

: Parameters {#tbl:params}

Unknown @fig:nope, and a range [@fig:loop; @fig:second].

![Another](figures/second.png){#fig:second}
"#;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pw-preview-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn crossrefs_resolved() {
        if pandoc().is_err() {
            return;
        }
        let dir = scratch("xref");
        let generation = AtomicU64::new(1);
        let p = render(SAMPLE, &dir, None, false, &[], None, Turn { generation: &generation, mine: 1 }).unwrap();
        println!("cross-reference sample: {} ms", p.ms);
        assert!(p.error.is_none(), "{:?}", p.error);
        let h = &p.html;
        assert!(!h.contains("eq:mass?") && !h.contains("fig:loop?"), "{h}");
        assert!(h.contains(r##"<a href="#eq:mass">(1)</a>"##) && !h.contains("Eq.") && h.contains(r#"<span class="eqno">(2)</span>"#), "{h}");
        assert!(h.contains(r#"<span class="eqno">(1)</span>"#) && h.contains(r##"<a href="#eq:friction">(2)</a>"##), "{h}");
        assert!(!h.contains("\\begin{equation}") && !h.contains("{#eq:mass}") && !h.contains("\\label"), "{h}");
        assert_eq!(h.matches("<math").count(), 2, "both equations are MathML: {h}");
        assert!(h.contains("Figure 1: The hysteresis loop") && h.contains("Table 1: Parameters"), "{h}");
        assert!(h.contains(r##"Fig. <a href="#fig:loop">1</a>"##) && h.contains(r##"see <a href="#sec:intro">1</a>"##), "bare numbers: {h}");
        assert!(h.contains("<strong>??</strong>"), "{h}");
        assert!(h.contains(r##"<a href="#fig:loop">1</a> and <a href="#fig:second">2</a>"##), "{h}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn criticmarkup_drawn_as_changes() {
        if pandoc().is_err() {
            return;
        }
        let dir = scratch("critic");
        let generation = AtomicU64::new(1);
        // the settings' default: the marks drawn
        let text = "{++# Added++}\n\nKept {~~old *one*~>new **one**~~}{>>@MP<<} and {--gone\nover two lines--}.\n";
        let p = render(text, &dir, None, false, &[], None, Turn { generation: &generation, mine: 1 }).unwrap();
        assert!(p.error.is_none(), "{:?}", p.error);
        let h = &p.html;
        assert!(h.contains("<span class=\"critic-ins\" data-critic=\"0\">Added</span></h1>"), "{h}");
        assert!(h.contains("<span class=\"critic-del\" data-critic=\"20\">old <em>one</em></span><span class=\"critic-ins\" data-critic=\"20\">new <strong>one</strong></span>"), "{h}");
        assert!(h.contains("<span class=\"critic-note\" data-critic=\"48\">@MP</span>") && !h.contains("{"), "{h}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quarto_crossrefs_with_quarto_words() {
        if pandoc().is_err() {
            return;
        }
        let dir = scratch("quarto");
        let generation = AtomicU64::new(1);
        let text = "# Intro {#sec-intro}\n\n$$\na = b\n$$ {#eq-a}\n\nSee @eq-a, @sec-intro and [@fig-x; @fig-y], @fig-nope.\n\n![X](x.png){#fig-x}\n\n![Y](y.png){#fig-y}\n";
        let p = render(text, &dir, None, false, &[], None, Turn { generation: &generation, mine: 1 }).unwrap();
        assert!(p.error.is_none(), "{:?}", p.error);
        let h = &p.html;
        assert!(h.contains("Equation\u{a0}<a href=\"#eq-a\">1</a>"), "{h}");
        assert!(h.contains("Section\u{a0}<a href=\"#sec-intro\">1</a>"), "{h}");
        assert!(h.contains("Figures\u{a0}<a href=\"#fig-x\">1</a> and <a href=\"#fig-y\">2</a>"), "{h}");
        assert!(h.contains("Figure 1: X") && h.contains("<strong>??</strong>"), "{h}");
        // the front matter's prefix, as Quarto's
        let text = format!("---\ncrossref:\n  fig-prefix: Fig.\n---\n\n{text}");
        let h = render(&text, &dir, None, false, &[], None, Turn { generation: &generation, mine: 1 }).unwrap().html;
        assert!(h.contains("Fig.\u{a0}<a href=\"#fig-x\">1</a> and"), "{h}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn crossref_words_come_from_the_front_matter() {
        if pandoc().is_err() {
            return;
        }
        let dir = scratch("words");
        let generation = AtomicU64::new(1);
        let text = format!("---\ncrossref: {{fig: Fig., figs: Figs., eq: Eq., sec: Sect., tbl: \"\"}}\n---\n\n{SAMPLE}\nThree: [@fig:loop; @fig:second; @fig:loop] and @eq:mass, [@eq:mass; @eq:friction].\n");
        let p = render(&text, &dir, None, false, &[], None, Turn { generation: &generation, mine: 1 }).unwrap();
        assert!(p.error.is_none(), "{:?}", p.error);
        let h = &p.html;
        assert!(h.contains("Fig.\u{a0}<a href=\"#fig:loop\">1</a>"), "{h}");
        assert!(h.contains("Sect.\u{a0}<a href=\"#sec:intro\">1</a>"), "{h}");
        assert!(h.contains("Eq.\u{a0}<a href=\"#eq:mass\">(1)</a>"), "{h}");
        // the plural word for several; a plural not given (eqs) is the singular; an empty word (tbl) is a bare number
        assert!(h.contains("Figs.\u{a0}<a href=\"#fig:loop\">1</a> and <a href=\"#fig:second\">2</a>"), "{h}");
        assert!(h.contains("Figs.\u{a0}<a href=\"#fig:loop\">1</a>, <a href=\"#fig:second\">2</a> and <a href=\"#fig:loop\">1</a>"), "{h}");
        assert!(h.contains("Eq.\u{a0}<a href=\"#eq:mass\">(1)</a> and <a href=\"#eq:friction\">(2)</a>"), "{h}");
        assert!(h.contains("and <a href=\"#tbl:params\">1</a>"), "{h}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn environments_and_refs() {
        if pandoc().is_err() {
            return;
        }
        let dir = scratch("env");
        let generation = AtomicU64::new(1);
        let text = "\\begin{align}\n a &= b \\label{eq:a} \\nonumber\\\\\n c &= d\n\\end{align}\n\n\\begin{gather*}\n x = 1\n\\end{gather*}\n\nSee \\ref{eq:a} and \\eqref{eq:a}, \\ref{nope}.\n";
        let p = render(text, &dir, None, false, &[], None, Turn { generation: &generation, mine: 1 }).unwrap();
        let h = &p.html;
        assert_eq!(h.matches("<math").count(), 2, "{h}");
        assert!(h.contains(r#"<span class="eqno">(1)</span>"#) && !h.contains(r#"eqno">(2)"#), "gather* is not numbered: {h}");
        assert!(h.contains(r##"<a href="#eq:a">1</a> and <a href="#eq:a">(1)</a>"##) && h.contains("<strong>??</strong>"), "{h}");
        assert!(!h.contains("\\label") && !h.contains("\\nonumber"), "{h}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn broken_filter_still_gives_html() {
        if pandoc().is_err() {
            return;
        }
        let dir = scratch("broken");
        let bad = dir.join("bad.lua");
        std::fs::write(&bad, "this is not lua (").unwrap();
        let generation = AtomicU64::new(1);
        let p = render_with("# Title\n\nSome $x^2$ text.\n", &dir, None, false, &[], None, Turn { generation: &generation, mine: 1 }, Some(&bad)).unwrap();
        assert!(p.html.contains("<h1") && p.html.contains("<math"), "{}", p.html);
        assert!(p.error.is_some(), "the message is shown");
        // an error raised while running, outside the filter's own pcall
        std::fs::write(&bad, "function Pandoc(d) error('boom') end").unwrap();
        let p = render_with("# Title\n", &dir, None, false, &[], None, Turn { generation: &generation, mine: 1 }, Some(&bad)).unwrap();
        assert!(p.html.contains("<h1") && p.error.as_deref().is_some_and(|e| e.contains("boom")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// A chapter beside another: its file, and its title (its first heading, else its name).
#[derive(Serialize)]
pub struct Chapter {
    path: String,
    title: String,
}

/// The chapters before and after the text at `path` in its document (the main document's `chapters:`, the main one
/// first); none for a text that is not one of them.
#[derive(Serialize, Default)]
pub struct Neighbours {
    previous: Option<Chapter>,
    next: Option<Chapter>,
}

#[papers_guard::command]
pub fn chapter_neighbours(path: String) -> Neighbours {
    let path = std::path::PathBuf::from(path);
    let Some(files) = write_core::refs::document_files(&path) else {
        return Neighbours::default();
    };
    let same = |a: &std::path::Path| a.canonicalize().ok() == path.canonicalize().ok();
    let Some(at) = files.iter().position(|f| same(f)) else {
        return Neighbours::default();
    };
    let chapter = |i: usize| files.get(i).map(|f| Chapter { path: f.to_string_lossy().into_owned(), title: title_of(f) });
    Neighbours { previous: at.checked_sub(1).and_then(chapter), next: chapter(at + 1) }
}

/// A Markdown file's first heading (`# Title {#sec:x}`: Title), else its name without the extension.
fn title_of(file: &std::path::Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced || !line.starts_with('#') {
            continue;
        }
        let title = line.trim_start_matches('#');
        if !title.starts_with(' ') {
            continue;
        }
        let title = title.split(" {").next().unwrap_or(title).trim();
        if !title.is_empty() {
            return title.to_string();
        }
    }
    file.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Previews made ahead, by file: the text's hash they were made of, and the preview. The chapters before and after
/// the one read, so that going there shows its preview at once.
static READY: std::sync::LazyLock<Mutex<HashMap<PathBuf, (u64, Preview)>>> = std::sync::LazyLock::new(Default::default);
/// The most kept.
const READY_MOST: usize = 6;

/// The hash of `text` as shown: a preview made with the suggestions shown otherwise is not this one.
fn hash_of(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    crate::settings::get().preview_changes.hash(&mut h);
    h.finish()
}

/// The preview of the file at `path` made ahead (the chapter linked before or after the one read), unless made already
/// of its text as it is on disk.
#[papers_guard::command]
pub async fn prepare_preview(window: Webview, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let hash = hash_of(&text);
    if READY.lock().unwrap().get(&path).is_some_and(|(h, _)| *h == hash) {
        return Ok(());
    }
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    tauri::async_runtime::spawn_blocking(move || {
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_else(home);
        let bibs = write_core::refs::main_bibliography(&path, &text);
        let labels = write_core::refs::document_files(&path).and_then(|files| label_table(&app, &label, files));
        // a run of its own: nothing supersedes it
        let generation = AtomicU64::new(1);
        let made = render(&text, &dir, None, true, &bibs, labels.as_deref(), Turn { generation: &generation, mine: 1 })?;
        let mut ready = READY.lock().unwrap();
        if ready.len() >= READY_MOST && !ready.contains_key(&path) {
            let first = ready.keys().next().cloned();
            if let Some(first) = first {
                ready.remove(&first);
            }
        }
        ready.insert(path, (hash, made));
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
