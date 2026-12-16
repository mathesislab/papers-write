//! Projects inside a project: an older project of a subfolder (its own `write.toml`), as when a paper's LaTeX folder
//! was opened as a project before the folder around it. While the folder around is in the bar it claims the files
//! of the one inside (project::find), whose settings then go unused: opening it, the app offers to merge them.

use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::profiles;
use crate::project::{BUILD, MANIFEST, Manifest, NOTES, Project};

/// The projects in the folders under `root` (a `write.toml` of their own), at most three folders down, hidden folders
/// and those of builds left out; by path.
pub fn nested(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || name == BUILD || name == "node_modules" || !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let path = entry.path();
            if path.join(MANIFEST).is_file() {
                out.push(path.clone());
            }
            if depth < 3 {
                walk(&path, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 1, &mut out);
    out.sort();
    out
}

/// Which project's setting is kept where both say one, differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prefer {
    /// the project around (opened now)
    Outer,
    /// the project inside (the older one)
    Inner,
}

/// What merging a project inside into the project around it makes.
#[derive(Debug, Clone, PartialEq)]
pub struct Merge {
    /// the settings of the project around, with those of the one inside: its paths made relative to the folder around
    /// (its main documents, build folder, library, notes, files hidden and shown)
    pub manifest: Manifest,
    /// the settings both say differently, as `"colour: graphite (Chion_latex: teal)"`, the project around's first
    pub differing: Vec<String>,
    /// what of the project inside goes unused: its build profiles, whose commands run in its own folder
    pub left: Vec<String>,
}

/// `inner` (a project in a folder under `outer`'s) merged into `outer`: what `outer` does not say taken from `inner`,
/// what both say differently as `prefer` has it.
pub fn merge(outer: &Project, inner: &Project, prefer: Prefer) -> Merge {
    let rel = inner.root.strip_prefix(&outer.root).unwrap_or(Path::new("")).to_path_buf();
    let here = rel.to_string_lossy().into_owned();
    // a path of the project inside, from the folder around (one from home or absolute as it is)
    let moved = |p: &Path| if p.is_absolute() || p.starts_with("~") { p.to_path_buf() } else { lexical(&rel.join(p)) };
    let (o, i) = (&outer.manifest, &inner.manifest);
    let mut m = o.clone();
    let mut differing = Vec::new();
    let mut pick = |key: &str, ours: &Option<String>, theirs: Option<String>| -> Option<String> {
        match (ours, theirs) {
            (None, theirs) => theirs,
            (Some(a), Some(b)) if *a != b => {
                differing.push(format!("{key}: {a} ({here}: {b})"));
                Some(if prefer == Prefer::Inner { b } else { a.clone() })
            }
            (ours, _) => ours.clone(),
        }
    };
    m.name = pick("name", &o.name, i.name.clone());
    m.short = pick("short name", &o.short, i.short.clone());
    m.colour = pick("colour", &said(&o.colour), said(&i.colour)).and_then(unsaid);
    m.engine = pick("engine", &said(&o.engine), said(&i.engine)).and_then(unsaid);
    m.review = pick("review kept in", &said(&o.review), said(&i.review)).and_then(unsaid);
    m.kind = pick("kind", &said(&o.kind), said(&i.kind)).and_then(unsaid);
    m.gitignore = pick("gitignore", &said(&o.gitignore), said(&i.gitignore)).and_then(unsaid);
    m.show_build = pick("Show Build", &said(&o.show_build), said(&i.show_build)).and_then(unsaid);
    m.show_review = pick("Show Review", &said(&o.show_review), said(&i.show_review)).and_then(unsaid);
    let path = |p: &Option<PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
    m.library = pick("library", &path(&o.library), i.library.as_deref().map(|p| moved(p).to_string_lossy().into_owned()))
        .map(PathBuf::from);
    // its notes kept where they are: the file it had by default (notes.md in its folder) named, if it is there
    let inner_notes = i.notes.as_deref().map(moved).or_else(|| inner.root.join(NOTES).is_file().then(|| rel.join(NOTES)));
    m.notes = pick("notes", &path(&o.notes), inner_notes.map(|p| p.to_string_lossy().into_owned())).map(PathBuf::from);
    // its documents built where they were: its build folder, when the project around has no documents of its own
    let inner_build = (i.build.is_some() || !i.main.is_empty()).then(|| moved(i.build.as_deref().unwrap_or(Path::new(BUILD))));
    m.build = if o.main.is_empty() {
        pick("build folder", &path(&o.build), inner_build.map(|p| p.to_string_lossy().into_owned())).map(PathBuf::from)
    } else {
        o.build.clone()
    };
    for main in i.main.iter().map(|p| moved(p)) {
        if !m.main.contains(&main) {
            m.main.push(main);
        }
    }
    let pattern = |p: &String| format!("{here}/{}", p.trim_start_matches('/'));
    m.hide.extend(i.hide.iter().map(pattern));
    m.show.extend(i.show.iter().map(pattern));
    let mut left = Vec::new();
    let profiles = profiles::dir_of(&inner.root);
    if let Ok(entries) = fs::read_dir(&profiles) {
        let mut names: Vec<String> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect();
        names.sort();
        if !names.is_empty() {
            left.push(format!("the build profiles of {here} ({})", names.join(", ")));
        }
    }
    Merge { manifest: m, differing, left }
}

/// `path` with its `.` and `name/..` taken out (by its text, not the files).
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// A setting as it is written in `write.toml`, to compare and to say.
fn said<T: Serialize>(v: &Option<T>) -> Option<String> {
    let v = serde_json::to_value(v.as_ref()?).ok()?;
    Some(v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
}

/// A setting from what [`said`] made of it.
fn unsaid<T: serde::de::DeserializeOwned>(s: String) -> Option<T> {
    serde_json::from_str(&s).ok().or_else(|| serde_json::from_value(serde_json::Value::String(s)).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("pw-nested-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_projects_inside_but_in_hidden_and_build_folders() {
        let root = folder();
        for dir in ["latex", "a/b/c", "a/b/c/d/e", ".git/x", "build/y", "plain"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for dir in ["latex", "a/b/c", "a/b/c/d/e", ".git/x", "build/y"] {
            fs::write(root.join(dir).join(MANIFEST), "").unwrap();
        }
        fs::write(root.join(MANIFEST), "").unwrap();
        assert_eq!(nested(&root), [root.join("a/b/c"), root.join("latex")]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn merged_the_paths_from_the_folder_around_and_what_differs_as_preferred() {
        let root = folder();
        fs::create_dir_all(root.join("Chion_latex/.papers-write/build")).unwrap();
        fs::write(root.join(MANIFEST), "short = \"chion\"\ncolour = \"graphite\"\n").unwrap();
        fs::write(
            root.join("Chion_latex").join(MANIFEST),
            "name = \"chion\"\nshort = \"chion\"\ncolour = \"teal\"\nmain = \"template.tex\"\nreview = \"in-file\"\n\
             library = \"~/refs.bib\"\nhide = [\"/data/\", \"*.log\"]\n",
        )
        .unwrap();
        fs::write(root.join("Chion_latex/notes.md"), "").unwrap();
        fs::write(root.join("Chion_latex/.papers-write/build/latexmk.toml"), "command = \"latexmk\"\n").unwrap();
        let outer = Project::read(&root).unwrap();
        let inner = Project::read(&root.join("Chion_latex")).unwrap();

        let ours = merge(&outer, &inner, Prefer::Outer);
        let m = &ours.manifest;
        assert_eq!((m.name.as_deref(), m.short.as_deref()), (Some("chion"), Some("chion")));
        assert_eq!(m.colour.map(|c| c.name()), Some("graphite"));
        assert_eq!(m.main, [PathBuf::from("Chion_latex/template.tex")]);
        assert_eq!(m.build, Some(PathBuf::from("Chion_latex/build")));
        assert_eq!(m.notes, Some(PathBuf::from("Chion_latex/notes.md")));
        assert_eq!(m.library, Some(PathBuf::from("~/refs.bib")));
        assert_eq!(m.hide, ["Chion_latex/data/", "Chion_latex/*.log"]);
        assert_eq!(said(&m.review).as_deref(), Some("in-file"));
        assert_eq!(ours.differing, ["colour: graphite (Chion_latex: teal)"]);
        assert_eq!(ours.left, ["the build profiles of Chion_latex (latexmk)"]);

        let theirs = merge(&outer, &inner, Prefer::Inner);
        assert_eq!(theirs.manifest.colour.map(|c| c.name()), Some("teal"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_project_around_with_documents_keeps_its_build_folder_and_adds_the_others() {
        let root = folder();
        fs::create_dir_all(root.join("si")).unwrap();
        fs::write(root.join(MANIFEST), "main = \"paper.md\"\n").unwrap();
        fs::write(root.join("si").join(MANIFEST), "main = [\"si.md\", \"../paper.md\"]\nbuild = \"out\"\n").unwrap();
        let outer = Project::read(&root).unwrap();
        let inner = Project::read(&root.join("si")).unwrap();
        let m = merge(&outer, &inner, Prefer::Outer).manifest;
        assert_eq!(m.build, None);
        assert_eq!(m.main, [PathBuf::from("paper.md"), PathBuf::from("si/si.md")]);
        let _ = fs::remove_dir_all(&root);
    }
}
