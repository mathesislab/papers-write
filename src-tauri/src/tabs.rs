//! The windows and their tabs: papers-tabs (`crates/tabs`, shared with Papers Review), given what Papers Write's
//! pages are. A page is a document's (`doc-N`, documents.rs) or a history's (`history-N`, git.rs); its project is the
//! folder of the `write.toml` above its file. With Settings ▸ Open files as tabs off, each page has a window of its
//! own.

use std::path::{Path, PathBuf};

use tauri::AppHandle;

pub use papers_tabs::*;

/// What Papers Write says of its pages to papers-tabs.
pub struct Write;

impl Host for Write {
    fn background(&self, _app: &AppHandle, dark: bool) -> Option<tauri::window::Color> {
        use crate::settings::Appearance;
        // the pages' --bg (theme.css), light or dark as Settings ▸ Window ▸ Appearance says (System: as the window is)
        let dark = match crate::settings::get().appearance {
            Appearance::System => dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        };
        Some(if dark { tauri::window::Color(0x26, 0x26, 0x28, 0xff) } else { tauri::window::Color(0xf6, 0xf6, 0xf8, 0xff) })
    }

    fn style(&self) -> WindowStyle {
        WindowStyle { title: "Papers Write", size: (1000.0, 720.0), least: (520.0, 360.0) }
    }

    fn path(&self, app: &AppHandle, page: &str) -> Option<PathBuf> {
        crate::documents::path_of(app, page)
    }

    fn title(&self, app: &AppHandle, page: &str) -> String {
        crate::documents::title(crate::documents::path_of(app, page).as_deref())
    }

    fn edited(&self, app: &AppHandle, page: &str) -> bool {
        // changes typed that are not saved yet, or an untitled document: none of it on disk
        crate::documents::is_modified(app, page) || crate::documents::is_untitled(app, page)
    }

    fn project_of(&self, _app: &AppHandle, file: &Path) -> Option<PathBuf> {
        write_core::project::find(file)
    }

    fn unpinned_from(&self, app: &AppHandle, file: &Path) -> Option<PathBuf> {
        crate::projects::with_saved(app, |saved| saved.unpinned.get(file).cloned())
    }

    fn set_unpinned_from(&self, app: &AppHandle, file: &Path, project: Option<&Path>) {
        crate::projects::with_saved(app, |saved| match project {
            Some(root) => saved.unpinned.insert(file.to_path_buf(), root.to_path_buf()),
            None => saved.unpinned.remove(file),
        });
    }

    fn windows(&self, _app: &AppHandle) -> Windows {
        let settings = crate::settings::get();
        match (settings.tabs, settings.project_windows) {
            (false, _) => Windows::PerPage,
            (true, true) => Windows::PerProject,
            (true, false) => Windows::Shared,
        }
    }

    fn open(&self, app: &AppHandle, _root: &Path, file: Option<&Path>) -> Result<String, String> {
        crate::documents::make(app, file.map(Path::to_path_buf)).map_err(|e| e.to_string())
    }

    fn first_file(&self, _app: &AppHandle, root: &Path) -> Result<Option<PathBuf>, String> {
        let project = write_core::project::Project::read(root).ok();
        // a folder of notes: its note changed last, else none (an empty page, which shows the search of the notes)
        if project.as_ref().is_some_and(|p| p.manifest.kind == Some(write_core::project::Kind::Notes)) {
            return Ok(write_core::notes::search(root, "").into_iter().next().map(|n| n.path));
        }
        // its main document, else none: its page of no file (a folder opened shows its files in the sidebar)
        Ok(project.and_then(|p| p.main()))
    }

    fn no_file_page(&self) -> Option<&'static str> {
        // a project with no file open: its frame, and what opens one (routes/no-file)
        Some("/no-file")
    }

    fn asks_before_closing(&self, app: &AppHandle, page: &str) -> bool {
        crate::documents::asks_before_closing(app, page)
    }

    fn focused(&self, app: &AppHandle, page: &str) {
        crate::documents::focused(app, page);
        // Build ▸ Build With and Keep Building (watch), for the project of this tab
        crate::profiles::menu_lists(app);
    }

    fn unload_policy(&self, _app: &AppHandle) -> Option<papers_tabs::Unloading> {
        let s = crate::settings::get();
        Some(papers_tabs::Unloading {
            idle: (s.unload_after > 0).then(|| std::time::Duration::from_secs(u64::from(s.unload_after) * 60)),
            most: s.loaded_tabs.max(1) as usize,
            memory: (s.tabs_memory > 0).then(|| u64::from(s.tabs_memory) << 30),
        })
    }

    fn loaded_at_start(&self, _app: &AppHandle) -> Option<usize> {
        let n = crate::settings::get().tabs_at_start;
        (n > 0).then_some(n as usize)
    }

    fn companion_kind(&self, _app: &AppHandle, page: &str) -> Option<String> {
        page.starts_with("preview-").then(|| "preview".to_string())
    }

    fn open_companion(&self, app: &AppHandle, beside: &str, kind: &str) -> Result<String, String> {
        match kind {
            // beside the text (View ▸ Panes): the text's page shows it there as it loads
            "preview" if matches!(crate::projects::with_saved(app, |saved| saved.panes.clone()).as_str(), "" | "side") => {
                Err("the preview is beside the text".into())
            }
            "preview" => crate::panetabs::open_preview(app, beside),
            _ => Err(format!("no tab of kind {kind}")),
        }
    }

    fn not_loaded(&self, app: &AppHandle, page: &str) {
        let name = self.title(app, page);
        let shown = crate::documents::front(app);
        crate::sheet::tell(
            app,
            shown.as_ref(),
            "Tab Not Loaded",
            format!("{name} could not be loaded. Its tab is still there: choose it again to load it again."),
            crate::sheet::Level::Warning,
        );
    }

    fn closed(&self, app: &AppHandle, page: &str) {
        // a tab closed (not the app quitting): its undo history goes
        if !crate::tabs::keeps_what_closes(app)
            && let Some(path) = crate::documents::path_of(app, page)
        {
            crate::undo::drop_history(app, &path);
        }
        crate::documents::closed(app, page);
        crate::git::closed(app, page);
        crate::panetabs::closed(app, page);
        crate::spelling::closed(app, page);
    }

    fn layout(&self, app: &AppHandle, root: &Path) -> Layout {
        crate::projects::layout(app, root)
    }

    fn save_layouts(&self, app: &AppHandle, layouts: Vec<(PathBuf, Layout)>) {
        crate::projects::save_layouts(app, layouts);
    }

    fn project_closed(&self, app: &AppHandle, root: &Path) {
        crate::projects::closed(app, root);
    }

    fn saved_windows(&self, app: &AppHandle) -> Vec<SavedWindow> {
        crate::projects::saved_windows(app)
    }

    fn save_windows(&self, app: &AppHandle, windows: Vec<SavedWindow>) {
        crate::projects::save_windows(app, windows);
    }

    fn with_sidebars(&self, app: &AppHandle, f: &mut dyn FnMut(&mut Sidebars)) {
        crate::projects::with_sidebars(app, f);
    }
}
