//! What a folder says of itself, as far as it can be read quickly: its version control, its settings, the tools its
//! files are for (Quarto, latexmk), its documents (a LaTeX document with its `\documentclass`, a Markdown text with
//! chapters, a journal of texmark's, a deck of slides), its folder of sources, of outputs, its bibliographies. Each
//! finding says where it comes from, for the user to see what was read and change it (Project Info). Only the folder's
//! top level and its folder of sources are looked at, and only the start of a document is read: nothing runs, nothing
//! is written. Nothing is required: a folder with none of these is a folder all the same.

use std::fs;
use std::io::Read;
use std::path::Path;

use serde::Serialize;

use crate::frontmatter;
use crate::project::MANIFEST;

/// One thing found: what (`git`, `settings`, `quarto`, `latexmk`, `main`, `template`, `deck`, `outputs`,
/// `sources`, `outputs-folder`, `bibliography`), what it says, and where it was read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub what: &'static str,
    pub value: String,
    pub source: String,
}

/// The folders of sources looked in besides the top level.
const SOURCES: [&str; 3] = ["src", "source", "sources"];
/// The folders of outputs, the first there taken: texmark's and LaTeX's, then the web's and Quarto's.
const OUTPUTS: [&str; 6] = ["build", "dist", "_site", "_book", "_output", "out"];
/// The formats of Quarto and pandoc that make slides.
const SLIDES: [&str; 7] = ["revealjs", "beamer", "pptx", "slidy", "slideous", "dzslides", "s5"];
/// How much of a document is read.
const HEAD: u64 = 4096;
/// The most documents read in a folder.
const MOST: usize = 200;

fn found(what: &'static str, value: impl Into<String>, source: impl Into<String>) -> Found {
    Found { what, value: value.into(), source: source.into() }
}

/// The start of a file.
fn head(path: &Path) -> String {
    let mut text = String::new();
    if let Ok(file) = fs::File::open(path) {
        let _ = file.take(HEAD).read_to_string(&mut text);
    }
    text
}

/// What the folder at `root` says of itself (see the module).
pub fn detect(root: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    if let Some(repo) = root.ancestors().find(|d| d.join(".git").exists()) {
        let source = if repo == root { ".git".to_string() } else { format!("{}", repo.join(".git").display()) };
        out.push(found("git", "repository", source));
    }
    if root.join(MANIFEST).is_file() {
        out.push(found("settings", MANIFEST, MANIFEST));
    }
    for name in ["_quarto.yml", "_quarto.yaml"] {
        let path = root.join(name);
        if path.is_file() {
            let text = head(&path);
            let kind = text
                .lines()
                .find_map(|l| l.trim().strip_prefix("type:").map(|t| t.trim().trim_matches(['"', '\'']).to_string()))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "project".into());
            out.push(found("quarto", kind, name));
            break;
        }
    }
    for name in ["latexmkrc", ".latexmkrc"] {
        if root.join(name).is_file() {
            out.push(found("latexmk", "latexmk", name));
            break;
        }
    }
    let mut folders = vec![String::new()];
    for name in SOURCES {
        if root.join(name).is_dir() {
            out.push(found("sources", name, "folder"));
            folders.push(name.to_string());
        }
    }
    for folder in &folders {
        documents(root, folder, &mut out);
    }
    if let Some(name) = OUTPUTS.iter().find(|n| root.join(n).is_dir()) {
        out.push(found("outputs-folder", *name, "folder"));
    }
    for folder in folders.iter().map(String::as_str).chain(["bib", "bibliography", "references"]) {
        let Ok(entries) = fs::read_dir(root.join(folder)) else { continue };
        let mut bibs: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".bib"))
            .map(|n| if folder.is_empty() { n } else { format!("{folder}/{n}") })
            .collect();
        bibs.sort();
        out.extend(bibs.into_iter().map(|b| found("bibliography", b.clone(), b)));
    }
    out
}

/// The documents of `folder` (relative to `root`; "" the top level) that say something of the folder.
fn documents(root: &Path, folder: &str, out: &mut Vec<Found>) {
    let Ok(entries) = fs::read_dir(root.join(folder)) else { return };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| [".md", ".markdown", ".qmd", ".tex"].iter().any(|x| n.ends_with(x)))
        .collect();
    names.sort();
    for name in names.into_iter().take(MOST) {
        let rel = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
        let text = head(&root.join(&rel));
        if name.ends_with(".tex") {
            if text.lines().any(|l| l.trim_start().starts_with("\\documentclass")) {
                out.push(found("main", rel.clone(), "\\documentclass"));
            }
            continue;
        }
        if !frontmatter::chapters(&text).is_empty() {
            out.push(found("main", rel.clone(), "chapters:"));
        }
        if let Some(journal) = frontmatter::value(&text, "journal").or_else(|| frontmatter::value(&text, "template")) {
            out.push(found("template", format!("texmark: {journal}"), rel.clone()));
        }
        if frontmatter::value(&text, "marp").as_deref() == Some("true") {
            out.push(found("deck", "Marp", rel.clone()));
            continue;
        }
        let formats = frontmatter::formats(&text);
        if let Some(slides) = formats.iter().find(|f| SLIDES.contains(&f.rsplit('-').next().unwrap_or(f))) {
            out.push(found("deck", format!("Quarto: {slides}"), rel.clone()));
        } else if !formats.is_empty() {
            out.push(found("outputs", formats.join(", "), rel.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_says_what_it_can_and_nothing_is_required() {
        let root = std::env::temp_dir().join(format!("pw-detect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("src")).unwrap();
        assert!(detect(&root).iter().all(|f| f.what == "sources" || f.what == "git"));
        fs::create_dir_all(root.join("build")).unwrap();
        fs::write(root.join("_quarto.yml"), "project:\n  type: book\n").unwrap();
        fs::write(root.join("src/thesis.tex"), "% a thesis\n\\documentclass{book}\n").unwrap();
        fs::write(root.join("talk.md"), "---\nmarp: true\n---\n# One\n").unwrap();
        fs::write(root.join("slides.qmd"), "---\nformat:\n  talk-revealjs: default\n---\n").unwrap();
        fs::write(root.join("paper.md"), "---\njournal: copernicus\nchapters: [a.md]\n---\n").unwrap();
        fs::write(root.join("refs.bib"), "").unwrap();
        let found = detect(&root);
        let has = |what: &str, value: &str| found.iter().any(|f| f.what == what && f.value == value);
        assert!(has("quarto", "book"));
        assert!(has("main", "src/thesis.tex"));
        assert!(has("main", "paper.md"));
        assert!(has("template", "texmark: copernicus"));
        assert!(has("deck", "Marp"));
        assert!(has("deck", "Quarto: talk-revealjs"));
        assert!(has("outputs-folder", "build"));
        assert!(has("bibliography", "refs.bib"));
        assert!(!root.join(MANIFEST).exists());
        let _ = fs::remove_dir_all(&root);
    }
}
