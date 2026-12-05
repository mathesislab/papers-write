//! The tabs of the windows as plain data: a window's sets of tabs, one per project, the one shown first; each set's
//! pages in order and the one in front. What a window does when a tab comes, is chosen or goes, without the windows.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A window's sets of tabs, the one shown first.
#[derive(Debug, Default)]
pub struct Win {
    pub sets: Vec<Set>,
    /// the project the app was last told the window shows (`newly_shown`)
    told: Option<PathBuf>,
}

/// The tabs of one project in a window (none: files outside any project): their pages in order, the one in front.
#[derive(Debug, Default)]
pub struct Set {
    pub project: Option<PathBuf>,
    pub pages: Vec<String>,
    pub front: Option<String>,
    /// the names of pages that are not files (a history)
    pub titles: HashMap<String, String>,
    /// the page shown while the project has no tab, no file open (`Host::no_file_page`): not a tab, nor saved
    pub no_file: Option<String>,
}

/// What is left of a window once a page went: the page to bring to the front (the one shown went), whether no
/// tab is left, and the project whose last tab went and that stays, to show with no file open.
#[derive(Debug, PartialEq)]
pub struct Removed {
    pub next: Option<String>,
    pub empty: bool,
    pub emptied: Option<PathBuf>,
}

impl Win {
    /// The set of a page: one of its tabs, or its page of no file.
    pub fn set_of(&self, page: &str) -> Option<usize> {
        self.sets.iter().position(|s| s.pages.iter().any(|p| p == page) || s.no_file.as_deref() == Some(page))
    }

    pub fn set_for(&self, project: Option<&Path>) -> Option<usize> {
        self.sets.iter().position(|s| s.project.as_deref() == project)
    }

    /// The set `i` shown first.
    pub fn raise(&mut self, i: usize) {
        let set = self.sets.remove(i);
        self.sets.insert(0, set);
    }

    /// Every page of the window: the tabs, and the pages of no file.
    pub fn pages(&self) -> impl Iterator<Item = &String> {
        self.sets.iter().flat_map(|s| s.pages.iter().chain(s.no_file.iter()))
    }

    /// The project shown.
    pub fn shown(&self) -> Option<&Path> {
        self.sets.first()?.project.as_deref()
    }

    /// The project shown, when the app has not been told of it yet (a window's first, another switched to); it is
    /// told now. Compared with what was told rather than with what was shown before a change, since a project's set
    /// may come to the front before its first page does (`show_project`).
    pub fn newly_shown(&mut self) -> Option<Option<PathBuf>> {
        let now = self.shown().map(Path::to_path_buf);
        (now != self.told).then(|| {
            self.told = now.clone();
            now
        })
    }

    /// The set of `project` shown first, made when new; a loose file (no project) joins whatever is shown.
    pub fn show(&mut self, project: Option<&Path>) {
        let i = match project {
            None if !self.sets.is_empty() => 0,
            _ => match self.set_for(project) {
                Some(i) => i,
                None => {
                    self.sets.insert(0, Set { project: project.map(Path::to_path_buf), ..Set::default() });
                    0
                }
            },
        };
        self.raise(i);
    }

    /// A page as a tab of the set shown, after its tab in front; named `title` if it is not a file. The set's page of
    /// no file, which it takes the place of, is given back to be closed.
    pub fn insert(&mut self, page: &str, title: Option<String>) -> Option<String> {
        if self.sets.is_empty() {
            self.sets.push(Set::default());
        }
        let set = &mut self.sets[0];
        let replaced = set.no_file.take();
        let at = set.front.as_ref().and_then(|f| set.pages.iter().position(|p| p == f)).map_or(set.pages.len(), |i| i + 1);
        set.pages.insert(at, page.to_string());
        if let Some(title) = title {
            set.titles.insert(page.to_string(), title);
        }
        replaced
    }

    /// `page` the page of no file of `project`, whose set has no tab (its last closed, or none to open), and in front
    /// of it. Whether there is such a set.
    pub fn show_no_file(&mut self, project: &Path, page: &str) -> bool {
        match self.set_for(Some(project)) {
            Some(i) if self.sets[i].pages.is_empty() => {
                self.sets[i].no_file = Some(page.to_string());
                self.sets[i].front = Some(page.to_string());
                true
            }
            _ => false,
        }
    }

    /// A page to the front of its set, the set shown.
    pub fn bring(&mut self, page: &str) {
        if let Some(i) = self.set_of(page) {
            self.raise(i);
            self.sets[0].front = Some(page.to_string());
        }
    }

    /// A page gone: the tab after it in front of its set, else the one before. A project whose last tab went stays
    /// with `keep`, to be shown with no file open (`emptied`); else, and when its page of no file goes, its set goes,
    /// the next set shown then. A set of loose files goes with its last tab.
    pub fn remove(&mut self, page: &str, keep: bool) -> Removed {
        let Some(s) = self.set_of(page) else {
            return Removed { next: None, empty: self.sets.is_empty(), emptied: None };
        };
        let set = &mut self.sets[s];
        if set.no_file.as_deref() == Some(page) {
            self.sets.remove(s);
            let next = if s == 0 { self.sets.first().and_then(|s| s.front.clone()) } else { None };
            return Removed { next, empty: self.sets.is_empty(), emptied: None };
        }
        let i = set.pages.iter().position(|p| p == page).unwrap_or(0);
        let was_front = set.front.as_deref() == Some(page);
        set.pages.retain(|p| p != page);
        set.titles.remove(page);
        if was_front {
            set.front = set.pages.get(i).or_else(|| set.pages.last()).cloned();
        }
        let emptied = set.pages.is_empty();
        if emptied && keep && set.project.is_some() {
            set.front = None;
            return Removed { next: None, empty: false, emptied: set.project.clone() };
        }
        if emptied {
            self.sets.remove(s);
        }
        let next = if s == 0 && (was_front || emptied) { self.sets.first().and_then(|s| s.front.clone()) } else { None };
        Removed { next, empty: self.sets.is_empty(), emptied: None }
    }

    /// A page moved to place `to` among the tabs of its set (dragged in the strip, or a step left or right); `to`
    /// past the end puts it last. Whether the order changed.
    pub fn move_to(&mut self, page: &str, to: usize) -> bool {
        let Some(s) = self.set_of(page) else {
            return false;
        };
        let pages = &mut self.sets[s].pages;
        let Some(i) = pages.iter().position(|p| p == page) else {
            return false;
        };
        let to = to.min(pages.len() - 1);
        if i == to {
            return false;
        }
        let page = pages.remove(i);
        pages.insert(to, page);
        true
    }

    /// A tab moved to the set of `project` (none: the loose files'), made when new, shown, the tab in front of it:
    /// a file pinned to a project taken out of it, or put back (the pin of its tab). What is left of the set it came
    /// from, as for a tab gone (`remove`), and the page of no file of the set it joins, to be closed. None when the
    /// page is no tab, or already of that set.
    pub fn transfer(&mut self, page: &str, project: Option<&Path>, keep: bool) -> Option<(Removed, Option<String>)> {
        let s = self.set_of(page)?;
        if self.sets[s].project.as_deref() == project || !self.sets[s].pages.iter().any(|p| p == page) {
            return None;
        }
        let title = self.sets[s].titles.get(page).cloned();
        let removed = self.remove(page, keep);
        let i = match self.set_for(project) {
            Some(i) => i,
            None => {
                self.sets.insert(0, Set { project: project.map(Path::to_path_buf), ..Set::default() });
                0
            }
        };
        self.raise(i);
        let set = &mut self.sets[0];
        let replaced = set.no_file.take();
        set.pages.push(page.to_string());
        set.front = Some(page.to_string());
        if let Some(title) = title {
            set.titles.insert(page.to_string(), title);
        }
        Some((removed, replaced))
    }

    /// A set of loose files with `page` alone given to `project`, the file it now shows being of it.
    pub fn adopt(&mut self, page: &str, project: &Path) -> bool {
        match self.set_of(page) {
            Some(i) if self.sets[i].project.is_none() && self.sets[i].pages.len() == 1 => {
                self.sets[i].project = Some(project.to_path_buf());
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(sets: &[(&str, &[&str])]) -> Win {
        let mut win = Win::default();
        for (project, pages) in sets.iter().rev() {
            win.show(Some(Path::new(project)));
            for page in *pages {
                win.insert(page, None);
                win.bring(page);
            }
        }
        win
    }

    fn fronts(win: &Win) -> Vec<(Option<&Path>, Option<&str>)> {
        win.sets.iter().map(|s| (s.project.as_deref(), s.front.as_deref())).collect()
    }

    #[test]
    fn a_project_shown_is_told_once_even_when_its_set_came_first_empty() {
        let mut w = win(&[("/a", &["1"])]);
        assert_eq!(w.newly_shown(), Some(Some(PathBuf::from("/a"))));
        assert_eq!(w.newly_shown(), None);
        // a project switched to: its set first, empty, then its first page
        w.sets.insert(0, Set { project: Some(PathBuf::from("/b")), ..Set::default() });
        w.insert("2", None);
        w.bring("2");
        assert_eq!(w.newly_shown(), Some(Some(PathBuf::from("/b"))));
        w.bring("1");
        assert_eq!(w.newly_shown(), Some(Some(PathBuf::from("/a"))));
        w.bring("1");
        assert_eq!(w.newly_shown(), None);
    }

    #[test]
    fn a_tab_comes_after_the_one_in_front() {
        let mut w = win(&[("/a", &["1", "2", "3"])]);
        w.bring("1");
        w.insert("4", None);
        assert_eq!(w.sets[0].pages, ["1", "4", "2", "3"]);
    }

    #[test]
    fn a_project_shown_raises_its_set_or_makes_one_and_a_loose_file_joins_the_one_shown() {
        let mut w = win(&[("/a", &["1"]), ("/b", &["2"])]);
        assert_eq!(w.shown(), Some(Path::new("/a")));
        w.show(Some(Path::new("/b")));
        assert_eq!(w.shown(), Some(Path::new("/b")));
        w.show(None);
        assert_eq!(w.shown(), Some(Path::new("/b")));
        w.show(Some(Path::new("/c")));
        assert_eq!(w.sets.len(), 3);
        assert_eq!(w.shown(), Some(Path::new("/c")));
    }

    #[test]
    fn bringing_a_tab_shows_its_set() {
        let mut w = win(&[("/a", &["1"]), ("/b", &["2", "3"])]);
        w.bring("2");
        assert_eq!(fronts(&w), [(Some(Path::new("/b")), Some("2")), (Some(Path::new("/a")), Some("1"))]);
    }

    #[test]
    fn the_tab_in_front_closed_gives_the_front_to_the_next_else_the_one_before() {
        let mut w = win(&[("/a", &["1", "2", "3"])]);
        w.bring("2");
        assert_eq!(w.remove("2", false), Removed { next: Some("3".into()), empty: false, emptied: None });
        assert_eq!(w.remove("3", false), Removed { next: Some("1".into()), empty: false, emptied: None });
    }

    #[test]
    fn a_tab_behind_closed_changes_nothing_shown() {
        let mut w = win(&[("/a", &["1", "2"]), ("/b", &["3"])]);
        assert_eq!(w.remove("1", false), Removed { next: None, empty: false, emptied: None });
        assert_eq!(w.remove("3", false), Removed { next: None, empty: false, emptied: None });
        assert_eq!(w.sets.len(), 1);
    }

    #[test]
    fn the_last_tab_of_the_project_shown_closed_shows_the_project_before_and_the_last_of_all_empties_the_window() {
        let mut w = win(&[("/a", &["1"]), ("/b", &["2"])]);
        assert_eq!(w.remove("1", false), Removed { next: Some("2".into()), empty: false, emptied: None });
        assert_eq!(w.shown(), Some(Path::new("/b")));
        assert_eq!(w.remove("2", false), Removed { next: None, empty: true, emptied: None });
    }

    #[test]
    fn a_project_whose_last_tab_closed_stays_with_its_page_of_no_file_till_a_file_opens() {
        let mut w = win(&[("/a", &["1"]), ("/b", &["2"])]);
        assert_eq!(w.remove("1", true), Removed { next: None, empty: false, emptied: Some(PathBuf::from("/a")) });
        assert_eq!(w.shown(), Some(Path::new("/a")));
        assert!(w.show_no_file(Path::new("/a"), "e"));
        assert_eq!(w.set_of("e"), Some(0));
        assert!(w.sets[0].pages.is_empty());
        assert_eq!(fronts(&w)[0], (Some(Path::new("/a")), Some("e")));
        assert!(w.pages().any(|p| p == "e"));
        // a file opened: its tab takes the place of the page of no file
        assert_eq!(w.insert("3", None), Some("e".into()));
        assert_eq!(w.sets[0].pages, ["3"]);
        assert_eq!(w.set_of("e"), None);
        assert!(!w.show_no_file(Path::new("/a"), "f"));
    }

    #[test]
    fn the_page_of_no_file_closed_takes_its_project_away() {
        let mut w = win(&[("/a", &["1"]), ("/b", &["2"])]);
        w.remove("1", true);
        w.show_no_file(Path::new("/a"), "e");
        assert_eq!(w.remove("e", true), Removed { next: Some("2".into()), empty: false, emptied: None });
        assert_eq!(w.shown(), Some(Path::new("/b")));
    }

    #[test]
    fn loose_files_go_with_their_last_tab_kept_or_not() {
        let mut w = Win::default();
        w.show(None);
        w.insert("1", None);
        assert_eq!(w.remove("1", true), Removed { next: None, empty: true, emptied: None });
    }

    #[test]
    fn a_tab_moved_takes_its_place_among_those_of_its_set() {
        let mut w = win(&[("/p", &["a", "b", "c"]), ("/q", &["d"])]);
        assert!(w.move_to("a", 2));
        assert_eq!(w.sets[0].pages, ["b", "c", "a"]);
        assert!(w.move_to("a", 0));
        assert_eq!(w.sets[0].pages, ["a", "b", "c"]);
        assert!(w.move_to("b", 99));
        assert_eq!(w.sets[0].pages, ["a", "c", "b"]);
        assert!(!w.move_to("b", 2));
        assert!(!w.move_to("d", 1));
        assert!(!w.move_to("none", 0));
    }

    #[test]
    fn a_loose_tab_alone_is_adopted_by_the_project_of_its_file() {
        let mut w = Win::default();
        w.show(None);
        w.insert("1", None);
        assert!(w.adopt("1", Path::new("/a")));
        assert_eq!(w.shown(), Some(Path::new("/a")));
        w.insert("2", None);
        assert!(!w.adopt("2", Path::new("/b")));
    }

    #[test]
    fn a_tab_moves_out_of_its_project_to_the_loose_files_and_back() {
        let mut w = win(&[("/a", &["p1", "p2"])]);
        let (removed, replaced) = w.transfer("p2", None, true).unwrap();
        assert_eq!(removed.emptied, None);
        assert_eq!(replaced, None);
        assert_eq!(w.shown(), None);
        assert_eq!(w.sets[0].pages, ["p2"]);
        assert_eq!(w.sets[0].front.as_deref(), Some("p2"));
        assert_eq!(w.sets[w.set_for(Some(Path::new("/a"))).unwrap()].pages, ["p1"]);
        // back: into its project's set, the loose set gone with its last tab
        w.transfer("p2", Some(Path::new("/a")), true).unwrap();
        assert_eq!(w.shown(), Some(Path::new("/a")));
        assert_eq!(w.sets.len(), 1);
        assert_eq!(w.sets[0].pages, ["p1", "p2"]);
        // a project's last tab moved out: the project stays, to show with no file
        let mut w = win(&[("/a", &["p1"])]);
        let (removed, _) = w.transfer("p1", None, true).unwrap();
        assert_eq!(removed.emptied.as_deref(), Some(Path::new("/a")));
        assert!(w.transfer("p1", None, true).is_none());
    }
}
