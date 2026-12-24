//! The menu bar. New, Open…, Open Recent (the projects opened before), Open Project…, Save, Close, Build and PDF are the app's (Build to the page of the window in front, as `menu`; PDF to a PDF's page, as `pdf`); Undo, Redo, Symbols…, References… and Check Citations… go to the editor of the window in
//! front (event `edit`, the id of the item), File ▸ Exchange to its page (event `exchange`), Cite as [@key] to the list of references (event `cite-key`), Project Settings… to its page (event `project-info`), and Save to its page (event `menu`).
//! The Review menu goes to the page of the window in front as `review-menu` with the id of the item, the Git menu as `git-menu`, the Format menu as `format` with the format (`bold`, `heading`, …).
//! Edit ▸ Find goes to the page in front as `find` (the text's bar, a PDF's search, the sidebar's search of the
//! project); View ▸ Show Preview, Show Sidebar and Show Outline as `preview`, `sidebar` and `outline`; the Go menu as
//! `go` (a PDF's Back, Forward and pages; in a text Back and Forward are ⌘[ and ⌘], indent less and more).

use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter, EventTarget, Manager, Wry};

use crate::documents;

/// The keys of macOS, else those of Linux and Windows.
const MAC: bool = cfg!(target_os = "macos");

/// File ▸ Open Recent, kept to be filled again when the list of recent projects changes.
pub struct RecentMenu(Submenu<Wry>);

/// The id of the item of a recent project: the prefix and the folder's path.
const RECENT: &str = "recent:";

/// `submenu` made to list `recent` (a missing folder disabled), then a separator and Clear Menu.
fn fill_recent(app: &AppHandle, submenu: &Submenu<Wry>, recent: &[PathBuf]) -> tauri::Result<()> {
    for old in submenu.items()? {
        submenu.remove(&old)?;
    }
    for root in recent {
        let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| root.to_string_lossy().into_owned());
        let id = format!("{RECENT}{}", root.display());
        submenu.append(&MenuItem::with_id(app, id, name, root.exists(), None::<&str>)?)?;
    }
    submenu.append(&PredefinedMenuItem::separator(app)?)?;
    submenu.append(&MenuItem::with_id(app, "recent-clear", "Clear Menu", !recent.is_empty(), None::<&str>)?)
}

/// Open Recent made to list `recent`.
pub fn refill_recent(app: &AppHandle, recent: &[PathBuf]) {
    if let Some(menu) = app.try_state::<RecentMenu>()
        && let Err(e) = fill_recent(app, &menu.0, recent)
    {
        eprintln!("Open Recent: {e}");
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item =
        |id: &str, text: &str, keys: Option<&str>| MenuItem::with_id(app, id, text, true, keys);
    let separator = || PredefinedMenuItem::separator(app);
    let app_menu = Submenu::with_items(
        app,
        "Papers Write",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &item("check-updates", "Check for Updates…", None)?,
            &separator()?,
            &item("settings", "Settings…", Some("CmdOrCtrl+,"))?,
            &separator()?,
            &PredefinedMenuItem::services(app, None)?,
            &separator()?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &separator()?,
            // not the predefined one: that asks the app to terminate, which is kept from ending it with the last window
            &item("quit", "Quit Papers Write", Some("CmdOrCtrl+Q"))?,
        ],
    )?;
    // a review that comes in or goes out without the app on the other side
    let exchange = Submenu::with_items(
        app,
        "Exchange",
        true,
        &[
            &item("send-review", "Send for Review…", None)?,
            &item("send-back", "Send Back…", None)?,
            &separator()?,
            &item("compare", "Compare as Suggestions…", None)?,
            &separator()?,
            &item("word-export", "Export as Word with Changes…", None)?,
            &item("critic-export", "Export as CriticMarkup…", None)?,
            &item("review-import", "Import Review…", None)?,
        ],
    )?;
    let recent = Submenu::with_id(app, "open-recent", "Open Recent", true)?;
    fill_recent(app, &recent, &crate::projects::recent(app))?;
    app.manage(RecentMenu(recent.clone()));
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &item("new", "New", Some("CmdOrCtrl+N"))?,
            &item("open", "Open…", Some("CmdOrCtrl+O"))?,
            &recent,
            &item("open-project", "Open Project…", Some("Shift+CmdOrCtrl+O"))?,
            &separator()?,
            &item("save", "Save", Some("CmdOrCtrl+S"))?,
            &item("close", "Close", Some("CmdOrCtrl+W"))?,
            // the tabs of the project in front, after one question for what is not saved; no key, so never by mistake
            &item("close-all", "Close All Tabs of This Project", None)?,
            // the same, then the project out of the window and the bar (Open Recent opens it again on its tabs)
            &item("close-project", "Close Project", None)?,
            &separator()?,
            &item("print", "Print…", None)?,
            &separator()?,
            // ⌘I is Italic
            &item("project-info", "Project Settings…", Some("Shift+CmdOrCtrl+I"))?,
            &separator()?,
            &exchange,
        ],
    )?;
    // the window in front finds (its text, or its PDF); Find in Project… is the sidebar's search
    let find = Submenu::with_items(
        app,
        "Find",
        true,
        &[
            &item("find", "Find…", Some("CmdOrCtrl+F"))?,
            // outside macOS, the keys of the editors there (gedit, VS Code, Sublime): Ctrl+H Replace, F3 Find Next,
            // Ctrl+G Go to Line
            &item("find-replace", "Find and Replace…", Some(if MAC { "Alt+CmdOrCtrl+F" } else { "Ctrl+H" }))?,
            &item("find-next", "Find Next", Some(if MAC { "CmdOrCtrl+G" } else { "F3" }))?,
            &item("find-previous", "Find Previous", Some(if MAC { "Shift+CmdOrCtrl+G" } else { "Shift+F3" }))?,
            &item("find-selection", "Use Selection for Find", Some("CmdOrCtrl+E"))?,
            &separator()?,
            &item("find-project", "Find in Project…", Some("Shift+CmdOrCtrl+F"))?,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &item("undo", "Undo", Some("CmdOrCtrl+Z"))?,
            &item("redo", "Redo", Some("Shift+CmdOrCtrl+Z"))?,
            &separator()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
            &separator()?,
            &find,
            &separator()?,
            &item("select-next", "Select Next Occurrence", Some("CmdOrCtrl+D"))?,
            // outside macOS Ctrl+/ comments, as in the editors there; Symbols moves aside
            &item("toggle-comment", "Toggle Comment", if MAC { None } else { Some("Ctrl+/") })?,
            &item("symbols", "Symbols…", Some(if MAC { "CmdOrCtrl+/" } else { "Alt+Ctrl+/" }))?,
            &separator()?,
            &item("references", "References…", Some("Shift+CmdOrCtrl+R"))?,
            // a menu item, not a key of the page: macOS takes ⌘. for Cancel before the page sees it
            &item("cite-key", "Cite as [@key]", Some("CmdOrCtrl+."))?,
            &item("check", "Check Citations…", None)?,
            &separator()?,
            // a line in the project's notes, dated, linked to the cursor's place (View ▸ Show Notes shows them)
            &item("note-here", "Add Note Here", Some("Alt+Shift+CmdOrCtrl+N"))?,
            &separator()?,
            // the selection or the paragraph read, or the reading stopped (the command of Settings ▸ Read Aloud;
            // none set: off); macOS's own key for speaking there
            &MenuItem::with_id(
                app,
                "read-aloud",
                "Read Aloud",
                !crate::settings::get().read_aloud.trim().is_empty(),
                Some(if MAC { "Alt+Escape" } else { "Ctrl+Alt+A" }),
            )?,
        ],
    )?;
    if MAC {
        file.insert(&item("go-to-file", "Go to File…", Some("CmdOrCtrl+P"))?, 2)?;
        file.insert(&item("switch-project", "Switch Project…", Some("Ctrl+Cmd+P"))?, 5)?;
        edit.insert(&item("go-to-line", "Go to Line…", Some("Ctrl+G"))?, 10)?;
    }
    // the formats of the toolbar, at the selection of the text in front (Markdown, or LaTeX in a .tex file)
    let format = Submenu::with_items(
        app,
        "Format",
        true,
        &[
            &item("format-bold", "Bold", Some("CmdOrCtrl+B"))?,
            &item("format-italic", "Italic", Some("CmdOrCtrl+I"))?,
            &item("format-code", "Code", None)?,
            &item("format-link", "Link", Some("CmdOrCtrl+K"))?,
            &separator()?,
            &item("format-heading", "Heading", Some("Shift+CmdOrCtrl+H"))?,
            &item("format-bullet", "Bulleted List", Some("Shift+CmdOrCtrl+8"))?,
            &item("format-numbered", "Numbered List", Some("Shift+CmdOrCtrl+7"))?,
            &item("format-quote", "Quote", Some("Shift+CmdOrCtrl+9"))?,
        ],
    )?;
    // macOS: Alex's View, as it was (the Panes submenu added); elsewhere, grouped (as Linux's apps have them), with
    // the zoom's keys, which the PDF menu has on macOS
    // View ▸ Panes as last chosen (the pages correct it as they load)
    let panes_now = match crate::projects::with_saved(app, |saved| saved.panes.clone()).as_str() {
        "" => "side".to_string(),
        other => other.to_string(),
    };
    let view = if MAC {
        Submenu::with_items(
            app,
            "View",
            true,
            &[
                &item("preview", "Show Preview", Some("Shift+CmdOrCtrl+P"))?,
                &item("pdf-beside", "Show PDF", Some("Alt+Shift+CmdOrCtrl+P"))?,
                // the project's notes, as the preview and the PDF are shown (notes.rs)
                &item("notes-pane", "Show Notes", Some("Alt+CmdOrCtrl+N"))?,
                // the text drawn as its preview but where the cursor is (Settings ▸ Editor, the toolbar's M↓), ticked when on
                &CheckMenuItem::with_id(app, "figures-inline", "Live Preview", true, crate::settings::get().inline_figures, None::<&str>)?,
                // the text's preview and PDF beside it, or in tabs of their own (a small screen: panetabs.rs), or so only
                // while the window is narrow; the one chosen checked by the page (`view_shown`)
                &Submenu::with_items(
                    app,
                    "Panes",
                    true,
                    &[
                        &CheckMenuItem::with_id(app, "panes-side", "Beside the Text", true, panes_now == "side", None::<&str>)?,
                        &CheckMenuItem::with_id(app, "panes-tabs", "In Tabs of Their Own", true, panes_now == "tabs", None::<&str>)?,
                        &CheckMenuItem::with_id(app, "panes-auto", "In Tabs on a Narrow Window", true, panes_now == "auto", None::<&str>)?,
                    ],
                )?,
                // the project's writing tools shown or not (write.toml: show_build, show_review), as the project in
                // front has them (`projects::sync_tools_menu`)
                &CheckMenuItem::with_id(app, "show-build", "Show Build", true, true, None::<&str>)?,
                &CheckMenuItem::with_id(app, "show-review", "Show Review", true, true, None::<&str>)?,
                &item("sidebar", "Show Files", Some("Alt+CmdOrCtrl+S"))?,
                &item("outline", "Show Outline", Some("Alt+CmdOrCtrl+O"))?,
                // the project bar hidden at the window's left edge till the pointer comes there (Settings ▸ Window)
                &CheckMenuItem::with_id(
                    app,
                    "project-bar",
                    "Show Project Bar on Hover",
                    true,
                    crate::settings::get().project_bar == crate::settings::ProjectBar::Hover,
                    None::<&str>,
                )?,
                &separator()?,
                &item("text-wider", "Text Width +", None)?,
                &item("text-narrower", "Text Width −", None)?,
                &item("text-full", "Full Width", None)?,
                &separator()?,
                &item("zoom-window-in", "Zoom In", None)?,
                &item("zoom-window-out", "Zoom Out", None)?,
                &item("zoom-window-reset", "Actual Size", None)?,
                &separator()?,
                &item("appearance-system", "System Appearance", None)?,
                &item("appearance-light", "Light Appearance", None)?,
                &item("appearance-dark", "Dark Appearance", None)?,
            ],
        )?
    } else {
        Submenu::with_items(
            app,
            "View",
            true,
            &[
                &item("preview", "Show Preview", Some("Shift+CmdOrCtrl+P"))?,
                &item("pdf-beside", "Show PDF", Some("Alt+Shift+CmdOrCtrl+P"))?,
                // the project's notes, as the preview and the PDF are shown (notes.rs)
                &item("notes-pane", "Show Notes", Some("Alt+CmdOrCtrl+N"))?,
                // the text drawn as its preview but where the cursor is (Settings ▸ Editor, the toolbar's M↓), ticked when on
                &CheckMenuItem::with_id(app, "figures-inline", "Live Preview", true, crate::settings::get().inline_figures, None::<&str>)?,
                // the text's preview and PDF beside it, or in tabs of their own (a small screen: panetabs.rs), or so only
                // while the window is narrow; the one chosen checked by the page (`view_shown`)
                &Submenu::with_items(
                    app,
                    "Panes",
                    true,
                    &[
                        &CheckMenuItem::with_id(app, "panes-side", "Beside the Text", true, panes_now == "side", None::<&str>)?,
                        &CheckMenuItem::with_id(app, "panes-tabs", "In Tabs of Their Own", true, panes_now == "tabs", None::<&str>)?,
                        &CheckMenuItem::with_id(app, "panes-auto", "In Tabs on a Narrow Window", true, panes_now == "auto", None::<&str>)?,
                    ],
                )?,
                // the project's writing tools shown or not (write.toml: show_build, show_review), as the project in
                // front has them (`projects::sync_tools_menu`)
                &CheckMenuItem::with_id(app, "show-build", "Show Build", true, true, None::<&str>)?,
                &CheckMenuItem::with_id(app, "show-review", "Show Review", true, true, None::<&str>)?,
                &separator()?,
                // the sidebar on a tab (pressed again: hidden); outside macOS O for the files (open), H for the outline (the
                // headings), as Ctrl+Shift+F is the search's
                &item("sidebar", "Show Files", Some(if MAC { "Alt+CmdOrCtrl+S" } else { "Ctrl+Alt+O" }))?,
                &item("outline", "Show Outline", Some(if MAC { "Alt+CmdOrCtrl+O" } else { "Ctrl+Alt+H" }))?,
                // the project bar hidden at the window's left edge till the pointer comes there (Settings ▸ Window)
                // the bar pinned (always shown), or sliding in on hover: the bar's own pin does the same
                &CheckMenuItem::with_id(
                    app,
                    "project-bar",
                    "Pin the Project Bar",
                    true,
                    crate::settings::get().project_bar != crate::settings::ProjectBar::Hover,
                    None::<&str>,
                )?,
                // as Sublime's: the window over the whole screen; and with only the text (no menu bar, tabs, bars, foot)
                &item("full-screen", "Full Screen", Some("F11"))?,
                &item("distraction-free", "Distraction Free", Some("Shift+F11"))?,
                &separator()?,
                // the keys of zooming, whatever the tab: a text's window zoomed, a PDF's pages (the PDF menu's, without
                // keys); ⌃+ itself where + is a key of its own (Italian, German…) is the page's (`zoom_key`); in the menu
                // itself, not a submenu, for their keys to be seen
                &item("zoom-in", "Zoom In", Some("CmdOrCtrl+="))?,
                &item("zoom-out", "Zoom Out", Some("CmdOrCtrl+-"))?,
                &item("zoom-fit", "Actual Size (a PDF: Fit Width)", Some("CmdOrCtrl+0"))?,
                &separator()?,
                &Submenu::with_items(
                    app,
                    "Text",
                    true,
                    &[
                        &item("text-wider", "Wider", None)?,
                        &item("text-narrower", "Narrower", None)?,
                        &item("text-full", "Full Width", None)?,
                    ],
                )?,
                &Submenu::with_items(
                    app,
                    "Appearance",
                    true,
                    &[
                        &item("appearance-system", "As the System", None)?,
                        &item("appearance-light", "Light", None)?,
                        &item("appearance-dark", "Dark", None)?,
                    ],
                )?,
            ],
        )?
    };
    // the PDF in front: back to the page a link or a jump left, and its pages (a text takes ⌘[ ⌘] as its indent)
    // all the moving about, as VS Code's Go menu: between the tabs (papers-tabs' items, as each app has them), to a
    // file, a line, a project, and in a PDF
    let go = Submenu::new(app, "Go", true)?;
    if MAC {
        // macOS: Alex's Go, as Preview's: the PDF's
        go.append_items(&[
            &item("back", "Back", Some("CmdOrCtrl+["))?,
            &item("forward", "Forward", Some("CmdOrCtrl+]"))?,
            &separator()?,
            &item("previous-page", "Previous Page", None)?,
            &item("next-page", "Next Page", None)?,
            &item("first-page", "First Page", None)?,
            &item("last-page", "Last Page", None)?,
            &separator()?,
            &item("go-to-page", "Go to Page…", Some("Alt+CmdOrCtrl+G"))?,
        ])?;
    } else {
        for item in crate::tabs::menu::items(app)? {
            go.append(&item)?;
        }
        go.append_items(&[
            &separator()?,
            // as Sublime's Goto Anything: a file of the project, a heading (@), a line (:)
            &item("go-to-file", "Go to File…", Some("CmdOrCtrl+P"))?,
            &item("go-to-line", "Go to Line…", Some("Ctrl+G"))?,
            // as Sublime's Quick Switch Project, on its keys: ⌃⌘P on macOS, Ctrl+Alt+P elsewhere
            &item("switch-project", "Switch Project…", Some(if MAC { "Ctrl+Cmd+P" } else { "Ctrl+Alt+P" }))?,
            &separator()?,
            // in a PDF: back and forward along its links and jumps, its pages
            &Submenu::with_items(
                app,
                "In the PDF",
                true,
                &[
                    &item("back", "Back", Some("CmdOrCtrl+["))?,
                    &item("forward", "Forward", Some("CmdOrCtrl+]"))?,
                    &separator()?,
                    &item("previous-page", "Previous Page", None)?,
                    &item("next-page", "Next Page", None)?,
                    &item("first-page", "First Page", None)?,
                    &item("last-page", "Last Page", None)?,
                    &separator()?,
                    &item("go-to-page", "Go to Page…", Some("Alt+CmdOrCtrl+G"))?,
                ],
            )?,
        ])?;
    }
    let build = Submenu::with_items(
        app,
        "Build",
        true,
        &[
            // ⌘B is Bold
            &item("build", "Build", Some("Shift+CmdOrCtrl+B"))?,
            &item(
                "build-show",
                "Build and Show",
                Some("Alt+Shift+CmdOrCtrl+B"),
            )?,
            &separator()?,
            &item("marked-up", "Marked-up PDF…", None)?,
        ],
    )?;
    // outside macOS, the choices of the Build button's ▾ here too, for the tab in front (`profiles::menu_lists`),
    // and where the profiles and the tools are set
    if !MAC {
        let with = Submenu::with_id(app, "build-with", "Build With", true)?;
        let behind = Submenu::with_id(app, "background", "Keep Building (watch)", true)?;
        let on_save = CheckMenuItem::with_id(app, "build-on-save", "Also Build on Save", true, false, None::<&str>)?;
        build.append_items(&[&separator()?, &separator()?, &on_save, &item("build-log", "Show Build Log", None)?, &item("build-profiles", "Build Profiles…", None)?, &item("build-tools", "Build Tools…", None)?])?;
        // the two lists put in (after the first separator) by `profiles::menu_lists` when they have something to list
        crate::profiles::keep_menu_lists(app, build.clone(), with, behind, on_save);
    }
    // the PDF of the window in front (a window of a PDF; the other pages ignore these)
    // macOS: Alex's PDF menu, the zoom's keys in it; elsewhere View has them (and the PDF's own tools)
    let pdf = Submenu::with_items(
        app,
        "PDF",
        true,
        &[
            &item("zoom-in", "Zoom In", Some("CmdOrCtrl+="))?,
            &item("zoom-out", "Zoom Out", Some("CmdOrCtrl+-"))?,
            &item("zoom-fit", "Fit Width", Some("CmdOrCtrl+0"))?,
        ],
    )?;
    let review = Submenu::with_id_and_items(
        app,
        "review",
        "Review",
        true,
        &[
            // a check mark the window in front sets (its mode; `review::focused`, `review_mode`), not the click
            &CheckMenuItem::with_id(app, "suggest", "Suggest Changes", true, false, Some("Shift+CmdOrCtrl+E"))?,
            &item("comment", "Add Comment…", Some("Alt+CmdOrCtrl+M"))?,
            &separator()?,
            &item("panel", "Show Review Panel", Some("Alt+CmdOrCtrl+R"))?,
            &separator()?,
            &CheckMenuItem::with_id(app, "view-markup", "All Markup", true, true, Some("Alt+CmdOrCtrl+1"))?,
            &CheckMenuItem::with_id(app, "view-accepted", "Accepted", true, false, Some("Alt+CmdOrCtrl+2"))?,
            &CheckMenuItem::with_id(app, "view-original", "Original", true, false, Some("Alt+CmdOrCtrl+3"))?,
            &separator()?,
            &item("accept-here", "Accept Change", None)?,
            &item("reject-here", "Reject Change", None)?,
            &item("accept-all", "Accept All", None)?,
            &item("reject-all", "Reject All", None)?,
            &separator()?,
            &item("next", "Next Change", Some("Alt+CmdOrCtrl+Down"))?,
            &item("previous", "Previous Change", Some("Alt+CmdOrCtrl+Up"))?,
            &separator()?,
            &item("cleanup", "Clean Up Review…", None)?,
        ],
    )?;
    let git = Submenu::with_items(
        app,
        "Git",
        true,
        &[
            &item("git-commit", "Commit…", Some("Alt+CmdOrCtrl+K"))?,
            &item("git-pull", "Pull", None)?,
            &item("git-push", "Push", None)?,
            &separator()?,
            &item("git-compare", "Compare with Commit…", None)?,
            &item("git-review-branch", "Review Branch…", None)?,
            &item("git-review-commits", "Review Commits…", None)?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[&PredefinedMenuItem::minimize(app, None)?, &PredefinedMenuItem::maximize(app, None)?],
    )?;
    // macOS: the tabs' items, as each app has them (papers-tabs: Alex's); elsewhere they are in Go
    if MAC {
        window.append(&separator()?)?;
        for item in crate::tabs::menu::items(app)? {
            window.append(&item)?;
        }
    }
    // macOS adds its own items to this menu: Show Tab Bar, Merge All Windows, the list of the windows
    #[cfg(target_os = "macos")]
    window.set_as_windows_menu_for_nsapp()?;
    if cfg!(target_os = "macos") {
        return Menu::with_items(app, &[&app_menu, &file, &edit, &format, &view, &go, &review, &git, &build, &pdf, &window]);
    }
    // elsewhere: no menu of the app's name (macOS's); Settings… in File, under Project Settings… (the app's and the
    // project's, side by side, as VS Code has its settings in File), Quit at the end of File, About and the updates in
    // Help; Services, Hide and Show All are macOS's
    let at = file.items()?.iter().position(|i| i.id() == "project-info").map_or(0, |i| i + 1);
    file.insert(&item("settings", "Settings…", Some("CmdOrCtrl+,"))?, at)?;
    file.append(&separator()?)?;
    file.append(&item("quit", "Quit", Some("CmdOrCtrl+Q"))?)?;
    let help = Submenu::with_items(
        app,
        "Help",
        true,
        &[&item("check-updates", "Check for Updates…", None)?, &separator()?, &PredefinedMenuItem::about(app, Some("About Papers Write"), None)?],
    )?;
    // no Window menu: its Minimize and Maximize are the title bar's buttons, the tabs' items are in Go
    let _ = window;
    Menu::with_items(app, &[&file, &edit, &format, &view, &go, &review, &git, &build, &help])
}

pub fn on_event(app: &AppHandle, event: MenuEvent) {
    command(app, event.id().as_ref());
}

/// ⌃+ (⌘+) where + is a key of its own (an Italian or German keyboard): the menu's ⌃= is ⌃⇧0 there, so the page
/// says it (`step` 1; -1 and 0 the same for ⌃- and ⌃0, should a layout need them).
#[papers_guard::command]
pub fn zoom_key(app: AppHandle, step: i32) {
    command(&app, match step.signum() {
        1 => "zoom-in",
        -1 => "zoom-out",
        _ => "zoom-fit",
    });
}

/// What a menu item does, by its id.
fn command(app: &AppHandle, id: &str) {
    if crate::tabs::menu::handle(app, id) {
        return;
    }
    match id {
        "new" => {
            if let Err(e) = documents::make(app, None) {
                eprintln!("{e}");
            }
        }
        "open" => documents::choose(app),
        "project-bar" => crate::settings::toggle_project_bar(app),
        "open-project" => crate::projects::choose(app),
        "switch-project" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "switch-project", ());
            }
        }
        // the page of the window in front shows the card of its document's project
        "project-info" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "project-info", ());
            }
        }
        "recent-clear" => crate::projects::clear_recent(app),
        _ if id.starts_with(RECENT) => crate::projects::open_reporting(app, Path::new(&id[RECENT.len()..])),
        "settings" => crate::settings::show(app, None),
        "check-updates" => crate::settings::show(app, Some("updates")),
        "quit" => documents::quit(app),
        "close" => crate::tabs::close_front(app),
        "close-all" => crate::documents::close_all_front(app),
        "close-project" => {
            if let Some(root) = documents::front(app).and_then(|w| crate::tabs::project_of_page(app, w.label())) {
                let _ = crate::documents::close_project(app.clone(), root.to_string_lossy().into_owned());
            }
        }
        "build-tools" => crate::settings::show(app, Some("build")),
        "full-screen" => crate::zen::full_screen(app),
        "distraction-free" => crate::zen::distraction_free(app),
        "build-on-save" => {
            if let Some(page) = documents::front(app) {
                let label = page.label().to_string();
                let on = documents::path_of(app, &label)
                    .and_then(|p| write_core::project::find(&p))
                    .is_some_and(|root| crate::projects::with_saved(app, |saved| saved.build_on_save.contains(&root)));
                if let Err(e) = crate::profiles::set_build_on_save(page, !on) {
                    crate::sheet::tell(app, None, "Also Build on Save", e, crate::sheet::Level::Error);
                }
                let _ = app.emit_to(EventTarget::webview(&label), "profiles-changed", ());
            }
        }
        // the background's log (or the last Build's LaTeX log) in a tab of its own
        "build-log" => {
            let source = documents::front(app).and_then(|page| documents::path_of(app, page.label()));
            let log = source.as_deref().and_then(|s| crate::profiles::build_log(app, s));
            let opened = match log {
                Some(log) => documents::open_file(app, &log),
                None => Err("No build log yet: nothing was built for this document, and nothing runs in the background of its project".into()),
            };
            if let Err(e) = opened {
                crate::sheet::tell(app, None, "Show Build Log", e, crate::sheet::Level::Error);
            }
        }
        "build-profiles" => {
            if let Some(page) = documents::front(app)
                && let Err(e) = crate::profiles::reveal_profiles(page)
            {
                crate::sheet::tell(app, None, "Build Profiles", e, crate::sheet::Level::Error);
            }
        }
        _ if id.starts_with("build-with:") || id.starts_with("background:") => {
            let (list, name) = id.split_once(':').unwrap_or_default();
            let name = (!name.is_empty()).then(|| name.to_string());
            if let Some(page) = documents::front(app) {
                let label = page.label().to_string();
                let done = if list == "build-with" {
                    crate::profiles::set_build_profile(page, name).map(|_| ())
                } else {
                    crate::profiles::set_background(page, name).map(|_| ())
                };
                if let Err(e) = done {
                    crate::sheet::tell(app, None, "Build", e, crate::sheet::Level::Error);
                }
                let _ = app.emit_to(EventTarget::webview(&label), "profiles-changed", ());
            }
        }
        "print" => {
            if let Some(page) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(page.label()), "print", ());
            }
        }
        // the page writes the document, then asks for the build
        "save" | "build" | "build-show" | "marked-up" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "menu", id);
            }
        }
        // the page of the window asks what is needed (the revisions, a file, a name) and the backend does the rest
        "send-review" | "send-back" | "compare" | "word-export" | "critic-export" | "review-import" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "exchange", id);
            }
        }
        "find" | "find-replace" | "find-next" | "find-previous" | "find-selection" | "find-project" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "find", id);
            }
        }
        "cite-key" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "cite-key", ());
            }
        }
        "figures-inline" => crate::settings::toggle_inline_figures(app),
        "show-build" => crate::projects::toggle_tools(app, true),
        "show-review" => crate::projects::toggle_tools(app, false),
        "text-wider" => crate::settings::step_text_width(app, 1.0),
        "text-narrower" => crate::settings::step_text_width(app, -1.0),
        "text-full" => crate::settings::toggle_full_width(app),
        // the whole window, text and all (the text's own size is Settings ▸ Editor ▸ Size)
        // macOS's View: the whole window, text and all (the text's own size is Settings ▸ Editor ▸ Size)
        "zoom-window-in" => crate::settings::step_zoom(app, 1.0),
        "zoom-window-out" => crate::settings::step_zoom(app, -1.0),
        "zoom-window-reset" => crate::settings::step_zoom(app, 0.0),
        "panes-side" | "panes-tabs" | "panes-auto" => {
            // one of the three, whatever tab is in front (a PDF's too): the marks at once (GTK ticks the one clicked by
            // itself), kept, and every page told (the texts change their panes' form)
            let mode = id.trim_start_matches("panes-").to_string();
            for other in ["side", "tabs", "auto"] {
                if let Some(item) = crate::menu::check_item(app, &format!("panes-{other}")) {
                    let _ = item.set_checked(other == mode);
                }
            }
            crate::projects::with_saved(app, |saved| saved.panes = mode.clone());
            let _ = app.emit("panes", mode);
        }
        "appearance-system" => { let _ = crate::settings::set_appearance(app.clone(), crate::settings::Appearance::System); }
        "appearance-light" => { let _ = crate::settings::set_appearance(app.clone(), crate::settings::Appearance::Light); }
        "appearance-dark" => { let _ = crate::settings::set_appearance(app.clone(), crate::settings::Appearance::Dark); }
        "preview" | "pdf-beside" | "notes-pane" | "note-here" | "outline" | "sidebar" | "go-to-file" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), id, ());
            }
        }
        "back" | "forward" | "previous-page" | "next-page" | "first-page" | "last-page" | "go-to-page" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "go", id);
            }
        }
        // a PDF zoomed; a text's size changed instead (⌘= ⌘−)
        "zoom-in" | "zoom-out" | "zoom-fit" => {
            if let Some(window) = documents::front(app) {
                let pdf = documents::path_of(app, window.label()).is_some_and(|p| documents::is_pdf(&p));
                match (pdf, id) {
                    // a text: the window zoomed, all it shows (the text's own size is A− A+, View ▸ Text Size)
                    (false, "zoom-in") => crate::settings::step_zoom(app, 1.0),
                    (false, "zoom-out") => crate::settings::step_zoom(app, -1.0),
                    (false, "zoom-fit") => crate::settings::step_zoom(app, 0.0),
                    _ => {
                        let _ = app.emit_to(EventTarget::webview(window.label()), "pdf", id);
                    }
                }
            }
        }
        "suggest" | "comment" | "panel" | "view-markup" | "view-accepted" | "view-original" | "accept-here" | "reject-here" | "accept-all" | "reject-all" | "next" | "previous" | "cleanup" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "review-menu", id);
            }
        }
        // the page writes the document first, asks what is needed, and the backend runs git
        "git-commit" | "git-pull" | "git-push" | "git-compare" | "git-review-branch" | "git-review-commits" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "git-menu", id);
            }
        }
        _ if id.starts_with("format-") => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "format", &id["format-".len()..]);
            }
        }
        "undo" | "redo" | "symbols" | "references" | "check" | "go-to-line" | "select-next" | "toggle-comment" | "read-aloud" => {
            if let Some(window) = documents::front(app) {
                let _ = app.emit_to(EventTarget::webview(window.label()), "edit", id);
            }
        }
        _ => {}
    }
}

/// A menu a page made, shown at `x`, `y` (logical, in its window) until it closes. In place of
/// Tauri's own popup (`plugin:menu|popup`), which holds the page's table of menus while the menu shows: a menu call of
/// the page meanwhile (an item made, a menu shown) waits for the table on the main thread, which the menu shown needs
/// to close, and the app is frozen. Here the menu is taken from the table, the table let go, and the menu shown.
#[papers_guard::command]
pub async fn popup_menu(webview: tauri::Webview, window: tauri::Window, rid: tauri::ResourceId, x: Option<f64>, y: Option<f64>) -> Result<(), String> {
    use tauri::menu::ContextMenu;
    let menu = webview.resources_table().get::<Menu<Wry>>(rid).map_err(|e| e.to_string())?;
    // never "at the pointer" (muda's `popup`): that menu is put on the screen's root window, which Wayland has no
    // popups on, and the menu never shown holds the pointer and the keys
    menu.popup_at(window, tauri::LogicalPosition::new(x.unwrap_or(0.0), y.unwrap_or(0.0))).map_err(|e| e.to_string())
}

/// An item of the menu bar, in whichever menu or submenu it is (`Menu::get` and `Submenu::get` look only at their own
/// items, not into their submenus).
pub fn find(app: &AppHandle, id: &str) -> Option<tauri::menu::MenuItemKind<Wry>> {
    fn within(items: Vec<tauri::menu::MenuItemKind<Wry>>, id: &str) -> Option<tauri::menu::MenuItemKind<Wry>> {
        items.into_iter().find_map(|kind| {
            if kind.id() == id {
                return Some(kind);
            }
            kind.as_submenu().and_then(|s| within(s.items().ok()?, id))
        })
    }
    within(app.menu()?.items().ok()?, id)
}

/// A check item of the menu bar, wherever it is.
pub fn check_item(app: &AppHandle, id: &str) -> Option<CheckMenuItem<Wry>> {
    find(app, id).and_then(|k| k.as_check_menuitem().cloned())
}

/// A plain item of the menu bar, wherever it is.
fn item_of(app: &AppHandle, id: &str) -> Option<MenuItem<Wry>> {
    find(app, id).and_then(|k| k.as_menuitem().cloned())
}

/// View ▸ Show Sidebar and Show Outline saying Hide while the page in front shows them (as it tells, when it changes and when its
/// window comes to the front); View ▸ Show Preview and Show PDF the same (`view_shown`).
#[papers_guard::command]
pub fn sidebar_shown(app: AppHandle, shown: bool, outline: bool) {
    for (id, on, name) in [("sidebar", shown, "Files"), ("outline", outline, "Outline")] {
        if let Some(item) = item_of(&app, id) {
            let _ = item.set_text(format!("{} {name}", if on { "Hide" } else { "Show" }));
        }
    }
}

/// View ▸ Show Preview, Show PDF and Show Notes saying Hide when the page in front shows them.
#[papers_guard::command]
pub fn view_shown(app: AppHandle, preview: bool, pdf: bool, notes: bool, panes: String) {
    if crate::projects::with_saved(&app, |saved| saved.panes.clone()) != panes {
        crate::projects::with_saved(&app, |saved| saved.panes = panes.clone());
    }
    for (id, shown, name) in [("preview", preview, "Preview"), ("pdf-beside", pdf, "PDF"), ("notes-pane", notes, "Notes")] {
        if let Some(item) = item_of(&app, id) {
            let _ = item.set_text(format!("{} {name}", if shown { "Hide" } else { "Show" }));
        }
    }
    for mode in ["side", "tabs", "auto"] {
        if let Some(item) = crate::menu::check_item(&app, &format!("panes-{mode}")) {
            let _ = item.set_checked(panes == mode);
        }
    }
}

/** Edit ▸ Read Aloud as Read Aloud can be: on while a command is set, Stop Reading while it reads. */
pub fn read_aloud_item(app: &AppHandle, set: Option<bool>, reading: Option<bool>) {
    let Some(item) = item_of(app, "read-aloud") else {
        return;
    };
    if let Some(set) = set {
        let _ = item.set_enabled(set);
    }
    if let Some(reading) = reading {
        let _ = item.set_text(if reading { "Stop Reading" } else { "Read Aloud" });
    }
}
