//! The preview and the PDF of a text in tabs of their own (View ▸ Panes ▸ In Tabs of Their Own; a small screen),
//! rather than beside it. The PDF's tab is a PDF's (`pdf` page), brought forward or opened, with the place of the
//! text to show in it (`pdf_tab_show`, taken by the page: `take_show_source`). The preview's tab (`preview-N`,
//! the `preview` page) is drawn from the text's tab: the text's page sends it what pandoc made and the block of its
//! cursor, and the preview's sends back its clicks (`relay`, both ways).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, EventTarget, Manager, Webview};

use crate::documents;

/// A place of a text to show in its PDF: the line, how far along it the cursor is, the word and the words around it
/// (the map the build left beside the PDF), and phrases of the line to look for without one.
#[derive(Clone, Serialize, Deserialize)]
pub struct ShowSource {
    source: String,
    line: u32,
    along: f64,
    word: String,
    before: Vec<String>,
    after: Vec<String>,
    phrases: Vec<String>,
}

#[derive(Default)]
pub struct PaneTabs {
    /// the place each PDF's tab is to show, till it takes it (a tab just opened is not listening yet)
    shows: Mutex<HashMap<String, ShowSource>>,
    /// each text's preview tab
    previews: Mutex<HashMap<String, String>>,
    /// the text each tab of a pane (a PDF's, the notes') was last shown from (Show PDF, Show Notes in that tab go back
    /// to it)
    shown_from: Mutex<HashMap<String, String>>,
    /// the page each PDF's tab is to show, and the words to find from there, till it takes them (a link of the notes)
    pages: Mutex<HashMap<String, PageAsked>>,
    next: AtomicUsize,
}

/// The PDF of the asking text in a tab of its own, brought forward or opened; the place `show` shown in it.
#[papers_guard::command]
pub fn pdf_tab_show(window: Webview, show: Option<ShowSource>) -> Result<(), String> {
    let app = window.app_handle();
    let source = documents::path_of(app, window.label()).ok_or("Save the document first, to show its PDF")?;
    let pdf = crate::sidepdf::pdf_of(app, &source).ok_or("No PDF yet: Build first, or choose one with the PDF beside the text")?;
    if let Some(show) = show {
        let state = app.state::<PaneTabs>();
        let key = pdf.to_string_lossy().into_owned();
        state.shows.lock().unwrap().insert(key, show);
    }
    if let Some(page) = show_in_tab(app, window.label(), &pdf)? {
        let _ = app.emit_to(EventTarget::webview(&page), "show-source", ());
    }
    Ok(())
}

/// The file of a pane (a PDF, the notes) in a tab of its own, brought forward or opened, shown from the text of page
/// `from` (Show PDF or Show Notes in that tab goes back to it: `tab_back`). Its page when it was open already.
pub fn show_in_tab(app: &AppHandle, from: &str, file: &Path) -> Result<Option<String>, String> {
    // as the pages know their files
    let file = &file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    let page = crate::tabs::page_of(app, file);
    app.state::<PaneTabs>().shown_from.lock().unwrap().insert(file.to_string_lossy().into_owned(), from.to_string());
    match page {
        Some(page) => {
            crate::tabs::select(app, &page);
            Ok(Some(page))
        }
        None => documents::open_file(app, file).map(|()| None),
    }
}

/// A page of a PDF to show, and the words to find from there.
#[derive(Clone, Serialize)]
pub struct PageAsked {
    page: u32,
    quote: Option<String>,
}

/// A PDF opened at `page` (a link of the notes), the words `quote` found from there: its tab brought forward or
/// opened, and told the page.
pub fn show_page(app: &AppHandle, pdf: &Path, page: u32, quote: Option<String>) -> Result<(), String> {
    let pdf = &pdf.canonicalize().unwrap_or_else(|_| pdf.to_path_buf());
    app.state::<PaneTabs>().pages.lock().unwrap().insert(pdf.to_string_lossy().into_owned(), PageAsked { page, quote });
    eprintln!("[papers-write {}] {} asked at page {page}", crate::tabs::stamp(), pdf.display());
    match crate::tabs::page_of(app, pdf) {
        Some(label) => {
            crate::tabs::select(app, &label);
            let _ = app.emit_to(EventTarget::webview(&label), "page-to", ());
            Ok(())
        }
        None => documents::open_file(app, pdf),
    }
}

/// The page a PDF's tab is to show, once (none: nothing asked).
#[papers_guard::command]
pub fn take_page(window: Webview) -> Option<PageAsked> {
    let app = window.app_handle();
    let pdf = documents::path_of(app, window.label())?;
    app.state::<PaneTabs>().pages.lock().unwrap().remove(pdf.to_string_lossy().as_ref())
}

/// View ▸ Show PDF in a PDF's tab, or Show Notes in the notes' tab (in tabs: the pane in front): back to the text it
/// was last shown from, as Show Preview in a preview's tab goes back to its text. Whether there was one.
#[papers_guard::command]
pub fn tab_back(window: Webview) -> bool {
    let app = window.app_handle();
    let Some(file) = documents::path_of(app, window.label()) else {
        return false;
    };
    let text = app.state::<PaneTabs>().shown_from.lock().unwrap().get(file.to_string_lossy().as_ref()).cloned();
    match text.filter(|t| app.get_webview(t).is_some()) {
        Some(text) => {
            crate::tabs::select(app, &text);
            true
        }
        None => false,
    }
}

/// The PDFs a PDF's tab offers in its place (its project's, the most recently written first).
#[papers_guard::command]
pub fn pdf_tab_offered(window: Webview) -> Vec<crate::sidepdf::Offered> {
    let app = window.app_handle();
    documents::path_of(app, window.label()).map(|pdf| crate::sidepdf::offered_for(&pdf)).unwrap_or_default()
}

/// A PDF chosen in a PDF's tab (none: the one built from the text): the PDF of the text it was shown from from now
/// on, as the PDF beside the text chooses it, and its tab brought forward (opened if need be). Without such a text,
/// the PDF chosen opened.
#[papers_guard::command]
pub fn pdf_tab_choose(window: Webview, pdf: Option<String>) -> Result<(), String> {
    let app = window.app_handle();
    let shown = documents::path_of(app, window.label()).ok_or("No PDF in this tab")?;
    let text = app.state::<PaneTabs>().shown_from.lock().unwrap().get(shown.to_string_lossy().as_ref()).cloned();
    let source = text.as_deref().filter(|t| app.get_webview(t).is_some()).and_then(|t| documents::path_of(app, t));
    let chosen = match (&source, pdf) {
        (Some(source), pdf) => {
            crate::projects::with_saved(app, |saved| match &pdf {
                Some(pdf) => saved.pdfs.insert(source.clone(), pdf.into()),
                None => saved.pdfs.remove(source),
            });
            crate::sidepdf::pdf_of(app, source).ok_or("No PDF built from this text yet: Build first")?
        }
        (None, Some(pdf)) => pdf.into(),
        (None, None) => return Err("This PDF was not shown from a text".into()),
    };
    if let Some(text) = text {
        app.state::<PaneTabs>().shown_from.lock().unwrap().insert(chosen.to_string_lossy().into_owned(), text);
    }
    match crate::tabs::page_of(app, &chosen) {
        Some(page) => {
            crate::tabs::select(app, &page);
            Ok(())
        }
        None => documents::open_file(app, &chosen),
    }
}

/// The place a PDF's tab is to show, once (none: nothing asked).
#[papers_guard::command]
pub fn take_show_source(window: Webview) -> Option<ShowSource> {
    let app = window.app_handle();
    let pdf = documents::path_of(app, window.label())?;
    app.state::<PaneTabs>().shows.lock().unwrap().remove(pdf.to_string_lossy().as_ref())
}

/// The preview of the asking text in a tab of its own, beside it: brought forward when it is open, else made. Its
/// label.
#[papers_guard::command]
pub fn preview_tab(window: Webview) -> Result<String, String> {
    open_preview(window.app_handle(), window.label())
}

/// The asking text's preview tab, when it has one (a text's tab loaded after its preview's: at the start).
#[papers_guard::command]
pub fn preview_tab_of(window: Webview) -> Option<String> {
    let app = window.app_handle();
    app.state::<PaneTabs>().previews.lock().unwrap().get(window.label()).cloned().filter(|l| app.get_webview(l).is_some())
}

/// The preview of the text of page `text` in a tab of its own, beside it: brought forward when it is open, else
/// made. Its label.
pub fn open_preview(app: &AppHandle, text: &str) -> Result<String, String> {
    let text = text.to_string();
    let state = app.state::<PaneTabs>();
    let open = state.previews.lock().unwrap().get(&text).cloned().filter(|l| app.get_webview(l).is_some());
    if let Some(label) = open {
        crate::tabs::select(app, &label);
        return Ok(label);
    }
    let name = documents::path_of(app, &text).as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let label = format!("preview-{}", state.next.fetch_add(1, Ordering::Relaxed) + 1);
    state.previews.lock().unwrap().insert(text.clone(), label.clone());
    crate::tabs::add_beside(app, &label, &format!("/preview?of={text}"), &text, format!("Preview: {name}")).map_err(|e| e.to_string())?;
    Ok(label)
}

/// What a text's tab and its preview's tab tell each other: `event` with `payload` to the page `to`; whether it is
/// there.
#[papers_guard::command]
pub fn relay(app: AppHandle, to: String, event: String, payload: serde_json::Value) -> bool {
    if app.get_webview(&to).is_none() {
        return false;
    }
    app.emit_to(EventTarget::webview(&to), &event, payload).is_ok()
}

/// Whether the tab of `page` is the one in front of its window.
#[papers_guard::command]
pub fn tab_in_front(app: AppHandle, page: String) -> bool {
    crate::tabs::window_of(&app, &page).and_then(|w| crate::tabs::front_of(&app, &w)).as_deref() == Some(page.as_str())
}

/// The tab of `page` brought forward (the text, from its preview's Go to Source).
#[papers_guard::command]
pub fn bring_tab(app: AppHandle, page: String) {
    crate::tabs::select(&app, &page);
}

/// The file of the page `page` (the preview's tab: its text's, for the project around it).
#[papers_guard::command]
pub fn page_path(app: AppHandle, page: String) -> Option<String> {
    documents::path_of(&app, &page).map(|p| p.to_string_lossy().into_owned())
}

/// A tab gone: a preview's forgotten. A preview's tab closed (not the app quitting): its text told, which keeps it
/// as not shown (else the text, opened again, made its preview again).
pub fn closed(app: &AppHandle, page: &str) {
    let mut texts = Vec::new();
    app.state::<PaneTabs>().previews.lock().unwrap().retain(|text, preview| {
        if preview == page {
            texts.push(text.clone());
        }
        text != page && preview != page
    });
    if crate::tabs::is_quitting(app) {
        return;
    }
    for text in texts {
        let _ = app.emit_to(EventTarget::webview(&text), "preview-tab-closed", ());
    }
}
