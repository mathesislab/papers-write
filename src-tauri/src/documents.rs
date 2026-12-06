//! The documents: a page each (`doc-N`), a tab of a window (tabs.rs). A page shows a file, or is untitled until it
//! is saved. The page asks which (`document`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde::Serialize;
use tauri::{AppHandle, CloseRequestApi, Emitter, EventTarget, Manager, Webview, Window};
use crate::sheet::{self, Level};
use tauri_plugin_dialog::DialogExt;

use write_core::review::package;

use crate::files;
use crate::package as review_files;

/// What the windows show, by label: the file, or none for an untitled one.
#[derive(Default)]
pub struct Documents {
    paths: Mutex<HashMap<String, Option<PathBuf>>>,
    /// the untitled windows with no text in them, which a file opened takes over
    blank: Mutex<HashSet<String>>,
    /// the pages whose file has changes typed that are not saved yet (its tab with a star, its window as the platform
    /// shows it: `tabs::Write::edited`)
    modified: Mutex<HashSet<String>>,
    /// the number of the next page
    next: AtomicUsize,
    /// the app has finished launching: before, files handed over by macOS wait in `pending`
    ready: AtomicBool,
    pending: Mutex<Vec<PathBuf>>,
    /// the page that last had the keys: the one in front
    focused: Mutex<Option<String>>,
    /// the dialog before quitting is up
    asking_quit: AtomicBool,
}

/// The document of a window, for its page.
#[derive(Serialize)]
pub struct Document {
    /// the file's path; none while the window is untitled
    path: Option<String>,
}

/// What an untitled document is told before what needs a file: Save, with its key as the platform writes it.
pub const SAVE_FIRST: &str = if cfg!(target_os = "macos") { "Save the document first (⌘S)" } else { "Save the document first (Ctrl+S)" };

/// The file a window shows, or none when it is untitled.
#[papers_guard::command]
pub fn document(window: Webview) -> Document {
    let paths = window
        .state::<Documents>()
        .paths
        .lock()
        .unwrap()
        .get(window.label())
        .cloned()
        .flatten();
    Document {
        path: paths.map(|p| p.to_string_lossy().into_owned()),
    }
}

/// The file a window shows, or none when it is untitled.
pub fn path_of(app: &AppHandle, label: &str) -> Option<PathBuf> {
    app.state::<Documents>()
        .paths
        .lock()
        .unwrap()
        .get(label)
        .cloned()
        .flatten()
}

/// The name of a window: its file's (a document to review: "<name> — review for <who sent it>"), else "Untitled".
pub(crate) fn title(path: Option<&Path>) -> String {
    if let Some(sent) = path.and_then(package::of_unpacked) {
        return format!("{} — review for {}", sent.document, sent.from.name);
    }
    path.and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".into())
}

/// Whether the file is a PDF (by its extension): its window is the page of PDFs, not the editor's.
pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// A page made, in a tab (tabs.rs: its project's window, the one in front, or a new one): for the file, else
/// untitled. Its label.
pub fn make(app: &AppHandle, path: Option<PathBuf>) -> tauri::Result<String> {
    let state = app.state::<Documents>();
    let label = format!("doc-{}", state.next.fetch_add(1, Ordering::Relaxed) + 1);
    state
        .paths
        .lock()
        .unwrap()
        .insert(label.clone(), path.clone());
    if path.is_none() {
        state.blank.lock().unwrap().insert(label.clone());
    }
    let url = if path.as_deref().is_some_and(is_pdf) { "/pdf" } else { "/" };
    if let Err(e) = crate::tabs::add(app, &label, url, path.as_deref().and_then(write_core::project::find).as_deref()) {
        closed(app, &label);
        return Err(e);
    }
    if let Some(path) = path {
        let _ = files::watch(app, &label, &path);
    }
    Ok(label)
}

/// A window shows `path` from now on: its title, its watch, and its page told (`opened`) to read it.
pub fn show(app: &AppHandle, label: &str, path: &Path) {
    let state = app.state::<Documents>();
    state
        .paths
        .lock()
        .unwrap()
        .insert(label.to_string(), Some(path.to_path_buf()));
    state.blank.lock().unwrap().remove(label);
    crate::tabs::renamed(app, label);
    if let Err(e) = files::watch(app, label, path) {
        eprintln!("{e}");
    }
    let _ = app.emit_to(EventTarget::webview(label), "opened", ());
}

/// A page gone: what was kept of it goes.
pub fn closed(app: &AppHandle, label: &str) {
    crate::sidepdf::closed(app, label);
    let state = app.state::<Documents>();
    state.paths.lock().unwrap().remove(label);
    state.blank.lock().unwrap().remove(label);
    state.modified.lock().unwrap().remove(label);
    let mut focused = state.focused.lock().unwrap();
    if focused.as_deref() == Some(label) {
        *focused = None;
    }
    drop(focused);
    files::unwatch(app, label);
    crate::refs::unload(app, label);
    crate::review::unload(app, label);
    crate::git::closed(app, label);
    crate::sidebar::closed(app, label);
}

/// Whether the untitled window has no text in it, as its page says each time that changes.
#[papers_guard::command]
pub fn set_blank(window: Webview, blank: bool) {
    let state = window.state::<Documents>();
    let mut set = state.blank.lock().unwrap();
    if blank {
        set.insert(window.label().to_string());
    } else {
        set.remove(window.label());
    }
}

/// Whether the file of the page has changes typed that are not saved yet, as its page says each time that changes:
/// its tab and window titled again.
#[papers_guard::command]
pub fn set_modified(window: Webview, modified: bool) {
    let state = window.state::<Documents>();
    let changed = {
        let mut set = state.modified.lock().unwrap();
        if modified { set.insert(window.label().to_string()) } else { set.remove(window.label()) }
    };
    if changed {
        crate::tabs::renamed(window.app_handle(), window.label());
    }
}

/// Whether the file of the page has changes typed that are not saved yet.
pub fn is_modified(app: &AppHandle, label: &str) -> bool {
    app.state::<Documents>().modified.lock().unwrap().contains(label)
}

/// A page that came to the front (its tab chosen, its window focused): the one in front from now on.
pub fn focused(app: &AppHandle, label: &str) {
    *app.state::<Documents>().focused.lock().unwrap() = Some(label.to_string());
    crate::review::focused(app, label);
    crate::projects::sync_tools_menu(app, label);
}

/// The page in front: the tab in front of the window in front (tabs.rs), else the last that came to the front.
pub fn front(app: &AppHandle) -> Option<Webview> {
    crate::tabs::front_page(app).or_else(|| {
        let last = app.state::<Documents>().focused.lock().unwrap().clone();
        last.and_then(|label| app.get_webview(&label))
    })
}

/// The files the windows show.
pub fn open_paths(app: &AppHandle) -> Vec<PathBuf> {
    app.state::<Documents>().paths.lock().unwrap().values().flatten().cloned().collect()
}

/// The window that shows `path`, if one does.
pub fn label_of(app: &AppHandle, path: &Path) -> Option<String> {
    let path = path.canonicalize().ok()?;
    app.state::<Documents>().paths.lock().unwrap().iter().find(|(_, p)| p.as_deref() == Some(path.as_path())).map(|(l, _)| l.clone())
}

/// A file opened: its tab brought to the front when it has one; else the untitled blank page in front (or any) shows
/// it; else a tab of its own.
pub fn open_file(app: &AppHandle, path: &Path) -> Result<(), String> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !path.is_file() {
        return Err(format!("{}: not a file", path.display()));
    }
    // a review file is a package: its document to review, or a review sent back
    if review_files::is_review(&path) {
        review_files::open(app, path);
        return Ok(());
    }
    let state = app.state::<Documents>();
    let open = state
        .paths
        .lock()
        .unwrap()
        .iter()
        .find(|(_, p)| p.as_deref() == Some(path.as_path()))
        .map(|(l, _)| l.clone());
    if let Some(label) = open {
        crate::tabs::select(app, &label);
        return Ok(());
    }
    // a PDF has a page of its own, so no window of text shows it
    let blank = if is_pdf(&path) {
        HashSet::new()
    } else {
        state.blank.lock().unwrap().clone()
    };
    let reuse = front(app)
        .filter(|w| blank.contains(w.label()))
        .or_else(|| blank.iter().find_map(|label| app.get_webview(label)));
    match reuse {
        Some(page) => {
            show(app, page.label(), &path);
            crate::tabs::select(app, page.label());
            Ok(())
        }
        None => make(app, Some(path)).map(|_| ()).map_err(|e| e.to_string()),
    }
}

/// Files handed over by the system: by macOS as an event (Open With, the Dock, a double click), elsewhere as the
/// arguments of the command (`papers-write paper.md`, a desktop file's `%F`). Opened, or kept until the app is ready,
/// as they may come while it is still launching, before any window can be made.
pub fn opened(app: &AppHandle, paths: Vec<PathBuf>) {
    let state = app.state::<Documents>();
    if !state.ready.load(Ordering::SeqCst) {
        state.pending.lock().unwrap().extend(paths);
        return;
    }
    open_files(app, &paths);
}

/// The app launched: the windows open as it last quit, the files handed over until now; with neither, a window of
/// untitled text.
pub fn ready(app: &AppHandle) {
    let state = app.state::<Documents>();
    state.ready.store(true, Ordering::SeqCst);
    let pending = std::mem::take(&mut *state.pending.lock().unwrap());
    // the windows open as the app last quit, each project with its tabs; then the files handed over
    let restored = crate::tabs::restore(app);
    if !pending.is_empty() {
        open_files(app, &pending);
    } else if !restored
        && !crate::tabs::any(app)
        && let Err(e) = make(app, None)
    {
        eprintln!("{e}");
    }
}

pub fn open_files(app: &AppHandle, paths: &[PathBuf]) {
    for path in paths {
        // each file on its own: one that fails told, the others opened
        if let Err(e) = papers_guard::sync_result(&format!("opening {}", path.display()), || open_file(app, path)) {
            sheet::tell(app, None, "Open", e, Level::Error);
        }
    }
}

/// Open…: the files to choose.
pub fn choose(app: &AppHandle) {
    let handle = app.clone();
    // the folder of the project of the text in front, else of its file (else the system's choice: the home folder)
    let start = front(app).and_then(|page| crate::tabs::project_of_page(app, page.label()).or_else(|| path_of(app, page.label())?.parent().map(Path::to_path_buf)));
    let dialog = app.dialog().file();
    let dialog = match start {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    };
    dialog
        .set_title("Open")
        .pick_files(move |files| {
            let paths: Vec<PathBuf> = files
                .into_iter()
                .flatten()
                .filter_map(|f| f.into_path().ok())
                .collect();
            open_files(&handle, &paths);
        });
}

/// An untitled window's text written where the user says: the window then shows that file. The path, or none when
/// the dialog was cancelled.
#[papers_guard::command]
pub async fn save_untitled(
    app: AppHandle,
    window: Webview,
    text: String,
) -> Result<Option<String>, String> {
    // in the folder of the tab's project (the window's), as Open… starts in it; else the system's choice (the home)
    let start = crate::tabs::project_of_page(&app, window.label())
        .or_else(|| crate::tabs::window_of(&app, window.label()).and_then(|w| crate::tabs::project_of_window(&app, &w)));
    let dialog = app.dialog().file();
    let dialog = match start {
        Some(folder) => dialog.set_directory(folder),
        None => dialog,
    };
    let Some(file) = dialog
        .set_title("Save")
        .set_file_name("Untitled.md")
        .blocking_save_file()
        .and_then(|f| f.into_path().ok())
    else {
        return Ok(None);
    };
    let state = app.state::<Documents>();
    let taken = state.paths.lock().unwrap().values().flatten().any(|p| {
        p.canonicalize()
            .is_ok_and(|p| Some(p) == file.canonicalize().ok())
    });
    if taken {
        return Err(format!("{}: open in another window", file.display()));
    }
    files::write(&file, &text).map_err(|e| format!("{}: {e}", file.display()))?;
    let file = file.canonicalize().unwrap_or(file);
    show(&app, window.label(), &file);
    Ok(Some(file.to_string_lossy().into_owned()))
}

/// How many pages have untitled text that was never saved: those without a file that are not blank.
fn unsaved_count(paths: &HashMap<String, Option<PathBuf>>, blank: &HashSet<String>) -> usize {
    paths.iter().filter(|(label, path)| path.is_none() && !blank.contains(*label)).count()
}

/// What the dialog says before quitting with `n` windows of text never saved.
fn quit_message(n: usize) -> String {
    match n {
        1 => "1 tab has text that was never saved.".into(),
        n => format!("{n} tabs have text that was never saved."),
    }
}

/// The app quits (⌘Q, the menu bar icon, the Dock icon). With text in an untitled tab that was never saved it
/// asks once first: Quit and discard, or Cancel.
pub fn quit(app: &AppHandle) {
    eprintln!("[papers-write] quit asked");
    if !confirm_quit(app) {
        crate::tabs::quitting(app);
        app.exit(0);
    }
}

/// Asks before quitting when untitled text would be lost; true when the dialog is up (it quits on "Quit and
/// discard"), false when there is nothing to ask. One dialog at a time.
pub fn confirm_quit(app: &AppHandle) -> bool {
    let state = app.state::<Documents>();
    let n = unsaved_count(&state.paths.lock().unwrap(), &state.blank.lock().unwrap());
    if n == 0 {
        return false;
    }
    if state.asking_quit.swap(true, Ordering::SeqCst) {
        return true;
    }
    let handle = app.clone();
    // a sheet on the window in front
    sheet::ask_then(app, None, "Quit", format!("{} Quit and discard it?", quit_message(n)), Level::Warning, &["Quit and discard", "Cancel"], move |button| {
        handle.state::<Documents>().asking_quit.store(false, Ordering::SeqCst);
        if button.as_deref() == Some("Quit and discard") {
            crate::tabs::quitting(&handle);
            handle.exit(0);
        }
    });
    true
}

/// Whether the page is a document with no file yet (untitled): nothing of it is on disk, its tab starred.
pub fn is_untitled(app: &AppHandle, page: &str) -> bool {
    app.state::<Documents>().paths.lock().unwrap().get(page).is_some_and(|p| p.is_none())
}

/// Whether any tab holds untitled text that was never saved.
pub fn untitled_with_text(app: &AppHandle) -> bool {
    let state = app.state::<Documents>();
    let paths = state.paths.lock().unwrap().clone();
    let blank = state.blank.lock().unwrap().clone();
    unsaved_count(&paths, &blank) > 0
}

/// Whether the page holds untitled text that was never saved.
fn unsaved(app: &AppHandle, page: &str) -> bool {
    let state = app.state::<Documents>();
    let untitled = state.paths.lock().unwrap().get(page).is_some_and(|p| p.is_none());
    untitled && !state.blank.lock().unwrap().contains(page)
}

/// A tab to close: with untitled text never saved, a sheet asks first (Discard closes it) and this is true; false
/// when there is nothing to ask.
pub fn asks_before_closing(app: &AppHandle, page: &str) -> bool {
    if is_modified(app, page) {
        return ask_to_save(app, page);
    }
    if !unsaved(app, page) {
        return false;
    }
    let webview = app.get_webview(page);
    let (handle, label) = (app.clone(), page.to_string());
    sheet::ask_then(
        app,
        webview.as_ref(),
        "Close",
        "This tab has text that was never saved. Close it and discard the text?",
        Level::Warning,
        &["Discard", "Cancel"],
        move |button| {
            if button.as_deref() == Some("Discard") {
                crate::tabs::remove(&handle, &label);
            }
        },
    );
    true
}

/// A tab whose file has changes not saved, to close: a sheet asks whether to save them. Save: the page saves, then
/// closes its tab (`save-and-close`); Don't Save: the changes and their draft go with the tab.
fn ask_to_save(app: &AppHandle, page: &str) -> bool {
    let webview = app.get_webview(page);
    let name = title(path_of(app, page).as_deref());
    let (handle, label) = (app.clone(), page.to_string());
    sheet::ask_then(
        app,
        webview.as_ref(),
        "Close",
        format!("{name} has changes that are not saved. Save them before closing?"),
        Level::Warning,
        &["Save", "Don't Save", "Cancel"],
        move |button| match button.as_deref() {
            Some("Save") => {
                let _ = handle.emit_to(EventTarget::webview(&label), "save-and-close", ());
            }
            Some("Don't Save") => {
                if let Some(path) = path_of(&handle, &label) {
                    crate::drafts::drop_draft(&handle, &path);
                }
                handle.state::<Documents>().modified.lock().unwrap().remove(&label);
                crate::tabs::remove(&handle, &label);
            }
            _ => {}
        },
    );
    true
}

/// A window asked to close: when tabs of it hold untitled text, it asks first whether to discard it. Outside macOS,
/// the last window closed quits the app (there is no Dock to keep it in), its windows saved as open for the next
/// start, as Quit does.
pub fn closing(window: &Window, api: &CloseRequestApi) {
    let app = window.app_handle().clone();
    let n = crate::tabs::pages_of(&app, window.label()).iter().filter(|p| unsaved(&app, p)).count();
    if n == 0 {
        if is_last(&app, window.label()) {
            api.prevent_close();
            quit_on_last(&app);
        } else if !cfg!(target_os = "macos") {
            api.prevent_close();
            close_unless_quitting(&app, window.label());
        }
        return;
    }
    api.prevent_close();
    let window = window.clone();
    let front = crate::tabs::pages_of(&app, window.label()).into_iter().find_map(|p| app.get_webview(&p));
    let message = match n {
        1 => "A tab has text that was never saved. Close the window and discard it?".to_string(),
        n => format!("{n} tabs have text that was never saved. Close the window and discard it?"),
    };
    sheet::ask_then(&app, front.as_ref(), "Close", message, Level::Warning, &["Discard", "Cancel"], move |button| {
        if button.as_deref() == Some("Discard") {
            if is_last(window.app_handle(), window.label()) {
                quit_on_last(window.app_handle());
            } else {
                let _ = window.destroy();
            }
        }
    });
}

/// Whether the window is the last window of tabs, outside macOS (where the app stays in the Dock without one).
fn is_last(app: &AppHandle, window: &str) -> bool {
    eprintln!("[papers-write] window {window} closing; windows: {:?}", crate::tabs::windows(app));
    !cfg!(target_os = "macos") && crate::tabs::windows(app) == [window]
}

/// The windows asked to close a moment ago, not closed yet (`close_unless_quitting`).
static CLOSING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// How long a window asked to close waits for the others to be asked too, in ms.
const QUIT_WINDOW_MS: u64 = 400;

/// A window asked to close, outside macOS, with others open: closed (its projects with it) a moment later, unless every
/// window has been asked meanwhile. The dock's Quit (GNOME's, KDE's) asks each window to close in turn rather than
/// the app to quit: then the app quits, all its windows saved as open, as File ▸ Quit does.
fn close_unless_quitting(app: &AppHandle, window: &str) {
    let all = {
        let mut closing = CLOSING.lock().unwrap();
        if !closing.iter().any(|w| w == window) {
            closing.push(window.to_string());
        }
        crate::tabs::windows(app).iter().all(|w| closing.contains(w))
    };
    if all {
        CLOSING.lock().unwrap().clear();
        quit_on_last(app);
        return;
    }
    let (app, window) = (app.clone(), window.to_string());
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(QUIT_WINDOW_MS));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let asked = {
                let mut closing = CLOSING.lock().unwrap();
                let at = closing.iter().position(|w| *w == window);
                at.map(|i| closing.remove(i)).is_some()
            };
            if asked
                && !crate::tabs::is_quitting(&handle)
                && let Some(window) = handle.get_window(&window)
            {
                let _ = window.destroy();
            }
        });
    });
}

/// The last window closed, outside macOS: the app quits, its windows saved as open (untitled text was asked about).
fn quit_on_last(app: &AppHandle) {
    crate::tabs::quitting(app);
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_untitled_windows_with_text_count_for_quitting() {
        let paths: HashMap<String, Option<PathBuf>> = [
            ("doc-1".to_string(), None),
            ("doc-2".to_string(), None),
            ("doc-3".to_string(), None),
            ("doc-4".to_string(), Some(PathBuf::from("/tmp/paper.md"))),
        ]
        .into();
        let blank: HashSet<String> = ["doc-1".to_string()].into();
        assert_eq!(unsaved_count(&paths, &blank), 2);
        assert_eq!(unsaved_count(&paths, &["doc-1", "doc-2", "doc-3"].map(String::from).into()), 0);
        assert_eq!(quit_message(1), "1 tab has text that was never saved.");
        assert_eq!(quit_message(2), "2 tabs have text that was never saved.");
    }
}

/// File ▸ Close All Tabs of This Project: the tabs of the project of the tab in front (or, out of a project, of its
/// window's tabs out of one).
pub fn close_all_front(app: &AppHandle) {
    let Some(front) = front(app) else { return };
    let pages = match crate::tabs::project_of_page(app, front.label()) {
        Some(root) => crate::tabs::pages_of_project(app, &root),
        None => {
            let window = crate::tabs::window_of(app, front.label()).unwrap_or_default();
            let pages = crate::tabs::pages_of(app, &window);
            pages.into_iter().filter(|p| crate::tabs::project_of_page(app, p).is_none()).collect()
        }
    };
    close_all(app, pages, None);
}

/// The project bar's Close All Tabs: the tabs of the project at `root`.
#[papers_guard::command]
pub fn close_project_tabs(app: AppHandle, root: String) {
    let pages = crate::tabs::pages_of_project(&app, Path::new(&root));
    close_all(&app, pages, None);
}

/// The project bar's Close Project: the tabs of the project at `root` closed (asked about what is not saved), then the
/// project out of its window and the bar; its tabs kept as they were, for File ▸ Open Recent to open it on them.
#[papers_guard::command]
pub fn close_project(app: AppHandle, root: String) {
    let root = PathBuf::from(root);
    let pages = crate::tabs::pages_of_project(&app, &root);
    crate::tabs::closing(&app, &root, true);
    close_all(&app, pages, Some(root));
}

/// `pages` closed, after one question for those not saved: Save All (the files saved, then closed; text never saved,
/// which has no file to go to, discarded), Don't Save (the changes and their drafts discarded), Cancel (none closed).
fn close_all(app: &AppHandle, pages: Vec<String>, closing: Option<PathBuf>) {
    let changed: Vec<String> = pages.iter().filter(|p| is_modified(app, p)).cloned().collect();
    let untitled: Vec<String> = pages.iter().filter(|p| !is_modified(app, p) && unsaved(app, p)).cloned().collect();
    if changed.is_empty() && untitled.is_empty() {
        for page in &pages {
            crate::tabs::remove(app, page);
        }
        return;
    }
    let names = |list: &[String]| list.iter().map(|p| title(path_of(app, p).as_deref())).collect::<Vec<_>>().join(", ");
    let mut message = String::new();
    if !changed.is_empty() {
        message += &format!("Changes not saved: {}.", names(&changed));
    }
    if !untitled.is_empty() {
        message += &format!("{}Text never saved: {} (discarded either way).", if message.is_empty() { "" } else { " " }, names(&untitled));
    }
    let buttons: &[&str] = if changed.is_empty() { &["Discard", "Cancel"] } else { &["Save All", "Don't Save", "Cancel"] };
    let window = front(app);
    let handle = app.clone();
    let what = if closing.is_some() { "Close Project" } else { "Close All Tabs" };
    sheet::ask_then(app, window.as_ref(), what, message, Level::Warning, buttons, move |button| {
        let save = match button.as_deref() {
            Some("Save All") => true,
            Some("Don't Save") | Some("Discard") => false,
            _ => {
                // cancelled: the project stays as it is
                if let Some(root) = &closing {
                    crate::tabs::closing(&handle, root, false);
                }
                return;
            }
        };
        for page in &pages {
            if changed.contains(page) {
                if save {
                    let _ = handle.emit_to(EventTarget::webview(page), "save-and-close", ());
                    continue;
                }
                if let Some(path) = path_of(&handle, page) {
                    crate::drafts::drop_draft(&handle, &path);
                }
                handle.state::<Documents>().modified.lock().unwrap().remove(page);
            }
            crate::tabs::remove(&handle, page);
        }
    });
}

/// File ▸ Print…: the page printed, by the system's print dialog (`$lib/print.ts` has put what to print in it).
#[papers_guard::command]
pub fn print_page(window: Webview) -> Result<(), String> {
    window.print().map_err(|e| e.to_string())
}

/// A tab's pin (papers-tabs: `toggle_pin`): a file from outside its project's folder taken out of the project's tabs,
/// to the loose files, or put back; what stops it told in a sheet.
#[papers_guard::command]
pub fn toggle_pin(app: AppHandle, label: String) {
    if let Err(e) = crate::tabs::toggle_pin(&app, &label) {
        sheet::tell(&app, None, "Pin", e, Level::Warning);
    }
}
