//! The app's settings, in its data folder (`settings.json`), set in the Settings window (`settings`, `set_settings`).
//! A change is kept at once and every window told (`settings-changed`). They are read from threads that have no app
//! handle (finding a tool, who the user is), so the current ones are kept here, in one place, for the whole process.

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock, RwLock};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

const FILE: &str = "settings.json";

/// What the preview beside the text shows (in a tab of its own it always follows the view): the block the cursor is
/// in, or the block at the top of the text's view (and the text follows the preview as it is scrolled).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewFollows {
    #[default]
    Cursor,
    View,
}

/// The font of the editors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EditorFont {
    #[default]
    System,
    Serif,
    Mono,
}

/// The colours of the windows: the system's, or light or dark whatever the system's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// What Tab puts in at the cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Indent {
    /// two spaces
    #[default]
    Two,
    /// four spaces
    Four,
    /// a tab character
    Tab,
}

/// The project bar at the left of the windows: always there, there while the pointer is at the window's left edge
/// (over the page, as the Ubuntu dock), or not at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectBar {
    #[default]
    Shown,
    Hover,
    Hidden,
}

/// The number of colours of the review's authors (`--review-1` … `--review-6` of the editor).
pub const REVIEW_COLOURS: u8 = 6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// the font of the editors and its size (points)
    pub editor_font: EditorFont,
    pub editor_size: f64,
    pub indent: Indent,
    /// the text a column of a readable width, a margin on each side down to a narrow window
    pub readable_width: bool,
    /// the width of that column (em), dragged at its edges or set from View and the toolbar
    pub text_width: f64,
    /// light or dark, or as the system is
    pub appearance: Appearance,
    /// the windows' zoom, all they show (⌘= ⌘− ⌘0 on a text): 1 is as designed
    pub zoom: f64,
    /// the interface as large as the text asks: text set larger than the default makes the windows larger (`scale`)
    pub interface_follows_text: bool,
    pub line_numbers: bool,
    /// Live Preview: the Markdown shown rendered in the editor but for the lines the cursor is on, the figures under
    /// their lines (in a LaTeX file, only the figures). The key is the one of the option it was, "Figures in the text"
    pub inline_figures: bool,
    /// the spelling of the text checked as it is typed
    pub spelling: bool,
    /// a file written as it is typed (half a second after the typing stops); off: only when saved (⌘S), the text typed
    /// kept meanwhile as a draft (drafts.rs)
    pub autosave: bool,
    /// the user's own sequences typed that become symbols, each with what it becomes; an empty replacement turns off
    /// a default sequence
    pub symbols: Vec<(String, String)>,

    /// who the user is in the review: empty, the git configuration's (the system's) name and e-mail
    pub review_name: String,
    pub review_email: String,
    /// the user's initials, put after the suggestions they make in the text itself (CriticMarkup: `{>>@MP<<}`);
    /// empty: none
    pub review_initials: String,
    /// the user's colour among the review's authors, 1 to 6; none: from the name, as everyone's
    pub review_colour: Option<u8>,

    /// the preview scrolled to the block the cursor is in, or to what the text shows
    pub preview_follows: PreviewFollows,
    /// the suggestions in the text itself (CriticMarkup) in the preview: marked, all accepted, or all rejected
    pub preview_changes: write_core::review::critic::view::Shown,

    /// the tools, each the file to run; empty: found as usual (PATH and the folders the app looks in)
    pub texmark_path: String,
    pub quarto_path: String,
    pub latexmk_path: String,
    pub pandoc_path: String,

    /// Read Aloud: the command given the text, `{text}` standing for it (else it is the command's input), such as
    /// `bard --text {text}`; empty: no Read Aloud in the menus
    pub read_aloud: String,

    /// each project in a window of its own, with no project bar (switched between as windows are); off: the projects
    /// in one window, switched between by the project bar
    pub project_windows: bool,
    /// a thin bar in the project's colour along the top of its windows
    pub project_colour_bar: bool,
    /// the project bar: always shown, shown on hover at the window's left edge, or hidden
    pub project_bar: ProjectBar,
    /// look for updates at start and twice a day; they are installed only when asked
    pub check_updates: bool,
    /// the tabs not shown for this long have their page unloaded (minutes; 0: never), and at most this many keep
    /// theirs, the most recently shown (0: no limit; Settings ▸ Window): a tab comes back as it was when shown again.
    /// By default none is unloaded, as switching to an unloaded tab waits for its page
    pub unload_after: u32,
    pub loaded_tabs: u32,
    /// the most memory the app takes (GB; 0: no limit), its pages' processes with it: beyond, the least recently
    /// shown tabs are unloaded too (Linux)
    pub tabs_memory: u32,
    /// the tabs of each window loaded at the start: the one in front, then the most recently shown (0: all); the
    /// others as they are shown
    pub tabs_at_start: u32,
    /// which defaults of the tabs' unloading the file was written with: none (files of before 0.8.1), those of
    /// 15 or 60 minutes and 10 or 20 tabs, replaced at the start by the current ones when left as they were
    #[serde(default)]
    pub tabs_defaults: u32,
}

/// The defaults of the tabs' unloading the settings are written with now (`Settings::tabs_defaults`).
const TABS_DEFAULTS: u32 = 1;

impl Default for Settings {
    fn default() -> Self {
        Settings {
            editor_font: EditorFont::default(),
            editor_size: 13.5,
            indent: Indent::default(),
            readable_width: true,
            text_width: 46.0,
            appearance: Appearance::System,
            zoom: 1.0,
            interface_follows_text: true,
            line_numbers: false,
            inline_figures: false,
            spelling: true,
            // off by default: a file is written when saved (⌘S), what is typed kept meanwhile as a draft
            autosave: false,
            symbols: Vec::new(),
            review_name: String::new(),
            review_email: String::new(),
            review_initials: String::new(),
            review_colour: None,
            preview_follows: PreviewFollows::Cursor,
            preview_changes: Default::default(),
            texmark_path: String::new(),
            quarto_path: String::new(),
            latexmk_path: String::new(),
            pandoc_path: String::new(),
            read_aloud: String::new(),
            project_windows: false,
            project_colour_bar: false,
            project_bar: ProjectBar::Shown,
            check_updates: true,
            unload_after: 0,
            loaded_tabs: 0,
            tabs_memory: 5,
            tabs_at_start: 0,
            tabs_defaults: TABS_DEFAULTS,
        }
    }
}

impl Settings {
    /// What `dir` keeps; the defaults when the file is missing or broken, and keys this version does not know are
    /// left alone.
    pub fn load(dir: &Path) -> Settings {
        std::fs::read_to_string(dir.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_str::<Settings>(&text).ok())
            .map(Settings::normalised)
            .map(Settings::migrated)
            .unwrap_or_default()
    }

    /// The tabs' unloading of a file written with earlier defaults: when left at those (60 or 15 minutes, 20 or 10
    /// tabs, 1 at the start), the current ones (nothing unloaded, all loaded at the start); a value changed by hand is
    /// kept. Once: the file says which defaults it has.
    fn migrated(mut self) -> Settings {
        if self.tabs_defaults < TABS_DEFAULTS {
            if matches!(self.unload_after, 60 | 15) {
                self.unload_after = 0;
            }
            if matches!(self.loaded_tabs, 20 | 10) {
                self.loaded_tabs = 0;
            }
            if self.tabs_at_start == 1 {
                self.tabs_at_start = 0;
            }
            self.tabs_defaults = TABS_DEFAULTS;
        }
        self
    }

    /// Written to `dir` atomically; what went wrong is told on stderr, as nothing depends on it.
    pub fn save(&self, dir: &Path) {
        let written = std::fs::create_dir_all(dir).and_then(|()| {
            let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
            crate::files::write(&dir.join(FILE), &text)
        });
        if let Err(e) = written {
            eprintln!("{}: {e}", dir.join(FILE).display());
        }
    }

    /// The settings with what cannot be used put right: texts trimmed, the size and the colour in their ranges.
    pub fn normalised(mut self) -> Settings {
        for text in [&mut self.review_name, &mut self.review_email, &mut self.review_initials, &mut self.texmark_path, &mut self.quarto_path, &mut self.latexmk_path, &mut self.pandoc_path] {
            *text = text.trim().to_string();
        }
        self.editor_size = if self.editor_size.is_finite() { self.editor_size.clamp(9.0, 32.0) } else { Settings::default().editor_size };
        self.review_colour = self.review_colour.filter(|c| (1..=REVIEW_COLOURS).contains(c));
        self.zoom = if self.zoom.is_finite() && self.zoom > 0.0 { self.zoom.clamp(ZOOM.0, ZOOM.1) } else { 1.0 };
        self.text_width = if self.text_width.is_finite() {
            self.text_width.clamp(TEXT_WIDTH.0, TEXT_WIDTH.1)
        } else {
            Settings::default().text_width
        };
        self
    }

    /// How much the windows are scaled: the zoom, and with the interface following the text, as much again as the text
    /// is larger than the default (the interface's text then about `INTERFACE` of the editor's; the editors draw their
    /// text that much smaller, `textScale` of settings.ts, so that it stays the size set). Never smaller than the zoom.
    pub fn scale(&self) -> f64 {
        let follow = if self.interface_follows_text { (INTERFACE * self.editor_size / INTERFACE_SIZE).max(1.0) } else { 1.0 };
        self.zoom * follow
    }

    /// The file set for the tool `name` (texmark, quarto, latexmk, pandoc); none when it is to be found as usual.
    pub fn tool(&self, name: &str) -> Option<PathBuf> {
        let set = match name {
            "texmark" => &self.texmark_path,
            "quarto" => &self.quarto_path,
            "latexmk" => &self.latexmk_path,
            "pandoc" => &self.pandoc_path,
            _ => return None,
        };
        (!set.is_empty()).then(|| PathBuf::from(set))
    }
}

static CURRENT: LazyLock<RwLock<Settings>> = LazyLock::new(|| RwLock::new(Settings::default()));
static DIR: OnceLock<PathBuf> = OnceLock::new();

/// The settings read from the data folder, to be the current ones (when the app is set up).
pub fn init(app: &AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        *CURRENT.write().unwrap() = Settings::load(&dir);
        let _ = DIR.set(dir);
    }
    chosen_tools(&get());
    themed(app, get().appearance);
}

/// The windows' own parts (title bar, menus, dialogs) light or dark as the settings say; the pages follow the
/// settings themselves (`data-theme`).
fn themed(app: &AppHandle, appearance: Appearance) {
    app.set_theme(match appearance {
        Appearance::System => None,
        Appearance::Light => Some(tauri::Theme::Light),
        Appearance::Dark => Some(tauri::Theme::Dark),
    });
}

/// The tools the settings name, where the core finds them itself (pandoc, for the Word round trip).
fn chosen_tools(settings: &Settings) {
    let pandoc = settings.pandoc_path.trim();
    write_core::exchange::set_pandoc((!pandoc.is_empty()).then(|| PathBuf::from(pandoc)));
}

/// The current settings.
pub fn get() -> Settings {
    CURRENT.read().unwrap().clone()
}

/// `settings` the current ones: kept in the data folder, and every window told.
fn put(app: &AppHandle, settings: Settings) {
    let settings = settings.normalised();
    let (who_changed, appearance_changed) = {
        let mut current = CURRENT.write().unwrap();
        let changed = (&current.review_name, &current.review_email, current.review_colour)
            != (&settings.review_name, &settings.review_email, settings.review_colour);
        let appearance = current.appearance != settings.appearance;
        *current = settings.clone();
        (changed, appearance)
    };
    chosen_tools(&settings);
    themed(app, settings.appearance);
    // the windows' own background, which shows before a page is drawn
    if appearance_changed {
        crate::tabs::repaint(app);
    }
    for webview in app.webviews().values() {
        let _ = webview.set_zoom(settings.scale());
    }
    if let Some(dir) = DIR.get() {
        settings.save(dir);
    }
    // the windows' reviews know the user before the pages are told to ask who it is
    if who_changed {
        crate::review::identity_changed(app);
    }
    // the menu's items changed on the main thread, not waited for (from a command's thread, waiting for the main
    // thread while it waits for something of this one would hang the app)
    let (handle, shown) = (app.clone(), settings.clone());
    let _ = app.run_on_main_thread(move || {
        sync_menu(&handle, &shown);
        crate::menu::read_aloud_item(&handle, Some(!shown.read_aloud.trim().is_empty()), None);
    });
    if let Err(e) = app.emit("settings-changed", settings) {
        eprintln!("settings-changed: {e}");
    }
}

/// View ▸ Show Project Bar on Hover: the bar on hover, or always shown again.
pub fn toggle_project_bar(app: &AppHandle) {
    let mut settings = get();
    settings.project_bar = if settings.project_bar == ProjectBar::Hover { ProjectBar::Shown } else { ProjectBar::Hover };
    put(app, settings);
}

/// The project bar's pin: pinned (always shown), or sliding in on hover.
#[papers_guard::command]
pub fn pin_project_bar(app: AppHandle) {
    toggle_project_bar(&app);
}

/// The check marks of View ▸ Show Project Bar on Hover and Live Preview, as the settings say.
fn sync_menu(app: &AppHandle, settings: &Settings) {
    if let Some(item) = app.menu().and_then(|m| m.get("project-bar")).and_then(|k| k.as_check_menuitem().cloned()) {
        // macOS: Show Project Bar on Hover; elsewhere Pin the Project Bar (the other way round)
        let _ = item.set_checked((settings.project_bar == ProjectBar::Hover) == cfg!(target_os = "macos"));
    }
    if let Some(item) = app.menu().and_then(|m| m.get("figures-inline")).and_then(|k| k.as_check_menuitem().cloned()) {
        let _ = item.set_checked(settings.inline_figures);
    }
    // no project bar with a window for each project
    if let Some(item) = app.menu().and_then(|m| m.get("project-bar")).and_then(|k| k.as_check_menuitem().cloned()) {
        let _ = item.set_enabled(!settings.project_windows);
    }
}

/// The narrowest and widest column of text (em).
pub const TEXT_WIDTH: (f64, f64) = (24.0, 120.0);
/// How much View ▸ Wider Text and Narrower Text change it (em).
const TEXT_STEP: f64 = 4.0;

/// The column of text set to `width` (em), or none: as wide as the window (dragged at its edges, the toolbar's
/// control).
#[papers_guard::command]
pub fn set_text_width(app: AppHandle, width: Option<f64>) {
    let mut settings = get();
    match width {
        Some(w) => (settings.readable_width, settings.text_width) = (true, w),
        None => settings.readable_width = false,
    }
    put(&app, settings);
}

/// View ▸ Wider Text (`by` > 0) and Narrower Text: the column a step wider or narrower (a column again when the text
/// was as wide as the window).
pub fn step_text_width(app: &AppHandle, by: f64) {
    let mut settings = get();
    if settings.readable_width {
        settings.text_width += by * TEXT_STEP;
    }
    settings.readable_width = true;
    put(app, settings);
}

/// The window zoomed a step in or out (the toolbar's A+ and A−), all it shows.
#[papers_guard::command]
pub fn zoom_window(app: AppHandle, by: f64) {
    step_zoom(&app, by);
}

/// Light, dark, or as the system is (View ▸ Appearance, the toolbar).
#[papers_guard::command]
pub fn set_appearance(app: AppHandle, appearance: Appearance) {
    let mut settings = get();
    settings.appearance = appearance;
    put(&app, settings);
}

/// View ▸ Full Width: the text as wide as the window, or a column again.
pub fn toggle_full_width(app: &AppHandle) {
    let mut settings = get();
    settings.readable_width = !settings.readable_width;
    put(app, settings);
}

/// View ▸ Live Preview: the text shown rendered but where the cursor is, or as typed.
pub fn toggle_inline_figures(app: &AppHandle) {
    let mut settings = get();
    settings.inline_figures = !settings.inline_figures;
    put(app, settings);
}

/// The toolbar's Live Preview (M↓): as View ▸ Live Preview.
#[papers_guard::command]
pub fn toggle_live_preview(app: AppHandle) {
    toggle_inline_figures(&app);
}

/// The settings, for the Settings window and the document pages; the page asking zoomed as they say.
#[papers_guard::command]
pub fn settings(webview: tauri::Webview) -> Settings {
    let settings = get();
    if settings.scale() != 1.0 {
        let _ = webview.set_zoom(settings.scale());
    }
    settings
}

/// The interface's text (px, theme.css) and the share of the editor's text it is, when it follows it.
const INTERFACE_SIZE: f64 = 13.0;
const INTERFACE: f64 = 0.85;

/// The least and most zoom of the windows.
const ZOOM: (f64, f64) = (0.5, 2.0);

/// ⌘= and ⌘− on a text, View ▸ Zoom In and Zoom Out, the toolbar's A+ and A− (`by` 1 or −1): the windows zoomed a
/// step in or out, all they show (text, icons, fields); ⌘0, View ▸ Actual Size (`by` 0): as designed.
pub fn step_zoom(app: &AppHandle, by: f64) {
    let mut settings = get();
    settings.zoom = if by == 0.0 { 1.0 } else { ((settings.zoom + by * 0.1) * 10.0).round() / 10.0 };
    put(app, settings);
}

/// The preview following the cursor or the view (the preview's ▾).
#[papers_guard::command]
pub fn set_preview_follows(app: AppHandle, how: PreviewFollows) {
    let mut settings = get();
    settings.preview_follows = how;
    put(&app, settings);
}

/// The suggestions in the preview marked, all accepted or all rejected (the preview's ▾).
#[papers_guard::command]
pub fn set_preview_changes(app: AppHandle, how: write_core::review::critic::view::Shown) {
    let mut settings = get();
    settings.preview_changes = how;
    put(&app, settings);
}

/// The Settings window, at `section` (a menu's Settings…).
#[papers_guard::command]
pub fn show_settings(app: AppHandle, section: Option<String>) {
    show(&app, section.as_deref());
}

/// The settings changed in the Settings window.
#[papers_guard::command]
pub async fn set_settings(app: AppHandle, mut settings: Settings) {
    // the projects' windows changed only once asked (`set_project_windows`)
    let asked = settings.project_windows;
    settings.project_windows = get().project_windows;
    put(&app, settings);
    if asked != get().project_windows {
        set_project_windows(&app, asked);
    }
}

/// Settings ▸ Window ▸ Projects: after asking, the open windows regrouped at once (each
/// project to a window of its own, or all into the window in front); with untitled text open, nothing is moved till it
/// is saved or closed.
pub fn set_project_windows(app: &AppHandle, on: bool) {
    // the check mark and the Settings window as they were till it is done
    put(app, get());
    if crate::documents::untitled_with_text(app) {
        crate::sheet::tell(app, None, "Windows", "Save or close the untitled text first: it has no file to be opened again from.", crate::sheet::Level::Warning);
        return;
    }
    let (message, button) = if on {
        ("Each open project moves to a window of its own, and the project bar goes: switch between projects as between windows. Loose files go to a window of their own.", "Separate Windows")
    } else {
        ("The open projects come together in the window in front, switched between by the project bar.", "One Window")
    };
    let handle = app.clone();
    crate::sheet::ask_then(app, None, "Windows", message, crate::sheet::Level::Info, &[button, "Cancel"], move |answer| {
        if answer.as_deref() == Some("Cancel") || answer.is_none() {
            return;
        }
        let mut settings = get();
        settings.project_windows = on;
        put(&handle, settings);
        if let Err(e) = crate::tabs::regroup(&handle) {
            crate::sheet::tell(&handle, None, "Windows", e, crate::sheet::Level::Warning);
        }
        let _ = handle.emit("projects-changed", ());
    });
}

/// The label of the Settings window: one, not a document.
pub const WINDOW: &str = "settings";

/// The Settings window: the one open brought forward, else made; at the tab `section` (`updates`) when it is given.
pub fn show(app: &AppHandle, section: Option<&str>) {
    if let Some(window) = app.get_webview_window(WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        if let Some(section) = section {
            let _ = app.emit_to(WINDOW, "section", section);
        }
        return;
    }
    let url = match section {
        Some(section) => format!("/settings#{section}"),
        None => "/settings".to_string(),
    };
    let builder = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App(url.into()))
        .title("Settings")
        .inner_size(600.0, 680.0)
        .min_inner_size(480.0, 420.0);
    // a window of its own, not a tab of a document's (macOS)
    #[cfg(target_os = "macos")]
    let builder = builder.tabbing_identifier("papers-write-settings");
    let built = builder.build();
    match built {
        Ok(window) => {
            let _ = window.set_focus();
        }
        Err(e) => eprintln!("Settings: {e}"),
    }
}

/// Where each tool is found as usual (not what the settings say), for the Settings window to show.
#[derive(Serialize)]
pub struct Found {
    texmark: Option<String>,
    quarto: Option<String>,
    latexmk: Option<String>,
    pandoc: Option<String>,
}

#[papers_guard::command]
pub fn tools_found() -> Found {
    let found = |name| crate::build::found_tool(name).ok().map(|p| p.to_string_lossy().into_owned());
    Found { texmark: found("texmark"), quarto: found("quarto"), latexmk: found("latexmk"), pandoc: found("pandoc") }
}

/// A file chosen for the tool `name`; none when the dialog was cancelled.
#[papers_guard::command]
pub async fn choose_tool(app: AppHandle, name: String) -> Option<String> {
    app.dialog()
        .file()
        .set_title(format!("Choose {name}"))
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("papers-write-settings-{name}-{}", std::process::id()))
    }

    #[test]
    fn updates_are_looked_for_unless_turned_off() {
        assert!(Settings::default().check_updates);
        assert!(serde_json::from_str::<Settings>("{}").unwrap().check_updates);
        assert!(!serde_json::from_str::<Settings>(r#"{"check_updates": false}"#).unwrap().check_updates);
    }

    #[test]
    fn the_defaults_are_the_app_as_it_was_without_settings() {
        let s = Settings::default();
        assert_eq!((s.editor_font, s.editor_size, s.indent), (EditorFont::System, 13.5, Indent::Two));
        assert!(s.readable_width && !s.line_numbers && s.spelling && s.symbols.is_empty());
        assert!((s.review_name.as_str(), s.review_email.as_str(), s.review_colour) == ("", "", None));
        assert!(s.preview_follows == PreviewFollows::Cursor && !s.project_windows && !s.project_colour_bar);
        assert!(["texmark", "quarto", "latexmk", "pandoc"].iter().all(|t| s.tool(t).is_none()));
        assert!((s.unload_after, s.loaded_tabs, s.tabs_at_start) == (0, 0, 0));
        // a file with nothing in it is the defaults
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap().migrated(), s);
    }

    #[test]
    fn the_tabs_left_at_earlier_defaults_take_the_current_ones_once() {
        let old: Settings = serde_json::from_str(r#"{"unload_after": 15, "loaded_tabs": 10, "tabs_at_start": 1}"#).unwrap();
        let new = old.migrated();
        assert!((new.unload_after, new.loaded_tabs, new.tabs_at_start, new.tabs_defaults) == (0, 0, 0, TABS_DEFAULTS));
        // a value chosen by hand stays
        let chosen: Settings = serde_json::from_str(r#"{"unload_after": 5, "loaded_tabs": 20, "tabs_at_start": 3}"#).unwrap();
        let kept = chosen.migrated();
        assert!((kept.unload_after, kept.loaded_tabs, kept.tabs_at_start) == (5, 0, 3));
        // once: the earlier defaults chosen again later are left
        let again: Settings = serde_json::from_str(r#"{"unload_after": 60, "tabs_defaults": 1}"#).unwrap();
        assert_eq!(again.migrated().unload_after, 60);
    }

    #[test]
    fn a_missing_key_keeps_its_default() {
        let s: Settings = serde_json::from_str(r#"{"project_windows": true, "indent": "tab"}"#).unwrap();
        assert!(s.project_windows && s.preview_follows == PreviewFollows::Cursor);
        assert_eq!(s.indent, Indent::Tab);
    }

    #[test]
    fn keys_this_version_does_not_know_are_tolerated() {
        // menu_bar: the app stayed in the menu bar, before it stayed in the Dock; tabs: each file in a window of its
        // own, before the tabs were the only way
        let s: Settings = serde_json::from_str(r#"{"menu_bar": false, "tabs": false, "later": {"a": 1}}"#).unwrap();
        assert!(!s.project_windows);
    }

    #[test]
    fn saved_and_loaded_back_a_missing_or_broken_file_is_the_defaults() {
        let dir = dir("round");
        assert_eq!(Settings::load(&dir), Settings::default());
        let settings = Settings {
            editor_font: EditorFont::Serif,
            editor_size: 16.0,
            indent: Indent::Four,
            readable_width: false,
            text_width: 60.0,
            appearance: Appearance::Dark,
            zoom: 1.2,
            interface_follows_text: false,
            line_numbers: true,
            inline_figures: true,
            spelling: false,
            autosave: false,
            symbols: vec![("(c)".into(), "©".into()), ("->".into(), String::new())],
            review_name: "A. Reviewer".into(),
            review_email: "a@example.org".into(),
            review_initials: "AR".into(),
            review_colour: Some(3),
            preview_follows: PreviewFollows::View,
            preview_changes: write_core::review::critic::view::Shown::Accepted,
            texmark_path: "/opt/bin/texmark".into(),
            quarto_path: "/opt/bin/quarto".into(),
            latexmk_path: "/opt/bin/latexmk".into(),
            pandoc_path: "/opt/bin/pandoc".into(),
            read_aloud: "bard --text {text}".into(),
            project_windows: true,
            project_colour_bar: true,
            project_bar: ProjectBar::Hover,
            check_updates: false,
            unload_after: 30,
            loaded_tabs: 6,
            tabs_memory: 3,
            tabs_at_start: 3,
            tabs_defaults: TABS_DEFAULTS,
        };
        settings.save(&dir);
        assert_eq!(Settings::load(&dir), settings);
        std::fs::write(dir.join(FILE), "{").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_cannot_be_used_is_put_right() {
        let s = Settings {
            review_name: "  Jane  ".into(),
            pandoc_path: " /usr/bin/pandoc ".into(),
            editor_size: 400.0,
            review_colour: Some(9),
            ..Settings::default()
        }
        .normalised();
        assert_eq!((s.review_name.as_str(), s.editor_size, s.review_colour), ("Jane", 32.0, None));
        assert_eq!(s.tool("pandoc"), Some(PathBuf::from("/usr/bin/pandoc")));
        assert_eq!(Settings { editor_size: f64::NAN, ..Settings::default() }.normalised().editor_size, 13.5);
        assert_eq!(Settings { review_colour: Some(6), ..Settings::default() }.normalised().review_colour, Some(6));
        assert_eq!(s.tool("git"), None);
    }
}
