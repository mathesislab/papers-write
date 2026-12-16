//! papers-review: a window per review project (a folder), or one window with a bar to switch between projects (a
//! setting), a start window and a Settings window. A project's window holds a page per tab (papers-tabs, as Papers
//! Write has them); the project of a page is the one it was made for (`windows`).

pub mod export;
mod files;
mod manuscript;
mod menu;
mod pane;
#[cfg(test)]
mod properties;
mod refs;
mod review;
mod settings;
mod state;
mod windows;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::sync::atomic::AtomicUsize;

use papers_core::Found;
use review_core::{Colour, Datetime, Node, Project, ReviewFile};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Webview, WindowEvent};

use settings::Settings;
use state::Saved;
use papers_app::update::{self, Available, Installed, Updates};

pub struct AppState {
    /// the projects open, by their folder
    pub projects: Mutex<HashMap<PathBuf, Project>>,
    /// what each page shows, by its label
    pub pages: Mutex<HashMap<String, windows::Page>>,
    pub saved: Mutex<Saved>,
    pub settings: Mutex<Settings>,
    /// the app's data folder, where `saved` and `settings` are written
    data: PathBuf,
    /// the number of the next page, or export window
    next: AtomicUsize,
    /// the review panes, as they are now
    pub panes: Mutex<pane::Panes>,
    /// the review of each project open, watched
    pub watchers: Mutex<HashMap<PathBuf, notify::RecommendedWatcher>>,
    /// the files open in the tabs, watched for each page
    pub file_watchers: Mutex<files::Watched>,
    /// the PDF exports waiting for their hidden window, by its label
    pub exports: Mutex<HashMap<String, export::Pending>>,
    /// the references of each project open, once asked for
    pub references: Mutex<refs::Loaded>,
    /// the folders made for a new review from a manuscript, not yet defined, with the PDF copied into each
    pub started: Mutex<HashMap<PathBuf, PathBuf>>,
}

impl AppState {
    pub fn save(&self) {
        self.saved.locked().save(&self.data);
    }
}

/// A project as its page shows it.
#[derive(Serialize)]
struct ProjectView {
    root: PathBuf,
    name: String,
    title: Option<String>,
    short: Option<String>,
    journal: Option<String>,
    manuscript: Option<String>,
    /// the heading of the PDF export
    heading: Option<String>,
    due: Option<String>,
    colour: Colour,
    files: Vec<Node>,
    linked: Vec<Node>,
    /// the Markdown file of the review
    review: PathBuf,
    /// not defined yet: the folder had no `review.toml` when it was opened, and the page asks for its name,
    /// due date and review file (`create_project`)
    new: bool,
}

/// A project as the page of its settings shows it: what `review.toml` says, the Markdown files to choose
/// the review from and the files linked, as paths.
#[derive(Serialize)]
struct ProjectInfo {
    root: PathBuf,
    name: String,
    title: Option<String>,
    short: Option<String>,
    journal: Option<String>,
    manuscript: Option<String>,
    heading: Option<String>,
    /// `YYYY-MM-DD`
    due: Option<String>,
    colour: Colour,
    review: PathBuf,
    markdown: Vec<PathBuf>,
    linked: Vec<PathBuf>,
}

/// What the page of a project's settings changes: all of it is written, a missing text or an empty one
/// removes the key.
#[derive(Deserialize)]
struct InfoEdit {
    title: Option<String>,
    short: Option<String>,
    journal: Option<String>,
    manuscript: Option<String>,
    heading: Option<String>,
    /// `YYYY-MM-DD`
    due: Option<String>,
}

/// A project opened before, as the start window lists it.
#[derive(Serialize)]
struct Recent {
    root: PathBuf,
    name: String,
    colour: Colour,
    /// gone, or no longer readable
    missing: bool,
}

/// A project of the project bar, as its tile shows it.
#[derive(Serialize)]
pub struct BarItem {
    pub root: PathBuf,
    pub name: String,
    pub short: Option<String>,
    pub colour: Colour,
    pub due: Option<String>,
    /// gone, or no longer readable
    pub missing: bool,
}

/// The projects of `roots` as their tiles and menu lines show them, read from their folders.
pub fn bar_items(roots: &[PathBuf]) -> Vec<BarItem> {
    roots
        .iter()
        // a project whose reading fails (a panic) shown as one not found, the others kept
        .map(|root| match papers_guard::isolated(format!("the project bar: {}", root.display()), || Project::open(root)) {
            Some(Ok(project)) => BarItem {
                name: project.name(),
                short: project.manifest.short.clone(),
                colour: project.manifest.colour.unwrap_or(Colour::None),
                due: project.manifest.due.map(|d| d.to_string()),
                root: root.clone(),
                missing: false,
            },
            _ => BarItem {
                name: root
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                short: None,
                colour: Colour::None,
                due: None,
                root: root.clone(),
                missing: true,
            },
        })
        .collect()
}

/// The project of a page (a tab), or the one its window shows (the review pane).
fn root_of(webview: &Webview) -> Result<PathBuf, String> {
    let app = webview.app_handle();
    windows::page(app, webview.label())
        .map(|p| p.root)
        .or_else(|| windows::root_of(app, webview.window().label()))
        .ok_or_else(|| format!("{}: no project in this window", webview.label()))
}

/// The settings, for the Settings window and the project pages.
#[papers_guard::command]
fn settings(state: State<'_, AppState>) -> Settings {
    state.settings.locked().clone()
}

/// The settings changed: kept, and every page told.
#[papers_guard::command]
fn set_settings(app: AppHandle, settings: Settings) {
    apply_settings(&app, settings);
}

/// The settings kept as `settings`, and every page told.
pub fn apply_settings(app: &AppHandle, settings: Settings) {
    let state = app.state::<AppState>();
    *state.settings.locked() = settings.clone();
    settings.save(&state.data);
    windows::settings_changed(app);
    let _ = app.emit("settings-changed", settings);
}

#[papers_guard::command]
fn open_project(app: AppHandle, path: PathBuf) -> Result<(), String> {
    windows::open_project(&app, &path)
}

#[papers_guard::command]
fn choose_project(app: AppHandle) {
    menu::choose_project(&app, false);
}

/// A review started from the manuscript `pdf`: its folder, the project open with the title, journal and
/// manuscript ID read from the PDF. Returns when the project is open.
#[papers_guard::command]
async fn new_review(app: AppHandle, pdf: PathBuf) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || manuscript::start(&app, &pdf))
        .await
        .map_err(|e| e.to_string())?
}

#[papers_guard::command]
fn recent(state: State<'_, AppState>) -> Vec<Recent> {
    let recent = state.saved.locked().recent.clone();
    bar_items(&recent)
        .into_iter()
        .map(|item| Recent {
            root: item.root,
            name: item.name,
            colour: item.colour,
            missing: item.missing,
        })
        .collect()
}

/// The projects of the project bar, in order.
#[papers_guard::command]
fn bar(state: State<'_, AppState>) -> Vec<BarItem> {
    let bar = state.saved.locked().bar.clone();
    bar_items(&bar)
}

/// The window of the calling page switched to the project of `root` (its tabs as left), or the window that shows
/// it brought forward.
#[papers_guard::command]
fn switch_project(app: AppHandle, webview: Webview, root: PathBuf) -> Result<(), String> {
    windows::switch(&app, webview.window().label(), &root)
}

#[papers_guard::command]
fn remove_from_bar(app: AppHandle, root: PathBuf) {
    windows::remove_from_bar(&app, &root);
}

#[papers_guard::command]
fn open_in_new_window(app: AppHandle, root: PathBuf) -> Result<(), String> {
    windows::open_in_new_window(&app, &root)
}

#[papers_guard::command]
fn project(webview: Webview, state: State<'_, AppState>) -> Result<ProjectView, String> {
    let root = root_of(&webview)?;
    let projects = state.projects.locked();
    let project = projects.get(&root).ok_or("the project is not open")?;
    let manifest = &project.manifest;
    Ok(ProjectView {
        name: project.name(),
        title: manifest.title.clone(),
        short: manifest.short.clone(),
        journal: manifest.journal.clone(),
        manuscript: manifest.manuscript.clone(),
        heading: manifest.heading.clone(),
        due: manifest.due.map(|d| d.to_string()),
        colour: manifest.colour.unwrap_or(Colour::None),
        files: project.files(),
        linked: project.linked(),
        review: project.review_path(),
        new: project.is_new(),
        root,
    })
}

/// The project as the page of its settings shows it.
#[papers_guard::command]
fn project_info(webview: Webview, state: State<'_, AppState>) -> Result<ProjectInfo, String> {
    let root = root_of(&webview)?;
    let projects = state.projects.locked();
    let project = projects.get(&root).ok_or("the project is not open")?;
    let manifest = &project.manifest;
    Ok(ProjectInfo {
        name: project.name(),
        title: manifest.title.clone(),
        short: manifest.short.clone(),
        journal: manifest.journal.clone(),
        manuscript: manifest.manuscript.clone(),
        heading: manifest.heading.clone(),
        due: manifest.due.map(|d| d.to_string()),
        colour: manifest.colour.unwrap_or(Colour::None),
        review: project.review_path(),
        markdown: project.markdown_files(),
        linked: project.linked().into_iter().map(|n| n.path).collect(),
        root,
    })
}

/// The title, short name, journal, manuscript, heading and due date of the project, for all its windows, written
/// in its `review.toml`.
#[papers_guard::command]
fn set_project_info(app: AppHandle, webview: Webview, state: State<'_, AppState>, info: InfoEdit) -> Result<(), String> {
    let root = root_of(&webview)?;
    let due = parse_due(info.due.as_deref())?;
    {
        let mut projects = state.projects.locked();
        let project = projects.get_mut(&root).ok_or("the project is not open")?;
        set_info(project, info, due)?;
    }
    windows::relabelled(&app, &root);
    windows::changed(&app, &root);
    Ok(())
}

/// A due date of the card: `YYYY-MM-DD`, or none when empty.
fn parse_due(due: Option<&str>) -> Result<Option<Datetime>, String> {
    match due.map(str::trim).filter(|d| !d.is_empty()) {
        Some(due) => Ok(Some(
            due.parse::<Datetime>()
                .ok()
                .filter(|d| d.date.is_some() && d.time.is_none())
                .ok_or_else(|| format!("{due}: not a date (YYYY-MM-DD)"))?,
        )),
        None => Ok(None),
    }
}

/// The fields of the card set in the project.
fn set_info(project: &mut Project, info: InfoEdit, due: Option<Datetime>) -> Result<(), String> {
    project
        .set_title(info.title)
        .and_then(|()| project.set_short(info.short))
        .and_then(|()| project.set_journal(info.journal))
        .and_then(|()| project.set_manuscript(info.manuscript))
        .and_then(|()| project.set_heading(info.heading))
        .and_then(|()| project.set_due(due))
        .map_err(|e| e.to_string())
}

/// The new project defined, from the card that asks for it: the fields as in `set_project_info`, then
/// `review.toml` written and the review file made (`review`, its name in the folder) or chosen (`existing`,
/// a Markdown file of the folder; `review` is then unused). Nothing is written if it fails.
#[papers_guard::command]
fn create_project(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    info: InfoEdit,
    review: String,
    existing: Option<PathBuf>,
) -> Result<(), String> {
    let root = root_of(&webview)?;
    let due = parse_due(info.due.as_deref())?;
    {
        let mut projects = state.projects.locked();
        let project = projects.get_mut(&root).ok_or("the project is not open")?;
        set_info(project, info, due)?;
        let file = match &existing {
            Some(path) => ReviewFile::Existing(path),
            None => ReviewFile::New(&review),
        };
        project.create(file).map_err(|e| e.to_string())?;
    }
    windows::created(&app, &root);
    Ok(())
}

/// Cancel on the card of a new project: the project is closed, as a window or in the bar, and leaves nothing.
#[papers_guard::command]
fn cancel_project(app: AppHandle, webview: Webview) -> Result<(), String> {
    let root = root_of(&webview)?;
    if !windows::is_new(&app, &root) {
        return Err(format!("{}: already a project", root.display()));
    }
    windows::cancel(&app, &root);
    Ok(())
}

/// Files from elsewhere added to the project: linked, or copied into `folder` (the project's folder
/// without).
#[papers_guard::command]
fn add_files(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    paths: Vec<PathBuf>,
    copy: bool,
    folder: Option<PathBuf>,
) -> Result<(), String> {
    let root = root_of(&webview)?;
    {
        let mut projects = state.projects.locked();
        let project = projects.get_mut(&root).ok_or("the project is not open")?;
        if copy {
            project.copy_in(&paths, &folder.unwrap_or_else(|| root.clone()))
        } else {
            project.link(&paths)
        }
        .map_err(|e| e.to_string())?;
    }
    windows::changed(&app, &root);
    Ok(())
}

/// A file linked from elsewhere no longer linked; the file itself stays where it is.
#[papers_guard::command]
fn unlink(app: AppHandle, webview: Webview, state: State<'_, AppState>, path: PathBuf) -> Result<(), String> {
    let root = root_of(&webview)?;
    state
        .projects
        .lock()
        .unwrap()
        .get_mut(&root)
        .ok_or("the project is not open")?
        .unlink(&path)
        .map_err(|e| e.to_string())?;
    windows::close_under(&app, &root, &path);
    windows::changed(&app, &root);
    Ok(())
}

/// An empty file `name` in `folder` of the project: its path.
#[papers_guard::command]
fn new_file(
    app: AppHandle,
    webview: Webview,
    state: State<'_, AppState>,
    folder: PathBuf,
    name: String,
) -> Result<PathBuf, String> {
    let root = root_of(&webview)?;
    let path = state
        .projects
        .lock()
        .unwrap()
        .get(&root)
        .ok_or("the project is not open")?
        .new_file(&folder, &name)
        .map_err(|e| e.to_string())?;
    windows::changed(&app, &root);
    Ok(path)
}

/// The text of a file of the project.
#[papers_guard::command]
fn read_file(app: AppHandle, webview: Webview, path: PathBuf) -> Result<String, String> {
    files::read(&app, &root_of(&webview)?, &path)
}

/// A file of the project written, atomically.
#[papers_guard::command]
fn write_file(app: AppHandle, webview: Webview, path: PathBuf, text: String) -> Result<(), String> {
    files::write(&app, &root_of(&webview)?, &path, &text)
}

/// The file of the page, edited: a change made to it elsewhere comes to the page as `file-changed`.
#[papers_guard::command]
fn watch_file(app: AppHandle, webview: Webview, path: PathBuf) -> Result<(), String> {
    files::watch(&app, webview.label(), &root_of(&webview)?, &path)
}

/// The file of the page no longer edited.
#[papers_guard::command]
fn unwatch_file(app: AppHandle, webview: Webview, path: PathBuf) {
    files::unwatch(&app, webview.label(), &path);
}

/// The file the page shows; none: the project's files alone.
#[papers_guard::command]
fn page_file(app: AppHandle, webview: Webview) -> Option<PathBuf> {
    windows::page(&app, webview.label())?.path
}

/// A file of the project opened from the page's files: its tab, or the page itself when it shows none.
#[papers_guard::command]
fn open_file(app: AppHandle, webview: Webview, path: PathBuf) -> Result<(), String> {
    windows::open_file(&app, &root_of(&webview)?, &path, Some(webview.label()))
}

/// The page shows another file from now on (a paper from outside the project, copied into it).
#[papers_guard::command]
fn page_shows(app: AppHandle, webview: Webview, path: PathBuf) {
    windows::shows(&app, webview.label(), Some(&path));
}

/// The page's text written (`closing`): its tab closes.
#[papers_guard::command]
fn close_page(app: AppHandle, webview: Webview) {
    windows::finish_closing(&app, webview.label());
}

/// The page in view of a PDF, as last left (from 1).
#[papers_guard::command]
fn pdf_page(state: State<'_, AppState>, path: PathBuf) -> usize {
    state.saved.locked().pages.get(&path).copied().unwrap_or(1)
}

/// The page in view of a PDF, kept.
#[papers_guard::command]
fn set_pdf_page(state: State<'_, AppState>, path: PathBuf, page: usize) {
    let changed = state.saved.locked().pages.insert(path, page) != Some(page);
    if changed {
        state.save();
    }
}

/// The colour of the project, for all its windows, written in its `review.toml`.
#[papers_guard::command]
fn set_colour(app: AppHandle, webview: Webview, state: State<'_, AppState>, colour: Colour) -> Result<(), String> {
    let root = root_of(&webview)?;
    state
        .projects
        .lock()
        .unwrap()
        .get_mut(&root)
        .ok_or("the project is not open")?
        .set_colour(colour)
        .map_err(|e| e.to_string())?;
    windows::relabelled(&app, &root);
    windows::changed(&app, &root);
    Ok(())
}

/// The viewer of a project's page moved or changed size: the pane follows, if the page is in front.
#[papers_guard::command]
fn pane_area(app: AppHandle, webview: Webview, area: pane::Area) {
    pane::set_area(&app, webview.label(), area);
}

/// The pane's hide button.
#[papers_guard::command]
fn pane_hide(app: AppHandle, webview: Webview) {
    pane::hide(&app, webview.window().label());
}

/// The menu of the pane's header: the pane to `dock`.
#[papers_guard::command]
fn pane_dock(app: AppHandle, webview: Webview, dock: state::Dock) {
    pane::dock(&app, webview.window().label(), dock);
}

/// The pane's collapse button: `collapsed` to its header bar, or expanded.
#[papers_guard::command]
fn pane_collapse(app: AppHandle, webview: Webview, collapsed: bool) {
    pane::collapse(&app, webview.window().label(), collapsed);
}

/// The pane shown and expanded in this window, with the keys (the page's References…).
#[papers_guard::command]
fn pane_show(app: AppHandle, webview: Webview) {
    pane::show(&app, webview.window().label());
}

/// The page's button for the pane: hidden when shown, else shown (⌘J).
#[papers_guard::command]
fn pane_toggle(app: AppHandle, webview: Webview) {
    pane::toggle(&app, webview.window().label());
}

/// Whether the pane is shown and expanded, for the page's button.
#[papers_guard::command]
fn pane_shown(app: AppHandle, webview: Webview) -> bool {
    pane::shown(&app, webview.window().label())
}

/// Escape in the pane: the keys back to the PDF, the pane left as it is.
#[papers_guard::command]
fn pane_release(app: AppHandle, webview: Webview) {
    pane::release(&app, webview.window().label());
}

/// ⌘Y and ⌘U: a quote of the PDF into the review, at the pane's cursor.
#[papers_guard::command]
fn quote(app: AppHandle, webview: Webview, text: String) {
    pane::insert(&app, webview.window().label(), &text);
}

/// A card of the page shown or gone: the pane, above the page, hides meanwhile.
#[papers_guard::command]
fn page_covered(app: AppHandle, webview: Webview, covered: bool) {
    pane::set_covered(&app, webview.label(), covered);
}

/// The pane's header, an edge or a corner dragged by `dx`, `dy` (points) since the drag began; `done` when let go.
#[papers_guard::command]
fn pane_drag(app: AppHandle, webview: Webview, grip: pane::Grip, dx: f64, dy: f64, done: bool) {
    pane::drag(&app, webview.window().label(), grip, dx, dy, done);
}

/// The review of the project, for its pane.
#[papers_guard::command]
fn review(app: AppHandle, webview: Webview) -> Result<review::ReviewView, String> {
    review::read(&app, webview.window().label())
}

/// The review as typed, written to the file the pane read, if it is there.
#[papers_guard::command]
fn save_review(path: PathBuf, text: String) -> Result<(), String> {
    review::write(&path, &text)
}

/// The review file, empty, where the project says it is: the pane's button when it is not there.
#[papers_guard::command]
fn create_review(app: AppHandle, webview: Webview) -> Result<(), String> {
    review::create(&app, webview.window().label())
}

/// A Markdown file of the project as its review, shown in the pane.
#[papers_guard::command]
fn set_review(app: AppHandle, webview: Webview, path: PathBuf) -> Result<(), String> {
    let window = webview.window().label().to_string();
    review::choose(&app, &window, &path)?;
    pane::show(&app, &window);
    Ok(())
}

/// Where the pane is, for its page as it loads.
#[papers_guard::command]
fn pane_placement(app: AppHandle, webview: Webview) -> Option<pane::Placed> {
    pane::placement(&app, webview.window().label())
}

/// The pane took the keys, or gave them up.
#[papers_guard::command]
fn pane_focus(app: AppHandle, webview: Webview, focused: bool) {
    pane::set_focused(&app, webview.window().label(), focused);
}

/// The review as a PDF in the project's `export/` folder, `name` the stem of the file; `html` is the
/// document. The path written.
#[papers_guard::command]
async fn export_pdf(app: AppHandle, webview: Webview, name: String, html: String) -> Result<PathBuf, String> {
    let root = root_of(&webview)?;
    export::pdf(&app, &root, &name, html).await
}

/// The HTML of the export for the page of its hidden window.
#[papers_guard::command]
fn export_html(app: AppHandle, webview: Webview) -> Result<String, String> {
    export::html(&app, webview.window().label())
}

/// The page of the hidden window rendered the HTML: its web view is printed to the PDF.
#[papers_guard::command]
fn export_rendered(webview: Webview) -> Result<(), String> {
    export::rendered(&webview)
}

/// The review as text in the project's `export/` folder and on the pasteboard. The path written.
#[papers_guard::command]
fn export_text(app: AppHandle, webview: Webview, name: String, text: String) -> Result<PathBuf, String> {
    let root = root_of(&webview)?;
    export::text(&app, &root, &name, &text)
}

/// The references of the project (its `.bib` files and its papers library) that match `query`: the first
/// `limit` of them, with the words that matched marked.
#[papers_guard::command]
async fn references(app: AppHandle, webview: Webview, query: String, limit: usize) -> Result<Found, String> {
    let root = root_of(&webview)?;
    let library = refs::library(&app, &root)?;
    Ok(refs::search(&library, &query, limit))
}

/// The references closest to a reference as it is written (one selected in the PDF), the best first.
#[papers_guard::command]
async fn closest_references(app: AppHandle, webview: Webview, text: String, limit: usize) -> Result<Found, String> {
    let root = root_of(&webview)?;
    Ok(refs::library(&app, &root)?.closest(&text, limit))
}

/// What the project's `.bib` files have that could not be read and was left out (a field of an entry, or an entry),
/// one line each.
#[papers_guard::command]
async fn references_left_out(app: AppHandle, webview: Webview) -> Result<Vec<String>, String> {
    let root = root_of(&webview)?;
    Ok(refs::library(&app, &root)?.dropped().iter().map(|d| d.to_string()).collect())
}

/// The `.bib` files the references of the project are read from.
#[papers_guard::command]
async fn reference_sources(app: AppHandle, webview: Webview) -> Result<Vec<PathBuf>, String> {
    let root = root_of(&webview)?;
    Ok(refs::sources_of(&app, &root))
}

/// The PDF of a reference opened in a tab of the project of the calling pane.
#[papers_guard::command]
fn open_reference_pdf(app: AppHandle, webview: Webview, path: PathBuf) -> Result<(), String> {
    refs::open_pdf(&app, &root_of(&webview)?, &path)
}

/// A file or folder of the project (not a linked one) moved to the Trash.
#[papers_guard::command]
fn trash(app: AppHandle, webview: Webview, path: PathBuf) -> Result<(), String> {
    let root = root_of(&webview)?;
    let path = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
    if path == root || !path.starts_with(&root) {
        return Err(format!("{}: not a file of the project", path.display()));
    }
    papers_app::trash::trash(&path)?;
    windows::close_under(&app, &root, &path);
    windows::changed(&app, &root);
    Ok(())
}

/// The panics of the start, before any page listened, for the page in view to say (papers_guard::untold).
#[papers_guard::command]
fn untold_errors() -> Vec<String> {
    papers_guard::untold()
}

/// Look for an update now.
#[papers_guard::command]
async fn check_update(app: AppHandle) -> Result<Option<Available>, String> {
    update::check(&app).await
}

/// The update found by the last look, if any.
#[papers_guard::command]
fn found_update(updates: State<'_, Updates>) -> Option<Available> {
    updates.available()
}

/// The update installed just before this start, if any.
#[papers_guard::command]
fn installed_update(updates: State<'_, Updates>) -> Option<Installed> {
    updates.installed()
}

/// Install the update found, and restart.
#[papers_guard::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    update::install(&app).await
}

/// The app's configuration, assets and permissions. Made once: the example that checks the PDF export
/// builds an app of its own with it.
pub fn context() -> tauri::Context {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// A lock taken whether or not a panic poisoned it: a panic under one (logged and told, papers-guard) ends what it
/// was doing, not every later use of what it guards.
pub(crate) trait Unpoisoned<T> {
    fn locked(&self) -> MutexGuard<'_, T>;
}

impl<T> Unpoisoned<T> for Mutex<T> {
    fn locked(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The log of the panics: the system's place for the app's logs (where Console finds them on macOS).
fn panic_log() -> std::path::PathBuf {
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let logs = if cfg!(target_os = "macos") {
        home.join("Library/Logs")
    } else {
        std::env::var_os("XDG_STATE_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| home.join(".local/state"))
    };
    logs.join("papers-review").join("panics.log")
}

pub fn run() {
    // first: a panic of any thread from now on logged (and told to the windows once there are some)
    papers_guard::install(panic_log());
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_pdfkit::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // a panic told to the windows, whose page in view says it (+layout.svelte, internalErrors), with where it is logged
            let handle = app.handle().clone();
            papers_guard::tell_with(move |what| {
                let _ = tauri::Emitter::emit(&handle, "internal-error", what);
            });
            let data = app.path().app_data_dir()?;
            app.manage(AppState {
                projects: Mutex::new(HashMap::new()),
                pages: Mutex::new(HashMap::new()),
                saved: Mutex::new(Saved::load(&data)),
                settings: Mutex::new(Settings::load(&data)),
                data,
                next: AtomicUsize::new(1),
                panes: Mutex::new(pane::Panes::default()),
                watchers: Mutex::new(HashMap::new()),
                file_watchers: Mutex::new(HashMap::new()),
                exports: Mutex::new(HashMap::new()),
                references: Mutex::new(HashMap::new()),
                started: Mutex::new(HashMap::new()),
            });
            app.manage(papers_tabs::Tabs::new(windows::Review));
            app.manage(Updates::new(app.handle()));
            app.set_menu(menu::build(app.handle())?)?;
            app.on_menu_event(menu::on_event);
            windows::reopen(app.handle());
            update::watch(app.handle(), |app| app.state::<AppState>().settings.locked().check_updates);
            // after an update, the Settings window tells of it
            if app.state::<Updates>().installed().is_some() {
                windows::show_settings(app.handle(), Some("updates"));
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Focused(true) => papers_tabs::window_focused(window.app_handle(), window.label()),
            WindowEvent::Destroyed => papers_tabs::window_closed(window.app_handle(), window.label()),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            untold_errors,
            settings,
            set_settings,
            open_project,
            choose_project,
            new_review,
            recent,
            bar,
            switch_project,
            remove_from_bar,
            open_in_new_window,
            project,
            project_info,
            set_project_info,
            create_project,
            cancel_project,
            add_files,
            unlink,
            new_file,
            read_file,
            write_file,
            watch_file,
            unwatch_file,
            page_file,
            open_file,
            page_shows,
            close_page,
            pdf_page,
            set_pdf_page,
            papers_tabs::commands::tab_strip,
            papers_tabs::commands::select_tab,
            papers_tabs::commands::close_tab,
            papers_tabs::commands::move_tab,
            papers_tabs::commands::recent_tab,
            papers_tabs::commands::recent_done,
            papers_tabs::commands::sidebar,
            papers_tabs::commands::set_sidebar,
            papers_tabs::commands::folders,
            papers_tabs::commands::set_folders,
            papers_tabs::commands::page_ready,
            set_colour,
            pane_area,
            pane_hide,
            pane_dock,
            pane_collapse,
            pane_release,
            pane_show,
            pane_toggle,
            pane_shown,
            quote,
            page_covered,
            pane_drag,
            pane_focus,
            pane_placement,
            review,
            save_review,
            create_review,
            set_review,
            export_pdf,
            export_html,
            export_rendered,
            export_text,
            references,
            closest_references,
            reference_sources,
            references_left_out,
            open_reference_pdf,
            trash,
            check_update,
            found_update,
            installed_update,
            install_update
        ])
        .build(context())
        .expect("error while building papers-review")
        .run(|app, event| match event {
            // the Dock icon clicked, no window open
            #[cfg(target_os = "macos")]
            RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } => windows::show_start(app),
            // quitting: the windows close, but stay saved as open
            RunEvent::ExitRequested { .. } => papers_tabs::quitting(app),
            // folders dropped on the Dock icon, or opened with the app, are projects; PDFs are manuscripts to review
            #[cfg(target_os = "macos")]
            RunEvent::Opened { urls } => {
                for url in urls {
                    let Ok(path) = url.to_file_path() else {
                        continue;
                    };
                    if manuscript::is_pdf(&path) {
                        manuscript::begin(app, path);
                    } else if let Err(e) = windows::open_project(app, &path) {
                        eprintln!("{e}");
                    }
                }
            }
            _ => {}
        });
}

#[cfg(test)]
mod guarded {
    /// Every command of the app is `papers_guard::command`: a panic in one is its error, not the page left waiting
    /// or the app ended.
    #[test]
    fn every_command_is_guarded() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let unguarded = ["#[tauri", "::command"].concat();
        for entry in std::fs::read_dir(root.join("src")).unwrap().flatten() {
            let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
            assert!(!text.contains(&unguarded), "{}: a command not guarded: #[papers_guard::command]", entry.path().display());
        }
    }

    /// Every lock is taken poisoned or not (`Unpoisoned::locked`): one panic under it does not end its later uses.
    #[test]
    fn every_lock_is_taken_poisoned_or_not() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let unwrapped = [".lock()", ".unwrap()"].concat();
        for entry in std::fs::read_dir(root.join("src")).unwrap().flatten() {
            let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
            assert!(!text.contains(&unwrapped), "{}: a lock unwrapped: .locked()", entry.path().display());
        }
    }
}
