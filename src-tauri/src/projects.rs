//! The projects (`write_core::project`): File ▸ Open Project… (a folder: with `write.toml` it joins the project bar
//! and its main document opens; without, the window in front asks for what to write in one), the project bar of a
//! project's documents (a tile per project, the main document's words and its open suggestions), Project Settings….
//! The bar and the recent projects are kept in the app's data folder (`state.rs`). A change to them or to a
//! `write.toml` goes to every window as `projects-changed`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Webview};
use crate::sheet::{self, Level};
use tauri_plugin_dialog::DialogExt;
use write_core::colour::Colour;
use write_core::nested::{self, Prefer};
use write_core::project::{self, MANIFEST, Manifest, Project};
use write_core::review::{Kind, Review, State};

use crate::documents;
use crate::state::{Layout, Saved, SavedWindow, Sidebars};

#[derive(Default)]
pub struct Projects {
    /// what the app keeps between sessions; read when first needed
    saved: Mutex<Option<Saved>>,
    /// the folders without a `write.toml` opened as projects, by the label of the window that asks for their card
    asking: Mutex<HashMap<String, PathBuf>>,
}

/// A project of the bar: the tile of `ProjectBar` (`papers-write/project`).
#[derive(Serialize)]
pub struct Tile {
    id: String,
    name: String,
    short: Option<String>,
    colour: Colour,
    current: bool,
    /// the main document's words and its open suggestions
    detail: Option<String>,
    missing: bool,
    /// the window's loose files (tabs of no project), not a project
    loose: bool,
    /// the tooltip, where the name and the detail do not say enough (a folder not found: where it was)
    tooltip: Option<String>,
}

/// The project of a window's document.
#[derive(Serialize)]
pub struct Current {
    root: String,
    name: String,
    colour: Colour,
}

/// The project bar of a window: the project of its document (none: no bar) and the tiles.
#[derive(Serialize)]
pub struct Bar {
    current: Option<Current>,
    tiles: Vec<Tile>,
}

/// What the card of a project shows: the folder, what `write.toml` says (for a new one, what it will say to begin
/// with), and the documents to choose the main one from.
#[derive(Serialize)]
pub struct Card {
    root: String,
    /// the folder has a `write.toml`
    defined: bool,
    manifest: Manifest,
    /// the Markdown and LaTeX files of the folder, relative to it
    documents: Vec<String>,
}

fn data_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok()
}

/// What the app keeps, changed by `f` and written back when it changed.
/// Whether the folders of the bar were told to the core once (at the first reading of the state).
static OPENED_SET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn with_saved<T>(app: &AppHandle, f: impl FnOnce(&mut Saved) -> T) -> T {
    let dir = data_dir(app);
    let state = app.state::<Projects>();
    let mut slot = state.saved.lock().unwrap();
    let saved = slot.get_or_insert_with(|| dir.as_deref().map(Saved::load).unwrap_or_default());
    let before = saved.clone();
    let out = f(saved);
    // the folders of the bar are projects, a `write.toml` or not (project::find)
    if saved.bar != before.bar || !OPENED_SET.swap(true, std::sync::atomic::Ordering::Relaxed) {
        project::set_opened(saved.bar.clone());
    }
    if *saved != before
        && let Some(dir) = &dir
    {
        saved.save(dir);
    }
    let recent = (saved.for_menu() != before.for_menu()).then(|| saved.for_menu().to_vec());
    drop(slot);
    // Open Recent follows the list (not with the lock held: the menu does not ask for it)
    if let Some(recent) = recent {
        crate::menu::refill_recent(app, &recent);
    }
    out
}

/// A project's tabs as last saved.
pub fn layout(app: &AppHandle, root: &Path) -> Layout {
    with_saved(app, |saved| saved.layouts.get(root).cloned().unwrap_or_default())
}

/// The projects' tabs as they are now kept (a project without files, untitled tabs only, keeps what it had).
pub fn save_layouts(app: &AppHandle, layouts: Vec<(PathBuf, Layout)>) {
    with_saved(app, |saved| {
        for (root, layout) in layouts {
            if !layout.files.is_empty() {
                saved.layouts.insert(root, layout);
            }
        }
    });
}

/// The windows to open again at the start.
pub fn saved_windows(app: &AppHandle) -> Vec<SavedWindow> {
    with_saved(app, |saved| saved.windows.clone())
}

/// The windows open now, kept to open again at the next start.
pub fn save_windows(app: &AppHandle, windows: Vec<SavedWindow>) {
    with_saved(app, |saved| saved.windows = windows);
}

/// The projects' sidebars, read or changed by `f` (papers-tabs), and saved when changed.
pub fn with_sidebars(app: &AppHandle, f: &mut dyn FnMut(&mut Sidebars)) {
    with_saved(app, |saved| f(&mut saved.sidebars));
}

/// The projects of File ▸ Open Recent, as the app kept them.
pub fn recent(app: &AppHandle) -> Vec<PathBuf> {
    with_saved(app, |saved| saved.for_menu().to_vec())
}

/// Open Recent ▸ Clear Menu.
pub fn clear_recent(app: &AppHandle) {
    with_saved(app, Saved::clear_recent);
}

pub fn changed(app: &AppHandle) {
    let _ = app.emit("projects-changed", ());
}

fn s(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The folder's name.
fn folder_name(root: &Path) -> String {
    root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| s(root))
}

/// "6.2k words · 3 open": the words of the main document and its open suggestions; none without a main document.
fn detail(project: &Project) -> Option<String> {
    let main = project.main()?;
    let text = std::fs::read_to_string(&main).ok()?;
    let words = project::words(&text);
    let mut detail = format!("{} word{}", project::short_count(words), if words == 1 { "" } else { "s" });
    let open = Review::load(&main)
        .map(|r| r.items(&text).iter().filter(|i| i.kind == Kind::Suggestion && i.state == State::Open).count())
        .unwrap_or(0);
    if open > 0 {
        detail += &format!("\n{open} open");
    }
    Some(detail)
}

fn tile(root: &Path, current: bool) -> Tile {
    match Project::read(root) {
        Ok(project) => Tile {
            id: s(root),
            name: project.name(),
            short: project.manifest.short.clone(),
            colour: colour_of(&project),
            current,
            // the word count and open suggestions with the initials only (Settings ▸ Window ▸ Project tiles), counted apart:
            // should that fail, the tile is still there, without them
            detail: (crate::settings::get().project_tiles == crate::settings::ProjectTiles::Initials)
                .then(|| papers_guard::isolated(format!("the project bar: {}", root.display()), || detail(&project)).flatten())
                .flatten(),
            missing: false,
            loose: false,
            tooltip: None,
        },
        Err(_) => Tile {
            id: s(root),
            name: folder_name(root),
            short: None,
            colour: Colour::None,
            current,
            detail: None,
            missing: true,
            loose: false,
            tooltip: Some(format!("{}\nNot found: click to locate it", root.display())),
        },
    }
}

/// A project offered by Switch Project (⌃⌘P; Ctrl+Alt+P elsewhere): its folder, name and colour, whether it is the asking tab's.
#[derive(Serialize)]
pub struct Offered {
    root: String,
    name: String,
    colour: Colour,
    current: bool,
    /// open (in the bar), not only opened recently
    open: bool,
}

/// The loose files offered (root "": switch_project shows them), when a window has some; `current`: the asking tab
/// is one.
fn loose_offered(app: &AppHandle, current: bool) -> Option<Offered> {
    (current || crate::tabs::any_loose(app)).then(|| Offered { root: String::new(), name: "Loose Files".into(), colour: Colour::None, current, open: true })
}

/// Switch Project's list: the project switched from last first, then the projects of the bar and the others opened
/// recently; each once, those that are there.
#[papers_guard::command]
pub fn project_list(app: AppHandle, window: Webview) -> Vec<Offered> {
    let current = crate::tabs::project_of_page(&app, window.label());
    let bar = with_saved(&app, |saved| saved.bar.clone());
    let mut roots = bar.clone();
    let recent = recent(&app);
    for root in &recent {
        if !roots.contains(root) {
            roots.push(root.clone());
        }
    }
    // the project switched from last first (Enter switches back and forth between two), the others as they are
    if let Some(i) = recent.iter().find(|r| current.as_deref() != Some(r.as_path())).and_then(|r| roots.iter().position(|x| x == r)) {
        let last = roots.remove(i);
        roots.insert(0, last);
    }
    let mut offered: Vec<Offered> = roots
        .into_iter()
        .filter_map(|root| {
            let project = Project::read(&root).ok()?;
            Some(Offered {
                root: s(&root),
                name: project.name(),
                colour: colour_of(&project),
                current: current.as_deref() == Some(root.as_path()),
                open: bar.contains(&root) || current.as_deref() == Some(root.as_path()),
            })
        })
        .collect();
    // the open ones first (the list says which are open and which recent), each part in its order; then the loose files
    offered.sort_by_key(|o| !o.open);
    let loose = loose_offered(&app, current.is_none() && crate::tabs::has_loose(&app, window.label()));
    if let Some(loose) = loose {
        let at = offered.iter().position(|o| !o.open).unwrap_or(offered.len());
        offered.insert(at, loose);
    }
    // the other end of the last switch first, the loose files too (they are no project opened recently)
    // (from either end: back and forth between two, a project or the loose files)
    let here = current.as_ref().map(|r| s(r)).unwrap_or_default();
    let other = LAST_SWITCH.lock().unwrap().clone().and_then(|(from, to)| {
        if to == here {
            Some(from)
        } else if from == here {
            Some(to)
        } else {
            None
        }
    });
    if let Some(i) = other.and_then(|other| offered.iter().position(|o| o.root == other && !o.current)) {
        let last = offered.remove(i);
        offered.insert(0, last);
    }
    offered
}

/// The last switch with `switch_project`, from and to: a project's folder, "" for the loose files. One for the app, not
/// per window or page: in tabs, the page in front after a switch is another than the one that switched, and with each
/// project in its own window, so is the window.
static LAST_SWITCH: Mutex<Option<(String, String)>> = Mutex::new(None);

/// The most projects opened recently, not open, in the list of the sidebar's head.
const MENU_RECENT: usize = 5;

/// The list under the head of the sidebar's files (the project's folder, clicked): the open projects, in the bar's
/// order (the asking tab's among them, marked; at the end if it is not in the bar), then up to five opened recently
/// that are not open; the loose files with the open ones when a window has some.
#[papers_guard::command]
pub fn project_menu(app: AppHandle, window: Webview) -> (Vec<Offered>, Vec<Offered>) {
    let current = crate::tabs::project_of_page(&app, window.label());
    let mut open = with_saved(&app, |saved| saved.bar.clone());
    if let Some(current) = &current
        && !open.contains(current)
    {
        open.push(current.clone());
    }
    let offered = |root: &PathBuf, is_open: bool| {
        let project = Project::read(root).ok()?;
        Some(Offered { root: s(root), name: project.name(), colour: colour_of(&project), current: current.as_ref() == Some(root), open: is_open })
    };
    let recent = recent(&app).iter().filter(|r| !open.contains(r)).filter_map(|r| offered(r, false)).take(MENU_RECENT).collect();
    let mut open: Vec<Offered> = open.iter().filter_map(|r| offered(r, true)).collect();
    // the loose files after the projects, as in the bar
    open.extend(loose_offered(&app, current.is_none() && crate::tabs::has_loose(&app, window.label())));
    (open, recent)
}

/// The project bar of a tab: its project (papers-tabs: a text's, a PDF's, a history's), and the tiles of the bar
/// (that project's at the end when it is not in the bar).
#[papers_guard::command]
pub async fn project_bar(app: AppHandle, window: Webview) -> Bar {
    let project = crate::tabs::project_of_page(&app, window.label()).and_then(|root| Project::read(&root).ok());
    // each project in a window of its own: no bar, the project (its colour) only
    if crate::settings::get().project_windows {
        if crate::tabs::window_of(&app, window.label()).is_none() {
            return Bar { current: None, tiles: Vec::new() };
        }
        let current = match project {
            Some(project) => Current { root: s(&project.root), name: project.name(), colour: colour_of(&project) },
            None => Current { root: String::new(), name: "Loose Files".into(), colour: Colour::None },
        };
        return Bar { current: Some(current), tiles: Vec::new() };
    }
    let roots = with_saved(&app, |saved| saved.bar.clone());
    let loose_tile = |current: bool| Tile {
        id: String::new(),
        name: "Loose Files".into(),
        short: None,
        colour: Colour::None,
        current,
        detail: None,
        missing: false,
        loose: true,
        tooltip: None,
    };
    let Some(project) = project else {
        // a tab of no project: the loose files of its window, their tile the current one
        if crate::tabs::window_of(&app, window.label()).is_none() {
            return Bar { current: None, tiles: Vec::new() };
        }
        let mut tiles: Vec<Tile> = roots.iter().map(|root| tile(root, false)).collect();
        tiles.push(loose_tile(true));
        return Bar { current: Some(Current { root: String::new(), name: "Loose Files".into(), colour: Colour::None }), tiles };
    };
    let mut roots = roots;
    if !roots.contains(&project.root) {
        roots.push(project.root.clone());
    }
    let mut tiles: Vec<Tile> = roots.iter().map(|root| tile(root, *root == project.root)).collect();
    if crate::tabs::has_loose(&app, window.label()) {
        tiles.push(loose_tile(false));
    }
    Bar {
        current: Some(Current {
            root: s(&project.root),
            name: project.name(),
            colour: colour_of(&project),
        }),
        tiles,
    }
}

/// A tile clicked: the window that shows the project brought forward, else the window in front switched to it
/// (tabs.rs: its tabs as left, or as saved, else its main document).
#[papers_guard::command]
pub fn switch_project(app: AppHandle, window: Webview, root: String) -> Result<(), String> {
    // what the window shows now, kept for Switch Project to offer first (back and forth between two)
    let from = crate::tabs::project_of_page(&app, window.label()).map(|r| s(&r)).or_else(|| crate::tabs::has_loose(&app, window.label()).then(String::new));
    if let Some(from) = from.filter(|from| *from != root) {
        *LAST_SWITCH.lock().unwrap() = Some((from, root.clone()));
    }
    // the loose files' tile
    if root.is_empty() {
        return if crate::tabs::show_loose(&app) { Ok(()) } else { Err("No loose files in this window".into()) };
    }
    let project = Project::read(Path::new(&root)).map_err(|e| e.to_string())?;
    with_saved(&app, |saved| saved.opened(&project.root));
    crate::tabs::show_project(&app, &project.root, crate::tabs::Target::Front)
}

/// A project's tile dragged to place `to` in the bar.
#[papers_guard::command]
pub fn move_in_bar(app: AppHandle, root: String, to: usize) {
    let root = PathBuf::from(root);
    let moved = with_saved(&app, |saved| {
        // the window's project is a tile of its own when it is not in the bar yet: dragged, it joins it
        let Some(from) = saved.bar.iter().position(|r| *r == root) else {
            let to = to.min(saved.bar.len());
            saved.bar.insert(to, root.clone());
            return true;
        };
        let to = to.min(saved.bar.len() - 1);
        if from == to {
            return false;
        }
        let project = saved.bar.remove(from);
        saved.bar.insert(to, project);
        true
    });
    if moved {
        changed(&app);
    }
}

/// A project closed (Close Project): out of the bar; File ▸ Open Recent opens it again, on its tabs as they were.
pub fn closed(app: &AppHandle, root: &Path) {
    with_saved(app, |saved| saved.removed(root));
    changed(app);
}

/// A project's colour: as `write.toml` says; a folder opened without one, a colour of its path (the same each time,
/// nothing written: Project Settings's Done writes it).
fn colour_of(project: &Project) -> Colour {
    if let Some(colour) = project.manifest.colour {
        return colour;
    }
    if project.root.join(project::MANIFEST).exists() {
        return Colour::None;
    }
    let hash = project.root.to_string_lossy().bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    Colour::ALL[hash as usize % Colour::ALL.len()]
}

/// The colours of the projects of the bar.
fn in_use(app: &AppHandle) -> Vec<Colour> {
    with_saved(app, |saved| saved.bar.clone())
        .iter()
        .filter_map(|root| Project::read(root).ok()?.manifest.colour)
        .collect()
}

/// What the card of the project of `root` shows; a folder without `write.toml` gets the next colour.
#[papers_guard::command]
pub fn project_card(app: AppHandle, root: String) -> Result<Card, String> {
    let root = PathBuf::from(root);
    let (defined, manifest) = match Project::read(&root) {
        // a folder opened without write.toml: its colour as its tile has it
        Ok(project) => (true, Manifest { colour: Some(colour_of(&project)).filter(|c| *c != Colour::None).or(project.manifest.colour), ..project.manifest }),
        Err(_) if !root.join(project::MANIFEST).exists() && root.is_dir() => (
            false,
            Manifest { colour: Some(Colour::next(&in_use(&app))), ..Manifest::default() },
        ),
        Err(e) => return Err(e.to_string()),
    };
    Ok(Card {
        root: s(&root),
        defined,
        manifest,
        documents: project::documents(&root).iter().map(|p| s(p)).collect(),
    })
}

/// The project info, written (only the keys that changed).
#[papers_guard::command]
pub fn set_project_info(app: AppHandle, root: String, manifest: Manifest) -> Result<(), String> {
    let mut project = Project::read(Path::new(&root)).map_err(|e| e.to_string())?;
    project.set(&manifest).map_err(|e| e.to_string())?;
    let _ = app.emit("tools-changed", ());
    changed(&app);
    Ok(())
}

/// Where the suggestions of the page's project are kept, set (`write.toml`: `review`; "notes" takes the key out).
#[papers_guard::command]
pub fn set_review_store(app: AppHandle, window: tauri::Webview, store: write_core::project::ReviewStore) -> Result<(), String> {
    let doc = crate::documents::path_of(&app, window.label()).ok_or("Save the document first")?;
    let root = write_core::project::find(&doc).ok_or("Not in a project: File ▸ Open Project… makes a folder one, with write.toml")?;
    let mut project = Project::read(&root).map_err(|e| e.to_string())?;
    let review = (store != write_core::project::ReviewStore::Notes).then_some(store);
    project.set(&Manifest { review, ..project.manifest.clone() }).map_err(|e| e.to_string())?;
    changed(&app);
    Ok(())
}

/// The folder whose card the window asks for: a folder opened as a project that has no `write.toml`.
#[papers_guard::command]
pub fn asking_project(window: Webview) -> Option<String> {
    window.state::<Projects>().asking.lock().unwrap().get(window.label()).map(|p| s(p))
}

/// The card of a new project cancelled: nothing is written.
#[papers_guard::command]
pub fn cancel_project(window: Webview) {
    window.state::<Projects>().asking.lock().unwrap().remove(window.label());
}

/// The new project of the card made: with `paper`, its main document first, from the paper-draft skeleton (never
/// over a file); then `write.toml`. It joins the bar and its main document opens.
#[papers_guard::command]
pub fn create_project(app: AppHandle, window: Webview, root: String, manifest: Manifest, paper: bool) -> Result<(), String> {
    let root = PathBuf::from(root);
    // a folder of notes has no main document: it opens on its last note, or its search
    if manifest.kind == Some(write_core::project::Kind::Notes) {
        Project::create(&root, &manifest).map_err(|e| e.to_string())?;
        window.state::<Projects>().asking.lock().unwrap().remove(window.label());
        with_saved(&app, |saved| saved.opened(&root));
        changed(&app);
        return crate::tabs::show_project(&app, &root, crate::tabs::Target::Front);
    }
    let main = manifest.main.first().ok_or("Choose the main document")?.clone();
    let written = if paper {
        let name = main.to_string_lossy();
        let title = manifest.name.clone().unwrap_or_else(|| folder_name(&root));
        let author = crate::review::person_in(&root).name;
        let today = write_core::review::text::now()[..10].to_string();
        Some(project::new_paper(&root, &name, &title, Some(&author), &today).map_err(|e| e.to_string())?)
    } else {
        let path = root.join(&main);
        if !path.is_file() || !project::is_document(&path) {
            return Err(format!("{}: not a Markdown or LaTeX file of the folder", main.display()));
        }
        None
    };
    if let Err(e) = Project::create(&root, &manifest) {
        if let Some(paper) = written {
            let _ = std::fs::remove_file(paper);
        }
        return Err(e.to_string());
    }
    window.state::<Projects>().asking.lock().unwrap().remove(window.label());
    with_saved(&app, |saved| saved.opened(&root));
    changed(&app);
    documents::open_file(&app, &root.join(main))
}

/// A folder opened as a project, at once: in the bar, its files last open shown again, or its main document, or its
/// page of no file. Nothing is asked and nothing written in it: without `write.toml` it is a project all the same
/// (project::find), the file written at the first setting of it changed.
pub fn open(app: &AppHandle, root: &Path) -> Result<(), String> {
    let root = root.canonicalize().map_err(|e| format!("{}: {e}", root.display()))?;
    if !root.is_dir() {
        return Err(format!("{}: not a folder", root.display()));
    }
    let project = Project::read(&root).map_err(|e| e.to_string())?;
    let joined = with_saved(app, |saved| {
        let joined = !saved.bar.contains(&root);
        saved.opened(&root);
        joined
    });
    changed(app);
    crate::tabs::show_project(app, &project.root, crate::tabs::Target::Front)?;
    // into the bar now: the projects inside it offered to be merged into it, one by one
    if joined {
        offer_merges(app, root.clone(), nested::nested(&root));
    }
    Ok(())
}

/// The projects inside `root` (`inner`, a `write.toml` of their own) offered to be merged into it, the last first:
/// what it says taken by `root`'s `write.toml`, its own to the Trash, its tile closed. What both say differently is
/// kept as one of them has it, as asked.
fn offer_merges(app: &AppHandle, root: PathBuf, mut inner: Vec<PathBuf>) {
    let Some(next) = inner.pop() else { return };
    let (Ok(outer), Ok(project)) = (Project::read(&root), Project::read(&next)) else {
        return offer_merges(app, root, inner);
    };
    let plan = nested::merge(&outer, &project, Prefer::Outer);
    let (name, here) = (outer.name(), next.strip_prefix(&root).unwrap_or(&next).display().to_string());
    let mut message = format!(
        "{here}, inside {name}, has a write.toml of its own: an older project. Merge it into {name}? Its main \
         documents, build folder, notes and library come along; its write.toml goes to the Trash."
    );
    if !plan.differing.is_empty() {
        message += &format!("\n\nSet differently: {}.", plan.differing.join("; "));
    }
    if !plan.left.is_empty() {
        message += &format!("\n\nNot merged: {}, which run in its folder.", plan.left.join("; "));
    }
    let (ours, theirs) = (format!("Merge, Keep {name}'s"), format!("Merge, Keep {here}'s"));
    let buttons: Vec<&str> = if plan.differing.is_empty() { vec!["Merge", "Don't Merge"] } else { vec![&ours, &theirs, "Don't Merge"] };
    let handle = app.clone();
    let (ours2, theirs2) = (ours.clone(), theirs.clone());
    sheet::ask_then(app, None, "Project Inside", message, Level::Info, &buttons, move |pressed| {
        let prefer = match pressed.as_deref() {
            Some(b) if b == "Merge" || b == ours2 => Some(Prefer::Outer),
            Some(b) if b == theirs2 => Some(Prefer::Inner),
            _ => None,
        };
        if let Some(prefer) = prefer
            && let Err(e) = merge_into(&handle, &root, &next, prefer)
        {
            sheet::tell(&handle, None, "Merge Projects", e, Level::Error);
        }
        offer_merges(&handle, root, inner);
    });
}

/// The project at `inner` merged into the one at `root` around it: `root`'s `write.toml` written, `inner`'s to the
/// Trash, `inner` out of the bar and Open Recent and its tile closed (its files `root`'s from now on).
fn merge_into(app: &AppHandle, root: &Path, inner: &Path, prefer: Prefer) -> Result<(), String> {
    let mut outer = Project::read(root).map_err(|e| e.to_string())?;
    let project = Project::read(inner).map_err(|e| e.to_string())?;
    outer.set(&nested::merge(&outer, &project, prefer).manifest).map_err(|e| e.to_string())?;
    papers_app::trash::trash(&inner.join(MANIFEST))?;
    with_saved(app, |saved| saved.merged(inner));
    if crate::tabs::window_of_project(app, inner).is_some() {
        documents::close_project(app.clone(), inner.to_string_lossy().into_owned())?;
    }
    changed(app);
    Ok(())
}

/// A project of Open Recent opened as Open Project… opens one; what went wrong is told in a dialog.
pub fn open_reporting(app: &AppHandle, root: &Path) {
    if let Err(e) = open(app, root) {
        sheet::tell(app, None, "Open Project", e, Level::Error);
    }
}

/// A tile whose folder is not found, clicked (or its Locate…): the folder it is now chosen, from the nearest folder
/// still there; the project there in every place the app keeps it (the bar, Open Recent, its tabs), then opened.
#[papers_guard::command]
pub fn locate_project(app: AppHandle, root: String) {
    let from = PathBuf::from(root);
    let mut dialog = app.dialog().file().set_title(format!("Locate {}", folder_name(&from)));
    if let Some(near) = from.ancestors().skip(1).find(|dir| dir.is_dir()) {
        dialog = dialog.set_directory(near);
    }
    let handle = app.clone();
    dialog.pick_folder(move |folder| {
        let Some(to) = folder.and_then(|f| f.into_path().ok()).and_then(|f| f.canonicalize().ok()) else { return };
        with_saved(&handle, |saved| *saved = saved.relocated(&from, &to));
        open_reporting(&handle, &to);
    });
}

/// The + of the project bar: Open Project….
#[papers_guard::command]
pub fn choose_project(app: AppHandle) {
    choose(&app);
}

/// Open Project…: the folder to choose.
pub fn choose(app: &AppHandle) {
    let handle = app.clone();
    app.dialog().file().set_title("Open Project").pick_folder(move |folder| {
        let Some(root) = folder.and_then(|f| f.into_path().ok()) else { return };
        open_reporting(&handle, &root);
    });
}

/// A file of a project chosen for Project Settings: its library (`library`: a `.bib` file) or its notes (`notes`: a
/// Markdown file), by its path relative to the project's folder when it is inside it; none when the dialog was
/// cancelled.
#[papers_guard::command]
pub async fn choose_in_project(app: AppHandle, root: String, what: String) -> Option<String> {
    let path = pick_file(&app, Path::new(&root), &what)?;
    Some(path.strip_prefix(&root).map(s).unwrap_or_else(|_| s(&path)))
}

/// The dialog that chooses a file of the project at `root`: `what` it is to be, `library` or `notes`.
pub fn pick_file(app: &AppHandle, root: &Path, what: &str) -> Option<PathBuf> {
    let (title, kind, extensions): (&str, &str, &[&str]) = match what {
        "notes" => ("Notes", "Markdown", &["md", "markdown", "qmd", "txt"]),
        _ => ("Library", "BibTeX", &["bib"]),
    };
    app.dialog().file().set_title(title).set_directory(root).add_filter(kind, extensions).blocking_pick_file().and_then(|f| f.into_path().ok())
}

/// What the page's project shows of the writing tools (View ▸ Show Build, Show Review): both outside a project.
#[derive(Serialize, Clone, Copy)]
pub struct Tools {
    pub build: bool,
    pub review: bool,
}

/// The project of a page: that of its tab, else that of its file.
fn project_of_page(app: &AppHandle, label: &str) -> Option<Project> {
    let root = crate::tabs::project_of_page(app, label).or_else(|| documents::path_of(app, label).and_then(|f| project::find(&f)))?;
    Project::read(&root).ok()
}

fn tools_of_page(app: &AppHandle, label: &str) -> Tools {
    project_of_page(app, label).map_or(Tools { build: true, review: true }, |p| Tools { build: p.shows_build(), review: p.shows_review() })
}

/// What the page's project shows of the writing tools.
#[papers_guard::command]
pub fn tools_of(window: Webview) -> Tools {
    tools_of_page(window.app_handle(), window.label())
}

/// View ▸ Show Build and Show Review ticked as the project of the page in front has them (none: ticked, off).
pub fn sync_tools_menu(app: &AppHandle, label: &str) {
    let has = project_of_page(app, label).is_some();
    let tools = tools_of_page(app, label);
    for (id, on) in [("show-build", tools.build), ("show-review", tools.review)] {
        if let Some(item) = app.menu().and_then(|m| m.get(id)).and_then(|k| k.as_check_menuitem().cloned()) {
            let _ = item.set_checked(on);
            let _ = item.set_enabled(has);
        }
    }
}

/// The build (`build`) or the review's tools of `project` shown or not, written in its `write.toml` (made then, if it
/// has none); the pages told (`tools-changed`).
fn set_tools(app: &AppHandle, project: &mut Project, build: bool, on: bool) -> Result<(), String> {
    let mut manifest = project.manifest.clone();
    if build {
        manifest.show_build = Some(on);
    } else {
        manifest.show_review = Some(on);
    }
    project.set(&manifest).map_err(|e| e.to_string())?;
    let _ = app.emit("tools-changed", ());
    Ok(())
}

/// View ▸ Show Build (`build`) or Show Review: turned over for the project of the page in front.
pub fn toggle_tools(app: &AppHandle, build: bool) {
    let Some(front) = documents::front(app) else { return };
    let label = front.label().to_string();
    if let Some(mut project) = project_of_page(app, &label) {
        let on = !if build { project.shows_build() } else { project.shows_review() };
        if let Err(e) = set_tools(app, &mut project, build, on) {
            sheet::tell(app, None, "Show Build and Review", e, Level::Error);
        }
    }
    sync_tools_menu(app, &label);
}

/// What the folder of a project says of itself (write_core::detect), read off the main thread: the sidebar's line of
/// what was found, Project Settings's list.
#[papers_guard::command]
pub async fn project_found(root: String) -> Vec<write_core::detect::Found> {
    tauri::async_runtime::spawn_blocking(move || write_core::detect::detect(Path::new(&root))).await.unwrap_or_default()
}
