//! What the app keeps between sessions, in its data folder (`state.json`): the projects opened last, the projects
//! of the project bar, the tabs of each project as last left, and the windows open when the app quit (their
//! projects, to open again at the next start). Not in `write.toml`: what the app shows is not the project's.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE: &str = "state.json";
/// The most projects kept among the recent ones.
const RECENT: usize = 20;
/// The most of them in File ▸ Open Recent.
pub const MENU: usize = 10;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// the projects opened, the last first
    pub recent: Vec<PathBuf>,
    /// the projects of the project bar, in order
    pub bar: Vec<PathBuf>,
    /// the tabs of each project as last left
    pub layouts: BTreeMap<PathBuf, Layout>,
    /// the windows open as the app quit, to open again at the next start
    pub windows: Vec<SavedWindow>,
    /// the PDF shown beside each source file (View ▸ Show PDF), as chosen
    pub pdfs: BTreeMap<PathBuf, PathBuf>,
    /// the build profile chosen for each source file, and the last chosen for each project (by its folder); empty:
    /// none, Build builds the document in front
    pub profiles: BTreeMap<PathBuf, String>,
    /// View ▸ Panes as the pages last said it ("side", "tabs", "auto"; empty: side): preview tabs are made again at
    /// the start only in tabs, before any page can say
    pub panes: String,
    /// what was chosen to run in the background of each project, and the document it was chosen from: not started at
    /// the start, shown paused till asked (the Build button's ▶, the PDF shown beside a text)
    pub background: BTreeMap<PathBuf, (String, PathBuf)>,
    /// the output chosen for each source file in the Build menu (a format of its front matter: `revealjs`, `pdf`; Marp's
    /// `html`, `pptx`); none: its first
    pub outputs: BTreeMap<PathBuf, String>,
    /// the files taken out of a project by their tab's pin, and the project, to put them back
    pub unpinned: BTreeMap<PathBuf, PathBuf>,
    /// the projects (by folder) whose saves are followed by a build (Build ▸ Also Build on Save), as Build With says
    pub build_on_save: Vec<PathBuf>,
    /// the sidebar of each project, and the last one changed (`sidebars` and `sidebar` in the file)
    #[serde(flatten)]
    pub sidebars: Sidebars,
}

/// A project's tabs, the projects' sidebars, and a window's projects, as papers-tabs saves them.
pub use crate::tabs::{Layout, SavedWindow, Sidebars};

impl Saved {
    /// What `dir` keeps; nothing when the file is missing or broken.
    pub fn load(dir: &Path) -> Saved {
        fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Written to `dir` atomically; what went wrong is told on stderr, as nothing depends on it.
    pub fn save(&self, dir: &Path) {
        let written = fs::create_dir_all(dir).and_then(|()| {
            let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
            crate::files::write(&dir.join(FILE), &text)
        });
        if let Err(e) = written {
            eprintln!("{}: {e}", dir.join(FILE).display());
        }
    }

    /// A project opened: first of the recent ones, and in the bar (at the end, unless it is there).
    pub fn opened(&mut self, root: &Path) {
        self.recent.retain(|r| r != root);
        self.recent.insert(0, root.to_path_buf());
        self.recent.truncate(RECENT);
        if !self.bar.iter().any(|b| b == root) {
            self.bar.push(root.to_path_buf());
        }
    }

    /// The projects of File ▸ Open Recent: the last opened first, at most [`MENU`].
    pub fn for_menu(&self) -> &[PathBuf] {
        &self.recent[..self.recent.len().min(MENU)]
    }

    /// Open Recent ▸ Clear Menu: the recent projects forgotten (the bar stays).
    pub fn clear_recent(&mut self) {
        self.recent.clear();
    }

    /// A project out of the bar; it stays among the recent ones.
    pub fn removed(&mut self, root: &Path) {
        self.bar.retain(|b| b != root);
    }

    /// A project merged into the one around it (nested.rs): out of the bar and Open Recent, its folder no project now.
    pub fn merged(&mut self, root: &Path) {
        self.bar.retain(|b| b != root);
        self.recent.retain(|r| r != root);
    }

    /// What is kept, with a project's folder moved from `from` to `to` (a tile's Locate…): every path at or under
    /// `from`, in every field (the bar, Open Recent, the tabs, the windows, a file's PDF or build), at or under `to`.
    /// What `to` already had of its own (a key of a map, an item of a list) is kept rather than the moved one.
    pub fn relocated(&self, from: &Path, to: &Path) -> Saved {
        let mut value = serde_json::to_value(self).expect("what is kept is JSON");
        relocate(&mut value, from, to);
        serde_json::from_value(value).expect("paths for paths: the same shape")
    }
}

/// `path` moved from `from` to `to`, if at or under `from`.
fn moved(path: &str, from: &Path, to: &Path) -> Option<String> {
    let rest = Path::new(path).strip_prefix(from).ok()?;
    let at = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
    Some(at.to_string_lossy().into_owned())
}

/// Every string of `value` that is a path at or under `from` (a value, a key) moved to `to`; a list keeps the first
/// of the items that became one, a map the key that was already there.
fn relocate(value: &mut serde_json::Value, from: &Path, to: &Path) {
    use serde_json::Value;
    match value {
        Value::String(s) => {
            if let Some(m) = moved(s, from, to) {
                *s = m;
            }
        }
        Value::Array(items) => {
            let before = items.clone();
            items.iter_mut().for_each(|v| relocate(v, from, to));
            if *items != before {
                let mut seen = std::collections::HashSet::new();
                items.retain(|v| v.as_str().is_none_or(|s| seen.insert(s.to_string())));
            }
        }
        Value::Object(map) => {
            let entries = std::mem::take(map);
            let mut moved_in = Vec::new();
            for (key, mut v) in entries {
                relocate(&mut v, from, to);
                match moved(&key, from, to) {
                    Some(key) => moved_in.push((key, v)),
                    None => {
                        map.insert(key, v);
                    }
                }
            }
            for (key, v) in moved_in {
                map.entry(key).or_insert(v);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sidebars_are_kept_as_two_fields_of_the_file() {
        let json = r#"{"sidebars":{"/a":{"shown":false,"width":300.0,"tab":"outline"}},"sidebar":{"shown":true,"width":250.0,"tab":null}}"#;
        let saved: Saved = serde_json::from_str(json).unwrap();
        assert_eq!(saved.sidebars.sidebars[Path::new("/a")].width, 300.0);
        assert_eq!(saved.sidebars.sidebar.width, 250.0);
        let back = serde_json::to_value(&saved).unwrap();
        assert_eq!(back["sidebars"]["/a"]["tab"], "outline");
        assert_eq!(back["sidebar"]["width"], 250.0);
    }

    #[test]
    fn opened_projects_come_first_once_and_join_the_bar_at_the_end() {
        let mut saved = Saved::default();
        let (a, b) = (Path::new("/a"), Path::new("/b"));
        saved.opened(a);
        saved.opened(b);
        saved.opened(a);
        assert_eq!(saved.recent, [a, b]);
        assert_eq!(saved.bar, [a, b]);
        saved.removed(a);
        assert_eq!(saved.bar, [b]);
        assert_eq!(saved.recent, [a, b]);
    }

    #[test]
    fn the_menu_has_the_last_ten_most_recent_first_and_clearing_it_leaves_the_bar() {
        let mut saved = Saved::default();
        for i in 0..15 {
            saved.opened(Path::new(&format!("/p{i}")));
        }
        let menu = saved.for_menu();
        assert_eq!(menu.len(), MENU);
        assert_eq!((menu[0].as_path(), menu[9].as_path()), (Path::new("/p14"), Path::new("/p5")));
        saved.opened(Path::new("/p0"));
        assert_eq!(saved.for_menu()[0], Path::new("/p0"));
        saved.clear_recent();
        assert!(saved.for_menu().is_empty());
        assert_eq!(saved.bar.len(), 15);
    }

    #[test]
    fn a_project_moved_is_moved_everywhere_what_was_there_kept() {
        let mut saved = Saved::default();
        for root in ["/q", "/old", "/new", "/older"] {
            saved.opened(Path::new(root));
        }
        saved.layouts.insert("/old".into(), Layout { files: vec!["/old/a.md".into()], front: Some("/old/a.md".into()), ..Default::default() });
        saved.layouts.insert("/new".into(), Layout { files: vec!["/new/b.md".into()], ..Default::default() });
        saved.windows.push(SavedWindow { projects: vec!["/old".into(), "/q".into()], ..SavedWindow::default() });
        saved.pdfs.insert("/old/a.md".into(), "/old/build/a.pdf".into());
        let moved = saved.relocated(Path::new("/old"), Path::new("/new"));
        // the bar and Open Recent: in the place of the first of the two, once
        assert_eq!(moved.bar, [Path::new("/q"), Path::new("/new"), Path::new("/older")]);
        assert_eq!(moved.recent, [Path::new("/older"), Path::new("/new"), Path::new("/q")]);
        // the tabs that were there kept; the files of the others moved
        assert_eq!(moved.layouts[Path::new("/new")].files, [Path::new("/new/b.md")]);
        assert_eq!(moved.windows[0].projects, [Path::new("/new"), Path::new("/q")]);
        assert_eq!(moved.pdfs[Path::new("/new/a.md")], Path::new("/new/build/a.pdf"));
        // a folder whose name only begins the same (/older) is another: it stays
        // into a folder of nothing: the same as before, but there
        let alone = Saved { layouts: saved.layouts.clone(), ..Saved::default() }.relocated(Path::new("/old"), Path::new("/else"));
        assert_eq!(alone.layouts[Path::new("/else")].front.as_deref(), Some(Path::new("/else/a.md")));
    }

    #[test]
    fn saved_and_loaded_back_a_broken_file_is_nothing() {
        let dir = std::env::temp_dir().join(format!("papers-write-state-{}", std::process::id()));
        let mut saved = Saved::default();
        saved.opened(Path::new("/p"));
        saved.layouts.insert("/p".into(), Layout { files: vec!["/p/a.md".into(), "/p/b.md".into()], front: Some("/p/b.md".into()), ..Default::default() });
        saved.windows.push(SavedWindow { projects: vec!["/p".into()], ..SavedWindow::default() });
        saved.save(&dir);
        assert_eq!(Saved::load(&dir), saved);
        fs::write(dir.join(FILE), "{").unwrap();
        assert_eq!(Saved::load(&dir), Saved::default());
        // a file of a later version, with keys this one does not know
        fs::write(dir.join(FILE), r#"{"bar": ["/q"], "later": {}}"#).unwrap();
        assert_eq!(Saved::load(&dir).bar, [Path::new("/q")]);
        let _ = fs::remove_dir_all(&dir);
    }
}
