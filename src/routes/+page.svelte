<script lang="ts">
  // The page of a document window: the file of the window in the editor, filling it, or untitled text kept in the
  // window until it is saved. Markdown for .md, .markdown, .qmd and .txt, LaTeX for .tex, .sty and .cls, monospace for the others. A file written as
  // typed (FileEditor); the changes made to it elsewhere come as `file-changed`; the window made to show another
  // file (an untitled one opened over) comes as `opened`. Save (⌘S) of the menu comes as `menu`: it writes what is
  // typed, or for untitled text asks where to; Undo, Redo and Symbols… as `edit`. Whether untitled text is blank is
  // told to the backend, which asks before closing a window that has some.
  //
  // Build, Build and Show and Marked-up PDF… of the Build menu come as `menu` too, to Build (the text is written first).
  //
  // References… (⇧⌘R) lists the references over the editor (RefList): the document's bibliography and the papers
  // library. What is put in at the cursor as `[@key]` or `\cite{key}` (⌘. comes as `cite-key`, ⌘L) is added to the
  // document's .bib (`cite_key`), and the front matter named in the text if there was none. The backend reads the
  // references from the text typed, which each call sends. Check Citations… lists in a sheet the keys cited that the
  // document's own bibliography lacks (each to add from the library) and the entries it never cites.
  //
  // The foot of the window says the build (Build), what was just done or went wrong,
  // and the state of the document's repository (GitBar; a click opens the Commit sheet). The Git
  // menu (`git-menu`) is Git: Commit…, Pull, Push, Review Branch…, Review Commits…. The Commit sheet is the one way to
  // commit; its message is prefilled from the window's log (`log`, commitLog.ts) of what it did since the last commit:
  // suggestions accepted or rejected, the review cleaned up, edits brought in as suggestions. The log is emptied by a
  // commit, and when the window shows another file.
  //
  // File ▸ Exchange (`exchange`) is Exchange: Compare as Suggestions… and the Word round trip.
  //
  // The project bar, the sidebar and the strip of tabs around the text are those of every tab (Frame).
  //
  // View ▸ Show Preview (⇧⌘P, `preview`) toggles the pane at the right of a Markdown document: pandoc's HTML of the text
  // as typed (`preview`), asked 300 ms after the typing stops, and scrolled to the block the cursor is in.
  // Edit ▸ Find ▸ Find in Project… (⇧⌘F) shows the sidebar on its search (Frame). A match opened comes as `go-to` (or
  // `pending_go_to` for a window made for it), Replace All of the search as `replace-all` to the windows of the files
  // it changes.

  import { readAloudItems, spokenOf } from "$lib/readAloud";
  import { blockIndexAt, pairBlocks, previewBlocks, previewParts } from "$lib/previewBlocks";
  import { slideCount } from "$lib/editor/slides";
  import { moveLineDown, moveLineUp, toggleComment } from "@codemirror/commands";
  import { selectNextOccurrence } from "@codemirror/search";
  import GoToFile from "$lib/GoToFile.svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { emit } from "@tauri-apps/api/event";
  import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem } from "@tauri-apps/api/menu";
  import { LogicalPosition } from "@tauri-apps/api/dpi";
  import { onMount, untrack } from "svelte";
  import { EditorView, keymap } from "@codemirror/view";
  import { EditorState } from "@codemirror/state";
  import { ensureSyntaxTree } from "@codemirror/language";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { part, popupReleased, ready } from "papers-write/project";
  import Preview from "$lib/Preview.svelte";
  import PAGE from "$lib/preview.css?raw";
  import CommentBox from "$lib/CommentBox.svelte";
  import ReviewPanel from "$lib/ReviewPanel.svelte";
  import CriticPanel from "$lib/CriticPanel.svelte";
  import NotesSearch from "$lib/NotesSearch.svelte";
  import { ReviewSession } from "$lib/review.svelte";
  import { notesReview, textReview } from "$lib/reviewer";
  import { colorOf } from "$lib/reviewFormat";
  import { message, type Entry } from "$lib/commitLog";
  import { openPath } from "@tauri-apps/plugin-opener";
  import {
    FileEditor,
    PREFS,
    RefList,
    citation,
    insertSymbol,
    replaceText,
    setColours,
    type EditorPrefs,
    type Item,
    type Completion,
    type Diagnostics,
    type Spelling,
    type Found,
    type ReviewView,
    type HoverSources,
    type FindBar,
    type FindCommand,
    type Heading,
    headingTitle,
    currentHeading,
    type ProjectQuery,
    type Format,
    type FileRead,
    type Status,
    COLUMN_WIDTH_EVENT,
    keys,
    mac,
    type Mark,
    setRendered,
    keepPlace as keepEditorPlace,
    toFile,
  } from "papers-write/editor";
  import Build from "$lib/Build.svelte";
  import Exchange from "$lib/Exchange.svelte";
  import Git from "$lib/Git.svelte";
  import GitBar from "$lib/GitBar.svelte";
  import Toolbar from "$lib/Toolbar.svelte";
  import Frame from "$lib/Frame.svelte";
  import SidePdf from "$lib/SidePdf.svelte";
  import NotesPane from "$lib/NotesPane.svelte";
  import { appendLines, followLink, isAddress, linkOf } from "$lib/notesLinks";
  import { phrasesAt, plainOf } from "$lib/pdfSearch";
  import type { Spot } from "$lib/pdf";
  import { figureImage } from "$lib/pdfImage";
  import { placeKept, placeKey } from "$lib/place";
  import { withImages } from "$lib/previewImages";
  import { timed, waited, watchHeld } from "$lib/held";
  import type { GitState } from "$lib/git";
  import { listen } from "$lib/events";
  import { applyEditor, watchSettings, type Appearance, type Settings } from "$lib/settings";
  import "$lib/theme.css";
  import { overPage } from "$lib/overlay.svelte";
  import { printHtml, printText } from "$lib/print";

  // The toolbar above the text (Toolbar): the formats (also the Format menu, `format`: ⌘B, ⌘I, ⌘K), Add Comment…, Find and Find and
  // Replace, the review panel and the mode.
  //
  // The review (Review menu, `review-menu`): suggesting or editing (ModeControl, at the right of the toolbar), the
  // suggestions and comments of the review files carried onto the text as typed (`review_items`, asked again 500 ms
  // after the typing stops, after each write of the user's, on `review-changed` and when the file changes on disk),
  // given to the editor with `setReview`. Review ▸ Show Review Panel (⌥⌘R) shows them in a column at the right
  // (ReviewPanel), in place of the preview: the two do not show together. Add Comment… (⌥⌘M) opens a box at the selection; ⌘↵ posts.

  /** the file of the window; none while untitled; undefined until the backend says */
  let path = $state<string | null | undefined>();
  let editor = $state<FileEditor>();
  /** what the editor's find bar shows (the toolbar's Find buttons) */
  let findbar = $state<FindBar>(null);
  let builds = $state<Build>();
  let exchange = $state<Exchange>();
  let gitbar = $state<GitBar>();
  /** the repository of the document (git.rs); none when it is not in one */
  let repo = $state<GitState | null>(null);
  let git = $state<Git>();
  // a commit made elsewhere (a terminal) moves HEAD: the log of what the window did is of the commit before it. What the
  // app's own git steps do (a commit, a pull, a checkout) is not that, for the few seconds the state takes to follow.
  let ownStep = false;
  let ownTimer: ReturnType<typeof setTimeout> | undefined;
  function ours() {
    ownStep = true;
    clearTimeout(ownTimer);
    ownTimer = setTimeout(() => (ownStep = false), 6000);
  }
  let head: string | undefined;
  $effect(() => {
    const now = repo?.head;
    untrack(() => {
      if (head && now && now !== head && !ownStep) log = [];
      head = now;
    });
  });
  /** what the window did since the last commit, for the message of the next one */
  let log = $state<Entry[]>([]);
  /** whose draft this window is a review of, when it was opened from a `.review` (a bar at the top; suggest mode to begin with) */
  let reviewing = $state<{ name: string; email: string; round: string; document: string } | null>(null);
  let error = $state("");
  /** a save that failed, where the editor's own errors do not say */
  let problem = $state("");
  /** the text of an untitled window, and whether the backend has been told it is blank */
  let typed = "";
  let blank = true;
  /** the list of references shown over the editor, and how many times the references were read again (it is made anew) */
  let listing = $state(false);
  let refs = $state<RefList>();
  let version = $state(0);
  /** what was done for a key cited, for a moment */
  let note = $state("");
  let noteTimer: ReturnType<typeof setTimeout> | undefined;
  type Check = { missing: string[]; unused: string[] };
  /** the sheet of Check Citations…: the keys, or what went wrong */
  let checking = $state<{ check?: Check; error?: string } | null>(null);
  /** the pane of the preview: shown, what pandoc made of the text, the block of the cursor, its width */
  let previewing = $state(false);
  /** the PDF beside the text rather than the preview (View ▸ Show PDF), and its pane */
  let pdfBeside = $state(false);
  /** the project's notes beside the text (View ▸ Show Notes; in tabs: a tab of their own) */
  let notesBeside = $state(false);
  let notesPane = $state<NotesPane>();
  let sidePdf = $state<SidePdf>();
  let html = $state("");
  let said = $state("");
  let block = $state(0);
  // the pane's width as a share of the window's (not pixels: zoomed, the pane would take the text's room)
  const widthKey = `pane-share:${getCurrentWebview().label}`;
  const stored = (() => {
    try {
      return Number(localStorage.getItem(widthKey));
    } catch {
      return 0;
    }
  })();
  let width = $state(stored > 0.1 && stored < 0.9 ? stored : 0);
  let panes = $state<HTMLElement>();
  /** the project bar and the sidebar around the text (Frame) */
  let frame = $state<Frame>();
  /** the headings of the document and the one the cursor is under, for the outline */
  let headings = $state.raw<Heading[]>([]);
  /** Go to File (⌘P) shown */
  /** Go to File's field open, with what it starts with (`:` for Go to Line) */
  let goingToFile = $state<string | null>(null);
  let here = $state(-1);
  const session = new ReviewSession({ text: () => current(), editor: () => editor, say: (what) => say(what), log: (e) => log.push(e), colours: (m) => setColours(withOwn(m)) });
  /** the review panel at the right: shown (the preview is not while it is) */
  let panel = $state(false);
  /** where the document's suggestions are kept, as its project says: the review's notes, or the text (CriticMarkup) */
  let store = $state<"notes" | "in-file">("notes");
  const inText = $derived(store === "in-file");
  /** the CriticMarkup marks of the text (in-file) */
  let marks = $state.raw<Mark[]>([]);
  /** what the Review menu acts on: the notes' suggestions, or the marks in the text */
  const deps = { editor: () => editor, say: (what: string) => say(what) };
  const byNotes = notesReview(session, deps);
  const byMarks = textReview(() => marks, deps);
  const reviewer = $derived(inText ? byMarks : byNotes);
  /** the user's initials, after the marks they write (Settings ▸ Review) */
  let initials = $state("");

  /** Where the suggestions are kept, asked again (the document read, its project changed). */
  async function askStore() {
    store = await invoke<"notes" | "in-file">("review_store").catch(() => "notes" as const);
  }
  /** the comment being written: the selection it is on and where the box goes */
  let commenting = $state<{ from: number; to: number; x: number; y: number } | null>(null);
  const markdown = $derived(!path || /\.(md|markdown|qmd|txt)$/i.test(path));
  /** a LaTeX file: highlighted and completed, with no symbols typed */
  const latex = $derived(!!path && /\.(tex|sty|cls)$/i.test(path));
  /** a document that builds (Markdown, Quarto, LaTeX; untitled text, to be saved first): the Build button shows
   *  (another file, when its project has build profiles) */
  const buildable = $derived(!path || /\.(md|markdown|qmd|tex)$/i.test(path));

  /** the folder of notes the page is of (none: a paper, or no project), and whether its search is shown */
  let notes = $state<{ root: string; name: string } | null>(null);
  let notesShown = $state(false);
  /** what the project shows of the writing tools (View ▸ Show Build, Show Review; none in a folder of notes but as
   *  set): both outside a project */
  let tools = $state({ build: true, review: true });
  /** the review's tools shown: the project shows them, and it is no folder of notes */
  const reviewTools = $derived(!notes && tools.review);

  async function askNotes() {
    [notes, tools] = await Promise.all([
      invoke<{ root: string; name: string } | null>("notes_of").catch(() => null),
      invoke<{ build: boolean; review: boolean }>("tools_of").catch(() => ({ build: true, review: true })),
    ]);
    // no review (a folder of notes, or View ▸ Show Review off): its tools and the Review menu go
    void invoke("review_off", { off: !notes && tools.review ? false : true }).catch(() => {});
    if (notes || !tools.review) panel = false;
    // a page of no file in a folder of notes: its search, to open one or make one
    if (notes && !path) notesShown = true;
  }

  async function ask() {
    log = [];
    // the file of the page not known (an internal error): said, rather than a page left blank; the rest asked all the same
    try {
      path = (await invoke<{ path: string | null }>("document")).path;
    } catch (e) {
      problem = `This window's file could not be known: ${e}`;
    }
    askStore();
    void askNotes();
    // a preview's tab made for this text before it was loaded (the start): fed from now on
    previewTab = await invoke<string | null>("preview_tab_of").catch(() => null);
    if (previewTab && !inTabs) {
      // made in a tab at the start, but the panes are beside the text now (a wider screen): beside it, in front if
      // the preview's tab was
      const front = await invoke<boolean>("tab_in_front", { page: previewTab }).catch(() => false);
      const tab = previewTab;
      previewTab = null;
      if (front) {
        paneActive = true;
        bringText();
      }
      void invoke("close_tab", { label: tab });
      if (markdown) togglePreview(false);
      if (front) setTimeout(focusPane, 600);
    } else if (previewTab) {
      follow();
      void refresh();
    }
    void restorePane();
    takeReceived();
    // a match of the project's search opened this document: selected once it is read
    const going = await invoke<{ at: number; end: number; mark: boolean } | null>("pending_go_to").catch(() => null);
    if (going) {
      placed = true;
      place.start();
      queueMicrotask(() => goTo(going));
    }
    // else where it was read last, once it is read
    else void textIn.promise.then(() => setTimeout(restorePlace, 30));
  }

  /** Where the text was read last, per file (the pages' storage): the selection, and the place at the top of the
   *  view. Kept as the cursor or the view moves; the file opens there again (not when it is opened at a place: a
   *  match, Go to Source). */
  let placed = false;
  const place = placeKept(() => path ?? null, () => editor?.view());
  function restorePlace() {
    placed = true;
    place.restore();
  }

  /** A place to go to: a match selected, or a place found from a PDF marked (the cursor at its start). */
  function goTo(go: { at: number; end: number; mark: boolean }) {
    if (go.mark) editor?.markFound(go.at, go.end);
    else editor?.select(go.at, go.end);
  }

  /** the reviews sent back and joined to this document (the backend says them, a window made for it is not listening yet) */
  async function takeReceived() {
    try {
      for (const did of await invoke<string[]>("review_received")) log.push({ did });
    } catch {}
  }


  function changed(text: string) {
    typed = text;
    if (previewing || previewTab || rendering) later();
    if (previewing || previewTab) void quickPreview();
    session.reload(500);
    // the file is written half a second after the typing stops
    gitbar?.refresh(1500);
    if (!path && blank !== !text.trim()) invoke("set_blank", { blank: (blank = !text.trim()) });
  }

  let waiting: ReturnType<typeof setTimeout> | undefined;
  let following: ReturnType<typeof setTimeout> | undefined;

  /** measuring (`measure`, side `race`): the whole runs not delayed, so that they end while letters are typed */
  let hurried = false;
  /** how long the last whole run of the preview took (ms) */
  let wholeTook = 0;
  /** The preview asked for after the typing stops: `unhurried`, once the block being typed shows as typed already
   *  (`quickPreview`), so that the whole text is not made again at each short pause: after twice the time a whole run
   *  takes (a slow computer, a long text: a longer pause). */
  function later(unhurried = false) {
    clearTimeout(waiting);
    waiting = setTimeout(refresh, unhurried && !hurried ? Math.min(Math.max(300, 2 * wholeTook), 8000) : 300);
  }

  /** the text a deck of slides (slides.ts): its preview numbers them */
  let deck = $state<{ deck: "headings" | "rules"; first: number } | null>(null);
  /** the preview's tab was behind when the text changed: its preview is to make when it shows */
  let stale = false;
  /** What the preview shown was made of (the last whole run): the text sent (the file's) and where its blocks are in
   *  it; and each block of it made on its own, as `quickPreview` asks them (`alone`). */
  let whole: { text: string; blocks: { from: number; to: number }[]; alone: Map<number, string> } | null = null;
  /** the block the preview's tab is to keep at the next text sent (`hold`) */
  let holding: number | null = null;
  /** The block being typed, when the text has as many blocks as `count`: its index and its text. */
  function quickAt(view: EditorView, count: number) {
    const blocks = shownBlocks(view);
    if (!blocks || blocks.length !== count) return null;
    const index = blockIndexAt(blocks, view.state.selection.main.head);
    // its text as the file has it (what the preview is made of)
    return index < 0 ? null : { index, text: current().slice(toFile(view.state, blocks[index].from), toFile(view.state, blocks[index].to)) };
  }
  let quickBusy = false;
  let quickAgain = false;
  /** what became of each letter's quick preview, counted (told by `measure`) */
  const quickCounts: Record<string, number> = {};
  const quickCount = (what: string) => (quickCounts[what] = (quickCounts[what] ?? 0) + 1);
  /** The block being typed shown in the preview at once (previewQuick.ts), without waiting for the pause at which
   *  the whole text is made again: one at a time, the latest letters last. Only while the text has the blocks the
   *  preview shown was made of: a block added or removed waits for the whole run. */
  async function quickPreview() {
    if (!previewing && !previewTab) return;
    if (quickBusy) return void (quickAgain = true);
    quickBusy = true;
    try {
      do {
        quickAgain = false;
        const [view, of] = [editor?.view(), whole];
        const at = view && of && timed("block typed in", () => quickAt(view, of.blocks.length));
        if (!at || !of) {
          quickCount(!of ? "no whole run yet" : "blocks added or removed");
          break;
        }
        const before = of.blocks[at.index];
        const texts = of.alone.has(at.index) ? [at.text] : [at.text, of.text.slice(before.from, before.to)];
        const made = await invoke<(string | null)[]>("preview_blocks", { texts }).catch(() => []);
        // another whole run shown meanwhile: asked again from it
        if (whole !== of) {
          quickAgain = true;
          continue;
        }
        if (made[1]) of.alone.set(at.index, made[1]);
        const alone = of.alone.get(at.index);
        if (!made[0] || !alone) {
          quickCount("pandoc gave nothing");
          break;
        }
        const [a, n] = await Promise.all([withImages(alone), withImages(made[0])]);
        const left = timed("preview quick", () => previewPane?.quick(at.index, a, n));
        quickCount(left === "" ? "shown" : (left ?? "sent to the tab"));
        // shown as typed: the whole run can wait for a longer pause
        if (!left && waiting !== undefined && !quickAgain) later(true);
        if (previewTab) void invoke("relay", { to: previewTab, event: "preview-quick", payload: { index: at.index, alone, now: made[0] } }).catch(() => {});
      } while (quickAgain);
    } finally {
      quickBusy = false;
    }
  }

  /** the runs asked, counted: the latest one's result is the one shown */
  let refreshed = 0;
  /** the preview's HTML as the app made it (its images named by their keys), for the preview's tab */
  let madeHtml = "";
  /** One run at a time per window: a request while another runs supersedes it (the backend kills the old one). */
  async function refresh() {
    // no run waits for a pause any more (`later`)
    clearTimeout(waiting);
    waiting = undefined;
    if (!previewing && !previewTab && !rendering) return;
    // the preview in a tab behind another (the text's own, usually): made when it is shown again, not at each pause
    // of the typing for no one to see
    if (!previewing && !rendering && previewTab && !(await invoke<boolean>("tab_in_front", { page: previewTab }).catch(() => true))) {
      stale = true;
      return;
    }
    stale = false;
    const turn = ++refreshed;
    // the editor's text as it was sent (its own suggestions held in it, which the file's text has not)
    const sentView = editor?.view();
    const sent = sentView?.state.doc.toString();
    const text = current();
    // its blocks, for the one being typed to be shown at each letter (`quickPreview`): where each is in the text
    // sent, the file's (the editor's holds the user's own suggestions besides)
    const sentBlocks = sentView ? (shownBlocks(sentView)?.map((b) => ({ from: toFile(sentView.state, b.from), to: toFile(sentView.state, b.to) })) ?? null) : null;
    const sentDoc = sentView?.state.doc;
    try {
      const asked = performance.now();
      const made = await waited("preview", invoke<{ html: string; error: string | null; ms: number }>("preview", { text }), (m) => `(pandoc ${m.ms} ms, ${m.html.length} chars)`);
      wholeTook = performance.now() - asked;
      // its images by their URLs (asked once each): the HTML as made is what the preview's tab is sent
      const shown = await withImages(made.html);
      // a later run has given its own meanwhile
      if (turn !== refreshed) return;
      // letters typed since this text was sent: the block they are in, shown as typed already, is kept
      const view = editor?.view();
      const typing = view && sentDoc && view.state.doc !== sentDoc ? quickAt(view, sentBlocks?.length ?? -1) : null;
      holding = typing?.index ?? null;
      previewPane?.hold(holding);
      [html, madeHtml, said] = [shown, made.html, made.error ?? ""];
      whole = sentBlocks ? { text, blocks: sentBlocks, alone: new Map() } : null;
      if (typing) void quickPreview();
      timed("live preview given", () => giveRendered(sent, shown));
      deck = markdown ? slideCount(current()) : null;
      void sendPreview();
    } catch (e) {
      if (String(e) !== "superseded") said = String(e);
    }
  }

  /** The HTML of a run of the preview, given to the editor block by block (paired by their words, `pairBlocks`: the
   *  editor and pandoc may cut the text differently), when the text is still the one it was made of; a block not
   *  paired shown as typed; the references and footnotes at the end drawn after the text. */
  function giveRendered(sent: string | undefined, made: string) {
    const view = editor?.view();
    if (!rendering || !view || sent === undefined || view.state.doc.toString() !== sent) return;
    const tree = ensureSyntaxTree(view.state, view.state.doc.length, 50);
    if (!tree) return;
    const { blocks, hidden } = previewParts(tree, view.state.doc);
    const page = document.createElement("template");
    page.innerHTML = made;
    const elements = [...page.content.children];
    let end = elements.length;
    while (end > 0 && (elements[end - 1].id === "refs" || elements[end - 1].classList.contains("footnotes"))) end--;
    const text = view.state.doc;
    const pairs = pairBlocks(
      blocks.map((b) => text.sliceString(b.from, b.to)),
      elements.slice(0, end).map((e) => e.textContent ?? ""),
    );
    const given = blocks.flatMap((b, i) => {
      const at = pairs[i];
      return at === null ? [] : [{ from: b.from, to: b.to, html: elements[at].outerHTML }];
    });
    // what the preview does not show (a comment, the front matter): a word in its place, a click shows it as typed
    for (const h of hidden) given.push({ from: h.from, to: h.to, html: `<p class="pw-hidden">${h.kind}</p>` });
    given.sort((a, b) => a.from - b.from);
    const tail = elements.slice(end).map((e) => e.outerHTML).join("");
    // the cursor's line kept where it is on screen, whatever the blocks above it become; the first blocks after
    // Live Preview is switched on, with the cursor out of sight: the top of the view
    const place = keepEditorPlace(view, !firstGiven);
    firstGiven = true;
    view.dispatch({ effects: [setRendered.of({ blocks: given, tail }), ...(place ? [place] : [])] });
  }

  /** The blocks of the text as its preview shows them (previewBlocks.ts): the preview's blocks are matched to the
   *  text's by their index among these, whichever way (`follow`, `scrollToBlock`, `followPreviewTab`). */
  function shownBlocks(view: EditorView) {
    // worked out once for a text (asked at each frame of a scroll, and for each move of the cursor)
    if (blocksOf?.doc === view.state.doc) return blocksOf.blocks;
    const tree = ensureSyntaxTree(view.state, view.state.doc.length, 50);
    if (!tree) return null;
    blocksOf = { doc: view.state.doc, blocks: previewBlocks(tree, view.state.doc) };
    return blocksOf.blocks;
  }
  let blocksOf: { doc: EditorView["state"]["doc"]; blocks: ReturnType<typeof previewBlocks> } | null = null;
  /** a block scrolled to (from the preview) starts this far below the top of the text's view */
  const TOP_MARGIN = 48;
  /** the preview follows the view, not the cursor: in a tab of its own always (Ctrl+Tab finds both at the same
   *  place), beside the text as the settings say (and the text then follows the preview) */
  const byView = () => !!previewTab || follows === "view";
  function follow() {
    const view = editor?.view();
    if ((!previewing && !previewTab) || !view) return;
    const { state } = view;
    // by the view: the block at the top of what the text shows (as `followPreviewTab` puts a block there, its start
    // `TOP_MARGIN` below the top); else the cursor's
    const head = byView() ? view.lineBlockAtHeight(view.scrollDOM.scrollTop + TOP_MARGIN + 1).from : state.selection.main.head;
    const blocks = shownBlocks(view);
    if (!blocks) return;
    const index = Math.max(blockIndexAt(blocks, head), 0);
    // the text scrolled to the block the preview shows (`followPreviewTab`): the preview not sent back to the block's
    // start, away from where it is being scrolled
    if (byView() && index === previewAt) return;
    previewAt = -1;
    block = index;
  }
  /** the block the preview was scrolled to, which the text was then scrolled to (`followPreviewTab`) */
  let previewAt = -1;

  /** A click in the preview: the text scrolled to the block clicked (the `index`th block pandoc shows, as `follow`
   *  counts them), its start a little below the top; the cursor stays where it is. */
  /** a paragraph to light as the text's tab comes back to the front (a click in the preview's tab) */
  let toFlash: { from: number; to: number } | null = null;
  function scrollToBlock(index: number, later = false) {
    const view = editor?.view();
    if (!view) return;
    const n = shownBlocks(view)?.[index];
    if (!n) return;
    view.dispatch({ effects: EditorView.scrollIntoView(n.from, { y: "start", yMargin: TOP_MARGIN }) });
    // the paragraph lit a moment, for the eye to find it (in tabs: as the text comes back to the front)
    if (later) toFlash = { from: n.from, to: n.to };
    else editor?.flash(n.from, n.to);
  }

  /** The text scrolled to a block of its preview's tab as that one scrolls (the text behind it, unseen: Ctrl+Tab
   *  finds it there), the cursor left where it is; the preview tab's outline told the heading of that place. */
  function followPreviewTab(index: number) {
    const view = editor?.view();
    if (!view) return;
    const n = shownBlocks(view)?.[index];
    if (!n) return;
    previewAt = index;
    view.dispatch({ effects: EditorView.scrollIntoView(n.from, { y: "start", yMargin: TOP_MARGIN }) });
    shownHeading = currentHeading(headings, n.from);
    void sendOutline();
  }
  /** the heading of what the preview's tab shows (its outline's mark) */
  let shownHeading = -1;
  /** The text's outline, to its preview's tab: its sidebar shows it as the text's does. */
  async function sendOutline() {
    if (!previewTab) return;
    await invoke("relay", { to: previewTab, event: "preview-outline", payload: { headings, here: shownHeading >= 0 ? shownHeading : here } }).catch(() => false);
  }
  $effect(() => {
    void headings;
    if (previewTab) void sendOutline();
  });

  /** The lines moved up or down with Ctrl+Shift+Up/Down, as Sublime Text has it (Alt+Up/Down too, CodeMirror's own):
   *  Papers Write's, not the shared editor's */
  const moveLines = keymap.of([
    { key: "Ctrl-Shift-ArrowUp", run: moveLineUp },
    { key: "Ctrl-Shift-ArrowDown", run: moveLineDown },
  ]);

  /** The cursor's moves, told a moment later. */
  const cursor = EditorView.updateListener.of((u) => {
    // where the text is read, kept (the view moved, or the cursor)
    // the preview beside, scrolled with the text: matched again at the cursor's new line, at once
    // (not at each letter typed: the preview is matched again as it is drawn with the new text, `onloaded`)
    if (u.selectionSet && !u.docChanged && scrollsWith() && !previewLeads && !syncing) syncing = requestAnimationFrame(() => ((syncing = 0), previewFollows()));
    if (!(byView() ? u.docChanged : u.selectionSet || u.docChanged)) return;
    clearTimeout(following);
    following = setTimeout(follow, 150);
  });
  /** The text scrolled: the preview following the view told a moment later (a scroll within what CodeMirror has
   *  drawn is no update of the view). */
  const scrolled = EditorView.domEventObservers({
    scroll() {
      if (!byView()) return;
      // beside the text: the preview moved with it, each frame
      if (scrollsWith()) {
        const top = editor?.view()?.scrollDOM.scrollTop ?? 0;
        // the text's own scroll by the preview (`textFollows`): not sent back
        if (Math.abs(top - textSetTo) <= 1) return;
        textSetTo = -1;
        if (!syncing) syncing = requestAnimationFrame(() => ((syncing = 0), previewFollows()));
        return;
      }
      clearTimeout(following);
      following = setTimeout(follow, 150);
    },
  });

  /** The preview beside the text, following the view: the two scrolled together, place for place (`previewFollows`,
   *  `textFollows`), not block by block. */
  const scrollsWith = () => previewing && !previewTab && follows === "view" && markdown;
  let syncing = 0;
  /** the cursor put by a click in the preview: the preview not moved for it */
  let previewLeads = false;
  /** the text's scroll set by the preview's, not told back */
  let textSetTo = -1;

  /** The places of the text and of the preview that show the same thing, in px from the top of each (text, preview),
   *  in order: the starts of the blocks (the `i`th of the text's, the `i`th of the preview's), the two tops and the
   *  two ends; a pair out of order left out. */
  function anchors(view: EditorView): { text: number[]; shown: number[] } | null {
    const tops = previewPane?.tops();
    const at = previewPane?.scrollState();
    const blocks = shownBlocks(view);
    if (!tops || !at || !blocks) return null;
    const pad = textPad(view);
    const text = [0];
    const shown = [0];
    for (let i = 0; i < Math.min(blocks.length, tops.length); i++) {
      const t = view.lineBlockAt(blocks[i].from).top + pad;
      if (t > text[text.length - 1] && tops[i] > shown[shown.length - 1]) {
        text.push(t);
        shown.push(tops[i]);
      }
    }
    const end = view.scrollDOM.scrollHeight;
    if (end > text[text.length - 1] && at.total > shown[shown.length - 1]) {
      text.push(end);
      shown.push(at.total);
    }
    return { text, shown };
  }
  /** what is above the text's first line in its scroller (px) */
  const textPad = (view: EditorView) => view.documentTop - view.scrollDOM.getBoundingClientRect().top + view.scrollDOM.scrollTop;

  /** `y` on the scale `from`, on the scale `to` (each in order): between the two places around it, as far between. */
  function across(y: number, from: number[], to: number[]): number {
    let i = 1;
    while (i < from.length - 1 && from[i] < y) i++;
    const [a, b] = [from[i - 1], from[i]];
    const k = b > a ? Math.min(1, Math.max(0, (y - a) / (b - a))) : 0;
    return to[i - 1] + k * (to[i] - to[i - 1]);
  }

  /** Where on the screen the two are matched, as a share of the height: the cursor's line where it shows; else the
   *  edge the view is scrolled towards (the bottom going down, the top going up), the place matched moving there as
   *  the view is scrolled, across the whole height in half a screen's scroll, so that it never jumps. `moved`: the
   *  scroll since the last time, as a share of the height (down: more than 0). */
  function matchedAt(view: EditorView, moved = 0): number {
    const height = view.scrollDOM.clientHeight || 1;
    const line = view.lineBlockAt(view.state.selection.main.head);
    const y = (line.top + line.height / 2 + textPad(view) - view.scrollDOM.scrollTop) / height;
    if (y >= 0 && y <= 1) return (matched = y);
    if (moved) {
      const step = Math.abs(moved) * 2;
      matched = moved > 0 ? Math.min(1, matched + step) : Math.max(0, matched - step);
    }
    return (matched = Math.min(1, Math.max(0, matched)));
  }
  /** the place matched last (`matchedAt`), and the tops of the text and the preview then */
  let matched = 0.5;
  let textWas = 0;
  let previewWas = 0;

  /** The preview scrolled to the text's place. */
  function previewFollows() {
    const view = editor?.view();
    const at = previewPane?.scrollState();
    if (!view || !at || !scrollsWith()) return;
    const map = anchors(view);
    if (!map) return;
    const top = view.scrollDOM.scrollTop;
    const share = matchedAt(view, (top - textWas) / (view.scrollDOM.clientHeight || 1));
    textWas = top;
    const y = top + share * view.scrollDOM.clientHeight;
    const to = across(y, map.text, map.shown) - share * at.height;
    previewPane?.scrollToY(to);
    previewWas = Math.max(0, Math.min(to, at.total - at.height));
  }

  /** The text scrolled to the preview's place (scrolled by hand, its top `top`), the cursor left where it is. */
  function textFollows(top: number) {
    const view = editor?.view();
    const at = previewPane?.scrollState();
    if (!view || !at) return;
    const map = anchors(view);
    if (!map) return;
    const share = matchedAt(view, (top - previewWas) / (at.height || 1));
    previewWas = top;
    const y = across(top + share * at.height, map.shown, map.text) - share * view.scrollDOM.clientHeight;
    const to = Math.round(Math.max(0, Math.min(y, view.scrollDOM.scrollHeight - view.scrollDOM.clientHeight)));
    textWas = to;
    if (Math.abs(to - view.scrollDOM.scrollTop) < 1) return;
    textSetTo = to;
    view.scrollDOM.scrollTop = to;
  }

  /** The pane beside a file (the preview, the PDF, or none), kept per file for when it opens again (localStorage: the
   *  pages share it). */
  const paneKey = (file: string) => `pane:${file}`;
  /** whether the pane's side (the preview or the PDF, beside the text or in its tab) was the one worked in last,
   *  kept with the pane: it gets the keys again when the file opens, or the panes change form */
  let paneActive = $state(false);
  const activeKey = (file: string) => `pane-active:${file}`;
  function keepPane() {
    if (!path) return;
    try {
      const pane = previewing || previewTab ? "preview" : pdfBeside ? "pdf" : notesBeside ? "notes" : "";
      if (pane) localStorage.setItem(paneKey(path), pane);
      else localStorage.removeItem(paneKey(path));
      if (pane && paneActive) localStorage.setItem(activeKey(path), "1");
      else localStorage.removeItem(activeKey(path));
    } catch {}
  }
  /** The chapters before and after this text in its document, linked at the top and the end of its preview. */
  type Chapter = { path: string; title: string };
  let chapters = $state<{ previous: Chapter | null; next: Chapter | null }>({ previous: null, next: null });
  $effect(() => {
    const p = path;
    if (!p) return void (chapters = { previous: null, next: null });
    void invoke<{ previous: Chapter | null; next: Chapter | null }>("chapter_neighbours", { path: p }).then((c) => path === p && (chapters = c)).catch(() => {});
  });
  /** A chapter of the preview's links opened, with its preview as this one's is: beside it, or its tab (in front when
   *  the click was there). Its page reads the pane kept for it as it loads; one loaded already is told (`CHAPTER`). */
  const CHAPTER = "chapter-open";
  function openChapter(file: string, fromTab = false, atEnd = false) {
    try {
      // where it opens: its start going down, its end going up
      const place = atEnd ? { anchor: 1e15, head: 1e15, top: -1 } : { anchor: 0, head: 0, top: 0 };
      localStorage.setItem(placeKey(file), JSON.stringify(place));
      localStorage.setItem(paneKey(file), "preview");
      if (inTabs ? fromTab : paneActive) localStorage.setItem(activeKey(file), "1");
      else localStorage.removeItem(activeKey(file));
      localStorage.setItem(CHAPTER, `${file}\n${Date.now()}`);
    } catch {}
    void invoke("open_document", { path: file }).catch((e) => say(String(e)));
  }
  /** This text opened from another chapter's preview while loaded: its preview shown, as that one's was. */
  function chapterOpened() {
    let active = false;
    try {
      active = localStorage.getItem(activeKey(path ?? "")) === "1";
    } catch {}
    restorePlace();
    if (inTabs) {
      if (!previewTab) void openPreviewTab().then(() => !active && bringText());
      return;
    }
    if (!previewing) togglePreview(false);
    if (active) setTimeout(focusPane, 400);
  }
  /** The foot's Panes ▾: what the pane shows (the preview, the PDF: kept for this text), then the three forms of
   *  View ▸ Panes. At the pointer, by the arrow. */
  async function panesMenu() {
    const items = await Promise.all([
      ...(markdown ? [CheckMenuItem.new({ text: "Preview", checked: previewing || !!previewTab, action: () => togglePreview() })] : []),
      ...(path ? [CheckMenuItem.new({ text: "PDF", checked: pdfBeside, action: () => togglePdf() })] : []),
      ...(path ? [CheckMenuItem.new({ text: "Notes", checked: notesBeside, action: () => toggleNotes() })] : []),
      PredefinedMenuItem.new({ item: "Separator" }),
      ...(
        [
          ["side", "Beside the Text"],
          ["tabs", "In Tabs of Their Own"],
          ["auto", "In Tabs on a Narrow Window"],
        ] as const
      ).map(([mode, text]) => CheckMenuItem.new({ text, checked: panesMode === mode, action: () => setPanes(mode) })),
    ]);
    await popupReleased(await Menu.new({ items }));
  }
  /** The side worked in: the pane's or the text's, kept. */
  function setActive(pane: boolean) {
    if (paneActive === pane) return;
    paneActive = pane;
    keepPane();
  }
  /** The keys to the pane's side (the preview, or the PDF beside the text). */
  function focusPane() {
    queueMicrotask(() => (previewing ? previewPane?.focus() : notesBeside ? notesPane?.focus() : sidePdf?.focus()));
  }
  async function restorePane() {
    if (!path) return;
    // a tab behind the one in front: when it first comes to the front (a PDF or a preview made for each tab at the
    // start, all at once, made it slow)
    if (!(await invoke<boolean>("page_in_front").catch(() => true))) {
      const unlisten = await listen<boolean>("tab-shown", (e) => {
        if (!e.payload) return;
        void unlisten();
        void restoreNow();
      });
      return;
    }
    restoreNow();
  }
  function restoreNow() {
    if (!path) return;
    let pane: string | null = null;
    let active = false;
    try {
      pane = localStorage.getItem(paneKey(path));
      active = localStorage.getItem(activeKey(path)) === "1";
    } catch {}
    paneActive = active && !!pane;
    if (inTabs) {
      // in tabs: the pane's tab (made again by the app at the start when it was one: then nothing to do), in front if
      // its side was the one worked in
      if (pane === "preview" && markdown && !previewTab) void openPreviewTab().then(() => !active && bringText());
      else if (pane === "pdf") {
        pdfTab();
        if (!active) setTimeout(bringText, 300);
      }
      return;
    }
    if (pane === "pdf" && !pdfBeside) togglePdf(false);
    else if (pane === "notes" && !notesBeside) toggleNotes(false);
    else if (pane === "preview" && !previewing && markdown) togglePreview(false);
    if (active) setTimeout(focusPane, 400);
  }
  /** This text's tab brought to the front. */
  function bringText() {
    void invoke("bring_tab", { page: getCurrentWebview().label });
  }

  function togglePreview(keep = true) {
    if (!markdown) return;
    if (inTabs) return void (keep && openPreviewTab());
    previewing = !previewing;
    if (previewing) {
      panel = false;
      pdfBeside = false;
      notesBeside = false;
      follow();
      refresh();
    }
    if (keep) keepPane();
  }

  /** View ▸ Show PDF: the PDF beside the text, in the preview's place. */
  /** The panes (View ▸ Panes): the text's preview or PDF beside it, or in tabs of their own (a small screen:
   *  panetabs.rs), or so while the window is narrower than `NARROW`. The same in every tab (the pages' storage, told
   *  to the others). */
  type Panes = "side" | "tabs" | "auto";
  const PANES = "panes";
  /** narrower than this (points, as the page counts them): one pane at a time, in the automatic mode (a laptop's
   *  screen, maximised, is about 1400) */
  const NARROW = 1440;
  let panesMode = $state<Panes>(readPanes());
  let narrow = $state(window.innerWidth < NARROW);
  const inTabs = $derived(panesMode === "tabs" || (panesMode === "auto" && narrow));
  function readPanes(): Panes {
    try {
      const kept = localStorage.getItem(PANES);
      return kept === "tabs" || kept === "one" ? "tabs" : kept === "auto" ? "auto" : "side";
    } catch {
      return "side";
    }
  }
  function setPanes(mode: Panes) {
    panesMode = mode;
    try {
      if (mode === "side") localStorage.removeItem(PANES);
      else localStorage.setItem(PANES, mode);
    } catch {}
  }
  /** the preview's tab (in tabs: panetabs.rs), while it is open */
  let previewTab = $state<string | null>(null);
  /** The preview in its tab, brought forward or made; what pandoc made sent to it. */
  async function openPreviewTab() {
    if (!markdown) return;
    try {
      previewTab = await invoke<string>("preview_tab");
      keepPane();
      follow();
      await refresh();
    } catch (e) {
      say(String(e));
    }
  }
  /** What pandoc made, and the cursor's block, sent to the preview's tab; forgotten when it is gone. */
  async function sendPreview() {
    if (!previewTab) return;
    const there = await invoke<boolean>("relay", { to: previewTab, event: "preview-html", payload: { html: madeHtml, error: said, block, slides: deck, hold: holding } }).catch(() => false);
    // its tab closed: not shown, nor kept as shown
    if (!there) {
      previewTab = null;
      keepPane();
    }
  }
  $effect(() => {
    const now = block;
    if (previewTab) void invoke("relay", { to: previewTab, event: "preview-block", payload: now }).catch(() => {});
  });
  /** The PDF in its tab (in tabs), at `show` when given. */
  function pdfTab(show: Record<string, unknown> | null = null) {
    void invoke("pdf_tab_show", { show }).catch((e) => say(String(e)));
    playBackground();
  }
  /** What the preview's tab tells: it wants what pandoc made, a click on a block, Go to Source, Show PDF. */
  function fromPreviewTab(e: { payload: { kind: string; index?: number; text?: string; word?: string; around?: { before: string[]; after: string[] } } }) {
    const what = e.payload;
    if (what.kind === "want") void (stale ? refresh() : sendPreview()).then(sendOutline);
    // followed only while the text is behind its preview's tab: in front, the text is the one scrolled, and the
    // preview's tab, behind, follows it; its scrolls (some its own, made as it follows, from a page not shown) told
    // back moved the text up to an earlier block, again and again, as it was scrolled down
    else if (what.kind === "scrolled") {
      if (!inFront) followPreviewTab(what.index ?? 0);
    }
    else if (what.kind === "heading") {
      const h = headings.find((x) => x.from === what.index);
      if (h) editor?.goToHeading(h);
    } else if (what.kind === "panes" && what.text) {
      setPanes(what.text as Panes);
      convertPanes();
    }
    else if (what.kind === "shown") {
      setActive(true);
      if (stale) void refresh();
    }
    else if (what.kind === "block") scrollToBlock(what.index ?? 0, true);
    else if (what.kind === "chapter" && what.text) openChapter(what.text, true, what.index === 1);
    else if (what.kind === "link" && what.text) openLink(what.text);
    else if (what.kind === "pdf") void previewToPdf(what.text ?? "", what.word ?? "", what.around ?? { before: [], after: [] });
    else if (what.kind === "source") {
      void invoke("bring_tab", { page: getCurrentWebview().label });
      void previewToSource(what.text ?? "", what.word ?? "", what.around ?? { before: [], after: [] });
    }
  }
  // the panes' form changed (View ▸ Panes, the window narrower or wider): what was shown, shown in the other form;
  // the tab in front now, the others when they come to the front
  let inFront = $state(true);
  let toConvert = false;
  $effect(() => {
    void inTabs;
    if (inFront) convertPanes();
    else toConvert = true;
  });
  function convertPanes() {
    toConvert = false;
    if (inTabs) {
      if (previewing) {
        previewing = false;
        void openPreviewTab().then(() => !paneActive && bringText());
      } else if (pdfBeside) {
        pdfBeside = false;
        pdfTab();
        if (!paneActive) setTimeout(bringText, 300);
      } else if (notesBeside) {
        notesBeside = false;
        notesTab();
        if (!paneActive) setTimeout(bringText, 300);
      }
    } else if (previewTab) {
      // the preview's tab closed, the preview beside the text instead; the keys where they were
      const tab = previewTab;
      previewTab = null;
      bringText();
      void invoke("close_tab", { label: tab });
      if (!previewing && markdown) togglePreview(false);
      if (paneActive) setTimeout(focusPane, 400);
    }
  }
  $effect(() => {
    const changed = (e: StorageEvent) => {
      if (e.key === PANES) panesMode = readPanes();
      else if (e.key === CHAPTER && path && e.newValue?.split("\n")[0] === path) chapterOpened();
    };
    const resized = () => (narrow = window.innerWidth < NARROW);
    window.addEventListener("storage", changed);
    window.addEventListener("resize", resized);
    return () => {
      window.removeEventListener("storage", changed);
      window.removeEventListener("resize", resized);
    };
  });

  function togglePdf(keep = true) {
    if (inTabs) {
      if (keep) pdfTab();
      return;
    }
    if (!path) return say("Save the document first, to show its PDF");
    pdfBeside = !pdfBeside;
    if (pdfBeside) [previewing, panel, notesBeside] = [false, false, false];
    if (pdfBeside) playBackground();
    if (keep) keepPane();
  }
  /** View ▸ Show Notes (⌥⌘N): the project's notes beside the text, in the preview's place; in tabs, their tab (from
   *  it, back to the text it was shown from), as Show PDF does. */
  function toggleNotes(keep = true) {
    if (inTabs) {
      if (keep) notesTab();
      return;
    }
    if (!path) return say("Save the document first: the notes are the project's");
    if (notesBeside) return putNotes(false, keep);
    // not beside themselves: the notes' own text is not shown twice
    const of = path;
    void invoke<{ path: string }>("project_notes")
      .then((notes) => {
        if (of !== path) return;
        if (notes.path === path) return void (keep && say("This text is the project's notes"));
        putNotes(true, keep);
      })
      .catch((e) => say(String(e)));
  }
  function putNotes(shown: boolean, keep: boolean) {
    notesBeside = shown;
    if (notesBeside) [previewing, pdfBeside, panel] = [false, false, false];
    if (keep) keepPane();
    if (notesBeside && keep) setTimeout(focusPane, 100);
    else if (!notesBeside) editor?.focus();
  }
  /** The notes in their tab: this text's tab when it is the notes (then back to the text it was shown from). */
  async function notesTab() {
    try {
      if (path && (await invoke<{ path: string }>("project_notes")).path === path) return void (await invoke("tab_back"));
      await invoke("notes_tab_show");
    } catch (e) {
      say(String(e));
    }
  }
  /** Add Note Here (⌥⇧⌘N): a line started at the end of the notes, with the date and a link to the cursor's line,
   *  the notes shown with the cursor after it. */
  async function noteHere() {
    const view = editor?.view();
    if (!view || !path) return say("Save the document first: the notes are the project's");
    const d = new Date();
    const date = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    try {
      const { from, to, head } = view.state.selection.main;
      // the words selected, quoted in the note and looked for when its link is followed
      const quote = view.state.sliceDoc(from, to).replace(/\s+/g, " ").trim() || null;
      const notes = await invoke<{ path: string }>("note_here", { date, place: { line: view.state.doc.lineAt(from === to ? head : from).number, quote } });
      if (notes.path === path) return void takeNotesLines();
      if (inTabs) return void (await invoke("notes_tab_show"));
      if (notesBeside) void notesPane?.takeLines();
      // the pane takes them as it opens
      else toggleNotes();
    } catch (e) {
      say(String(e));
    }
  }
  /** A link of this text followed (⌘-click on a link to a place, its tooltip's Follow, a click on a link in its
   *  preview): a web address in the browser; a file, from this text's folder, opened (at its line, `#L35`, or its
   *  page, `#page=12`), at the words of its title near there when it has one. */
  function openLink(target: string, title: string | null = null) {
    // a place of this text (`[see](#sampling)`): its heading, the cursor put there
    if (target.startsWith("#")) return goToAnchor(decodeURIComponent(target.slice(1)));
    if (!path && !isAddress(target)) return say("Save the document first: its links are from its folder");
    followLink(path ?? "", { target, title }, say);
  }

  /** The heading of the text whose identifier is `id`: its own (`{#id}`), else the one pandoc makes of its title
   *  (lower case, the marks and punctuation but `_ - .` left out, spaces as hyphens, from its first letter). */
  function goToAnchor(id: string) {
    const view = editor?.view();
    if (!view) return;
    const auto = (title: string) =>
      title
        .replace(/[*_`~]|\[[^\]]*\]\([^)]*\)/g, (m) => (m.startsWith("[") ? m.slice(1, m.indexOf("]")) : ""))
        .toLowerCase()
        .replace(/[^\p{L}\p{N}_\-.\s]/gu, "")
        .trim()
        .replace(/\s+/g, "-")
        .replace(/^[^\p{L}]+/u, "");
    const { doc } = view.state;
    for (let n = 1; n <= doc.lines; n++) {
      const line = doc.line(n);
      const m = /^#{1,6}\s+(.*?)\s*(?:\{([^}]*)\})?\s*#*\s*$/.exec(line.text);
      if (!m) continue;
      const own = m[2]?.match(/(?:^|\s)#([^\s}]+)/)?.[1];
      if (own === id || (!own && auto(m[1]) === id)) {
        view.dispatch({ selection: { anchor: line.from }, effects: EditorView.scrollIntoView(line.from, { y: "start", yMargin: TOP_MARGIN }) });
        view.focus();
        return;
      }
    }
    say(`No heading #${id} in this text`);
  }

  /** The lines Add Note Here started in this text, when it is the notes, put at its end. */
  async function takeNotesLines() {
    const view = editor?.view();
    if (!view || !path) return;
    appendLines(view, await invoke<string[]>("take_notes_line", { path }).catch(() => []));
  }

  /** The PDF shown: what was chosen to run in the background of the project (paused since the start) started, so
   *  that the PDF keeps up with the text. */
  function playBackground() {
    void invoke("background_play", { play: true })
      .then(() => emit("profiles-changed"))
      .catch(() => {});
  }

  let previewPane = $state<Preview>();

  /** ⌃-click in the text, or Show in … of its menu: where the cursor is, shown in the pane beside it: the preview's
   *  block when the preview is shown, else in the PDF (shown first when it is not). */
  function syncHere() {
    // a link followed (a plain click only puts the cursor in it, to edit it)
    const view = editor?.view();
    const link = view && linkOf(view);
    if (link) return openLink(link.target, link.title);
    if ((previewing || previewTab) && markdown) void showInPreview();
    else void showInPdf();
  }

  /** Show in Preview: the preview shown (in place of the PDF), scrolled to the cursor's block, which flashes. */
  async function showInPreview() {
    if (!markdown) return;
    const at = cursorWord();
    if (inTabs) {
      await openPreviewTab();
      void invoke("relay", { to: previewTab, event: "preview-flash", payload: at }).catch(() => {});
      return;
    }
    if (!previewing) {
      togglePreview();
      // its HTML made first
      await new Promise((r) => setTimeout(r, 600));
    }
    follow();
    queueMicrotask(() => previewPane?.flash(at));
  }

  /** The word at the text's cursor, and the three words before and after it, for the preview to find it (`flash`). */
  function cursorWord(): { word: string; before: string[]; after: string[] } | null {
    const view = editor?.view();
    if (!view) return null;
    const { state } = view;
    const head = state.selection.main.head;
    const range = state.wordAt(head) ?? (head > 0 ? state.wordAt(head - 1) : null);
    if (!range) return null;
    const words = (t: string) => t.match(/[\p{L}\p{N}]+/gu) ?? [];
    return {
      word: state.sliceDoc(range.from, range.to),
      before: words(state.sliceDoc(Math.max(0, range.from - 80), range.from)).slice(-3),
      after: words(state.sliceDoc(range.to, range.to + 80)).slice(0, 3),
    };
  }

  /** What Read Aloud reads in the text: the selection, else the paragraph of the cursor (between empty lines). */
  function spokenHere(): string {
    const view = editor?.view();
    if (!view) return "";
    const { doc, selection } = view.state;
    const { from, to } = selection.main;
    if (from !== to) return spokenOf(doc.sliceString(from, to));
    let [first, last] = [doc.lineAt(from).number, doc.lineAt(from).number];
    while (first > 1 && doc.line(first - 1).text.trim()) first--;
    while (last < doc.lines && doc.line(last + 1).text.trim()) last++;
    return spokenOf(doc.sliceString(doc.line(first).from, doc.line(last).to));
  }

  /** Edit ▸ Read Aloud (⌃⌥A; ⌥Esc on macOS): the selection or the paragraph read, or the reading going on stopped. */
  async function readOrStop() {
    if (await invoke<boolean>("reading").catch(() => false)) return void invoke("stop_reading");
    void invoke("read_aloud", { text: spokenHere() }).catch(() => {});
  }

  /** A right-click in the text: Show in Preview or in PDF, the edits of the selection, Read Aloud (when set). */
  async function editorMenu(e: MouseEvent) {
    // where ⌘-click shows the place: the preview when it is beside the text or in its tab, else the PDF (as syncHere)
    const where = (previewing || previewTab) && markdown ? "Preview" : "PDF";
    const reading = await readAloudItems(spokenHere(), editor?.view()?.state.selection.main.empty ? "Read Aloud Paragraph" : "Read Aloud");
    const click = keys(" (⌘-click)");
    const items = await Promise.all([
      // the pane shown says what ⌘-click does
      ...(markdown ? [MenuItem.new({ text: `Show in Preview${where === "Preview" ? click : ""}`, action: () => void showInPreview() })] : []),
      MenuItem.new({ text: `Show in PDF${where === "PDF" ? click : ""}`, enabled: !!path, action: () => void showInPdf() }),
      // a line in the project's notes, linked here (Edit ▸ Add Note Here)
      MenuItem.new({ text: "Add Note Here", enabled: !!path, action: () => void noteHere() }),
      PredefinedMenuItem.new({ item: "Separator" }),
      PredefinedMenuItem.new({ item: "Cut" }),
      PredefinedMenuItem.new({ item: "Copy" }),
      PredefinedMenuItem.new({ item: "Paste" }),
      PredefinedMenuItem.new({ item: "SelectAll" }),
      ...reading,
      // macOS: the system's Services, as its own menu had them (Look Up and Speech are not open to apps' menus)
      ...(mac ? [PredefinedMenuItem.new({ item: "Separator" }), PredefinedMenuItem.new({ item: "Services" })] : []),
    ]);
    await popupReleased(await Menu.new({ items }), new LogicalPosition(e.clientX, e.clientY));
  }

  /** ⌃-click in the preview: the words of its block looked for in the text, the word clicked marked there. */
  /** A heading of the preview clicked (`text`: its number and title, "3.4 Sampling"): the word clicked in the text's
   *  heading of that title (`## Sampling {#sampling}`), the first such; null when no heading has it. The words of a
   *  heading are often in other lines too, which the search by words would find first. */
  function headingPlace(text: string, word: string): [number, number] | null {
    const plain = (t: string) => t.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, " ").trim();
    const title = plain(text).replace(/^(?:\d+ )+/, "");
    if (!title) return null;
    let at = 0;
    for (const line of current().split("\n")) {
      const m = /^#{1,6}[ \t]+/.exec(line);
      if (m && plain(headingTitle(line)) === title) {
        const i = word ? line.indexOf(word, m[0].length) : -1;
        return i >= 0 ? [at + i, at + i + word.length] : [at + m[0].length, at + line.length];
      }
      at += line.length + 1;
    }
    return null;
  }

  async function previewToSource(text: string, word: string, around: { before: string[]; after: string[] }, share?: number) {
    const place = headingPlace(text, word) ?? (await invoke<[number, number] | null>("place_in_text", { text: current(), query: text, word, around }).catch(() => null));
    // a plain click in the preview beside (`share`: its height there): the word put at that height in the text, the
    // preview left where it is (the pane clicked leads)
    if (place && share != null) {
      previewLeads = true;
      editor?.markFound(place[0], place[1], "none");
      previewLeads = false;
      const view = editor?.view();
      if (!view) return;
      const line = view.lineBlockAt(view.state.selection.main.head);
      const y = line.top + line.height / 2 + textPad(view) - share * view.scrollDOM.clientHeight;
      const to = Math.round(Math.max(0, Math.min(y, view.scrollDOM.scrollHeight - view.scrollDOM.clientHeight)));
      textSetTo = to;
      view.scrollDOM.scrollTop = to;
    } else if (place) editor?.markFound(place[0], place[1]);
    else say("Not found in the text");
  }

  // View ▸ Show Preview and Show PDF say Hide while shown: told as they change, and as the window comes to the front
  $effect(() => {
    const shown = { preview: previewing && markdown, pdf: pdfBeside, notes: notesBeside, panes: panesMode };
    const tell = () => invoke("view_shown", shown).catch(() => {});
    tell();
    window.addEventListener("focus", tell);
    return () => window.removeEventListener("focus", tell);
  });

  /** Show in PDF: the place of the cursor in the PDF beside the text (shown first if it is not): exactly from the
   *  map the build left beside the PDF, else by the words around the cursor, the longest phrase of them first. */
  async function showInPdf() {
    try {
      await showInPdfNow();
    } catch (e) {
      say(`Show in PDF: ${e}`);
      sidePdf?.tell(`Show in PDF: ${e}`);
    }
  }

  async function showInPdfNow() {
    const view = editor?.view();
    if (!view || !path) return;
    if (!pdfBeside && !inTabs) {
      togglePdf();
      // the pane and its PDF read first
      await new Promise((r) => setTimeout(r, 800));
    }
    // the file's text, which the PDF is built from (without the user's suggestions held in the editor's)
    const sel = editor?.fileSelection();
    if (!sel) return;
    const state = EditorState.create({ doc: editor?.fileText() ?? "" });
    const { from, to, head } = sel;
    const line = state.doc.lineAt(head);
    // exactly, from the map the build left beside the PDF; else by the words around the cursor
    // the word selected, else the word at the cursor
    const selected = state.sliceDoc(from, to).trim();
    const range = state.wordAt(head);
    const word = selected && !/\s/.test(selected) ? selected : range ? state.sliceDoc(range.from, range.to) : "";
    const along = line.length ? (head - line.from) / line.length : 0;
    // the words around it, which pick its place among the word's places in the PDF
    const words = (t: string) => plainOf(t).toLowerCase().split(/[^\p{L}\p{N}]+/u).filter((w) => w.length > 1);
    const before = words(line.text.slice(0, Math.min(from, head) - line.from)).slice(-6);
    const after = words(line.text.slice(Math.max(to, head) - line.from)).slice(0, 6);
    if (inTabs) {
      // the PDF's tab shows it, from the build's map, else by these phrases of the line
      return pdfTab({ source: path, line: line.number, along, word, before, after, phrases: phrasesAt(line.text, head - line.from) });
    }
    const page = await sidePdf?.showSource(path, line.number, word, along, before, after);
    if (page) return say(`Shown in the PDF: page ${page}`);
    for (const phrase of phrasesAt(line.text, head - line.from)) {
      if (await sidePdf?.find(phrase)) {
        sidePdf?.tell(`found by its words: “${phrase}”`);
        return say("Found in the PDF by its words (no map from the build beside it)");
      }
    }
    sidePdf?.tell("not found");
    say(sidePdf?.showing() ? "Not found in the PDF" : "Choose the PDF to show beside the text");
  }

  /** ⌘-click in the PDF beside the text: its source there (this text, or another file in its tab). */
  async function toSource(pdf: string, { line, at, word, before, after }: Spot) {
    const found = await invoke<boolean>("open_source_at", { pdf, text: line, at, word, around: { before, after } }).catch(() => false);
    if (!found) say("Not found in the project's sources");
  }

  /** Show in PDF from the preview: the place clicked found in the text (as Go to Source does), then shown in the PDF
   *  from there (as Show in PDF from the text does: the build's map, else the words). */
  async function previewToPdf(text: string, word: string, around: { before: string[]; after: string[] }) {
    const place = await invoke<[number, number] | null>("place_in_text", { text: current(), query: text, word, around }).catch(() => null);
    if (place) editor?.markFound(place[0], place[1]);
    else say("Not found in the text: the PDF at the cursor");
    await showInPdf();
  }

  /** The split dragged: the width of the preview, kept for the window. */
  function drag(e: PointerEvent) {
    const bar = e.currentTarget as HTMLElement;
    bar.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => {
      const total = panes?.clientWidth ?? 0;
      if (!total) return;
      const px = Math.min(Math.max(panes!.getBoundingClientRect().right - m.clientX, 240), total - 240);
      width = Math.round((px / total) * 1000) / 1000;
    };
    const stop = () => {
      bar.removeEventListener("pointermove", move);
      bar.removeEventListener("pointerup", stop);
      try {
        localStorage.setItem(widthKey, String(width));
      } catch {}
    };
    bar.addEventListener("pointermove", move);
    bar.addEventListener("pointerup", stop);
  }

  async function save() {
    // the notes beside the text, when they have the keys
    if (notesBeside && notesPane?.hasFocus()) return notesPane.flush();
    if (path) return editor?.flush();
    try {
      problem = "";
      await invoke("save_untitled", { text: typed });
    } catch (e) {
      problem = String(e);
    }
  }

  /** The text as typed: the file's (without the user's suggestions held in the editor's). */
  const current = () => editor?.fileText() ?? typed;

  async function printThis() {
    try {
      if (path && !/\.(md|markdown|qmd)$/i.test(path)) return await printText(current());
      const made = await invoke<{ html: string; error: string | null }>("preview", { text: current() });
      if (made.error && !made.html) throw made.error;
      await printHtml(await withImages(made.html));
    } catch (e) {
      if (String(e) !== "superseded") say(`Print: ${e}`);
    }
  }

  const search = (query: string, limit: number) => invoke<Found>("references", { query, limit, text: current() });
  const closest = (selected: string, limit: number) => invoke<Found>("closest_references", { selected, limit, text: current() });
  const sources = () => invoke<string[]>("reference_sources", { text: current() });
  const leftOut = () => invoke<string[]>("references_left_out", { text: current() });

  /** The completion of citations as typed (`[@`, `@`, `\cite{`): the references matching what is typed, those of the
   *  document's own bibliography marked as such, a key in both once; a key taken is added to the bibliography. */
  const completion: Completion = {
    // the backend ranks them: the document's own entries, then the keys that start so, then other matches
    async citations(prefix) {
      const found = await invoke<{ item: Item; in_bib: boolean }[]>("cite_options", { prefix, limit: 30, text: current() });
      return found.map(({ item, in_bib }) => ({ key: item.key, label: citation(item), detail: item.title, inBib: in_bib }));
    },
    oncite: (key) => void add(key),
  };

  /** The tooltips over the text: a formula rendered (pandoc's MathML), a citation key's reference, an image's thumbnail. */
  const hover: HoverSources = {
    math: (tex, display) => invoke<string>("render_math", { tex, display }),
    async citation(key) {
      const item = await invoke<Item | null>("reference_of", { key, text: current() });
      if (!item) return null;
      const detail = [item.title, item.container ?? item.server].filter(Boolean).join(". ");
      return { label: citation(item), detail };
    },
    // none in a tooltip while the figures are in the text
    image: (path) => (inlineFigures ? Promise.resolve(null) : figureImage(path)),
    link: (target, title) => openLink(target, title),
  };

  /** The prose checked by the system's spell checker (the app's; the editor draws the misses), when Settings ▸ Editor ▸ Check spelling is on. */
  const speller: Spelling = {
    check: (texts, language) => invoke("check_spelling", { texts, language }),
    guesses: (word, language) => invoke("spelling_guesses", { word, language }),
    learn: (word) => invoke("learn_word", { word }),
    ignore: (word) => invoke("ignore_word", { word }),
  };

  /** The keys underlined: the citations neither the document's bibliography nor the library has (labels the editor sees itself). */
  const diagnostics: Diagnostics = {
    missingKeys: async (keys) => new Set(await invoke<string[]>("missing_keys", { keys, text: current() })),
    labels: (text) => invoke<string[]>("document_labels", { text }),
  };
  // the references changed (a .bib was edited, a key added): the keys are asked again
  $effect(() => {
    version;
    untrack(() => editor?.recheckKeys());
  });

  function say(what: string) {
    note = what;
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => (note = ""), 4000);
  }

  const nameOf = (file: string) => file.split("/").pop() ?? file;

  /** The key cited in the document's bibliography; the front matter that names it replaces the text, the cursor kept. */
  async function add(key: string): Promise<boolean> {
    try {
      problem = "";
      const cited = await invoke<{ bib: string; added: boolean; markdown: string | null }>("cite_key", { key, text: current() });
      const view = editor?.view();
      if (cited.markdown !== null && view) replaceText(view, cited.markdown);
      if (cited.markdown !== null) say(`${nameOf(cited.bib)}${cited.added ? " created" : ""} and named in the ${markdown ? "front matter" : "document"}`);
      else if (cited.added) say(`Added ${key} to ${nameOf(cited.bib)}`);
      return true;
    } catch (e) {
      problem = String(e);
      return false;
    }
  }

  /** What the list puts in at the cursor; a citation key in it (`[@key]`, `\cite{key}`) is added to the bibliography. */
  function inserted(text: string) {
    const view = editor?.view();
    if (!view) return;
    listing = false;
    insertSymbol(view, text);
    editor?.focus();
    const key = /^\[@([^\]\s]+)\]$/.exec(text)?.[1] ?? /^\\cite\{([^}\s,]+)\}$/.exec(text)?.[1];
    if (key) add(key);
  }

  function openPdf(file: string) {
    listing = false;
    editor?.focus();
    openPath(file).catch((e) => (problem = String(e)));
  }

  function closeList() {
    listing = false;
    editor?.focus();
  }

  /** The sheet of Check Citations…, made or made again. */
  async function check() {
    try {
      checking = { check: await invoke<Check>("bib_check", { text: current() }) };
    } catch (e) {
      checking = { error: String(e) };
    }
  }

  async function addMissing(key: string) {
    if (await add(key)) await check();
  }

  function closeCheck() {
    checking = null;
    editor?.focus();
  }

  function togglePanel() {
    panel = !panel;
    if (panel) [previewing, pdfBeside, notesBeside] = [false, false, false];
  }

  /** A choice of the Review menu. */
  function reviewMenu(what: string) {
    if (!reviewTools) return;
    if (what === "suggest") session.toggleMode();
    else if (what === "panel") togglePanel();
    else if (what === "comment") comment();
    else if (what === "accept-here" || what === "reject-here") reviewer.decideHere(what === "accept-here");
    else if (what === "accept-all" || what === "reject-all") void reviewer.decideAll(what === "accept-all");
    else if (what === "next" || what === "previous") reviewer.step(what === "next");
    else if (what.startsWith("view-")) {
      if (reviewer.setView) reviewer.setView(what.slice(5) as ReviewView);
      else say("Accepted and Original show the review's notes; the marks in the text are shown as they are");
    } else if (what === "cleanup") {
      if (reviewer.cleanUp) void reviewer.cleanUp();
      else say("Clean Up Review tidies the review's notes; the marks in the text are the text's own");
    }
  }

  /** Add Comment…: the box beside the end of the selection (with none, the word at the cursor). */
  function comment() {
    const view = editor?.view();
    if (!view) return;
    const why = reviewer.cannotComment();
    if (why) return say(why);
    // no selection: the word at the cursor (or the one just before it), selected, for the comment to be on
    if (view.state.selection.main.empty) {
      const head = view.state.selection.main.head;
      const word = view.state.wordAt(head) ?? (head > 0 ? view.state.wordAt(head - 1) : null);
      if (!word) return say("Put the cursor on a word, or select the text to comment on");
      view.dispatch({ selection: { anchor: word.from, head: word.to } });
    }
    const { from, to } = view.state.selection.main;
    const at = view.coordsAtPos(to) ?? view.coordsAtPos(from);
    // the comment is on the file's text
    const file = editor?.fileSelection();
    if (!file || file.from === file.to) return say("Select text of the file to comment on, not only a suggestion's");
    commenting = { from: file.from, to: file.to, x: at?.left ?? 40, y: (at?.bottom ?? 40) + 4 };
  }

  async function post(body: string) {
    const c = commenting;
    commenting = null;
    editor?.focus();
    if (c) await reviewer.comment(c.from, c.to, body);
  }

  function edit(what: string) {
    if (!editor) return;
    if (what === "check") check();
    else if (what === "references") listing = true;
    else if (what === "symbols") editor.list();
    // Go to Line as Sublime's: Go to File's field with `:` typed
    else if (what === "go-to-line") goingToFile = ":";
    else if (what === "select-next" || what === "toggle-comment") {
      const view = editor.view();
      if (!view) return;
      // the editor's own commands (CodeMirror's): the next place of the selection added, a comment of the text's
      // language (<!-- --> in Markdown, % in LaTeX)
      ({ "select-next": selectNextOccurrence, "toggle-comment": toggleComment })[what](view);
      view.focus();
    } else if (what === "read-aloud") void readOrStop();
    else (what === "redo" ? editor.redo : editor.undo)();
  }

  /** Edit ▸ Find: in the text (the editor's bar), or in the project (the sidebar's search). */
  function findCommand(what: string) {
    if (what === "find-project") {
      // a folder of notes: the search of its notes, not of all its files
      if (notes) return void (notesShown = true);
      return frame?.findInProject();
    }
    // the PDF beside the text in front: its own find (it cannot be replaced in)
    if (pdfFront && pdfBeside && sidePdf && what !== "find-replace") {
      if (what === "find") return sidePdf.focusFind();
      if (what === "find-next" || what === "find-previous") return void sidePdf.findAgain(what === "find-previous");
      if (what === "find-selection") return sidePdf.findSelection();
    }
    editor?.find(what === "find-replace" ? "replace" : (what.replace(/^find-?/, "") || "find") as FindCommand);
  }

  /** Whether the PDF beside the text had the keys last (a click in it, its find field), rather than the text: Find,
   *  Find Next and Find Previous are then its own. */
  let pdfFront = $state(false);
  $effect(() => {
    const focused = (e: FocusEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest?.(".side-pdf")) pdfFront = true;
      else if (target?.closest?.(".editor, .toolbar")) pdfFront = false;
    };
    // F3 and ⇧F3 in the PDF, as Linux and Windows have them beside the menu's ⌘G and ⇧⌘G (the text's search has them)
    const f3 = (e: KeyboardEvent) => {
      if (e.key !== "F3" || e.ctrlKey || e.metaKey || e.altKey || !pdfFront) return;
      e.preventDefault();
      findCommand(e.shiftKey ? "find-previous" : "find-next");
    };
    document.addEventListener("focusin", focused);
    document.addEventListener("keydown", f3, true);
    return () => {
      document.removeEventListener("focusin", focused);
      document.removeEventListener("keydown", f3, true);
    };
  });

  /** The keys to the sheet as it opens, so Esc reaches it. */
  const grab = (node: HTMLElement) => node.focus();

  // the review begins again for each file, and the editor is told its items and the mode
  $effect(() => {
    if (path !== undefined) untrack(() => session.start(!!path));
  });
  $effect(() => editor?.setReview(session.items));
  $effect(() => editor?.setMode(session.mode));
  $effect(() => editor?.setView(session.view));
  // a document to review opens suggesting, once (the user may switch to editing)
  let suggested = "";
  $effect(() => {
    const key = reviewing && session.me ? `${path}` : "";
    if (key && key !== suggested) {
      suggested = key;
      untrack(() => session.mode !== "suggest" && session.toggleMode());
    }
  });

  // The settings (the Settings window): the font and the editor's prefs, the symbols typed, the user's colour in the
  // review (and who the user is, if that changed), whether the preview follows the cursor.
  let prefs = $state<EditorPrefs>(PREFS);
  let symbols = $state<[string, string][]>([]);
  let colour = $state<number | null>(null);
  let follows = $state<"cursor" | "view">("cursor");
  /** the suggestions in the text marked, accepted or rejected in the preview (as last told) */
  let changes = "";
  /** the system's spelling on the prose (Settings ▸ Editor) */
  let spelling = $state(true);
  /** the file written as it is typed; off: only when saved, a draft kept meanwhile (Settings ▸ Editor) */
  let autosave = $state(false);
  /** light, dark or as the system is (Settings, the toolbar) */
  let appearance = $state<Appearance>("system");
  /** the figures in the text rather than in tooltips (Settings ▸ Editor, View) */
  let inlineFigures = $state(false);
  /** Live Preview of a Markdown text draws the preview's HTML in the editor (editor/rendered.ts), on with its figures */
  const rendering = $derived(inlineFigures && markdown);
  /** Live Preview's blocks were given to the editor since it was switched on */
  let firstGiven = false;
  $effect(() => {
    firstGiven = false;
    if (rendering) void refresh();
  });
  let who = "";
  /** how often the colours were set: the text and the lists are drawn again with them */
  let coloured = $state(0);

  function apply(s: Settings) {
    prefs = applyEditor(s);
    spelling = s.spelling;
    autosave = s.autosave;
    appearance = s.appearance;
    inlineFigures = s.inline_figures;
    symbols = s.symbols;
    colour = s.review_colour;
    initials = s.review_initials;
    follows = s.preview_follows;
    // the suggestions shown otherwise: the preview made again
    if (changes && changes !== s.preview_changes) void refresh();
    changes = s.preview_changes;
    const now = `${s.review_name}\n${s.review_email}`;
    if (who && who !== now) session.identity();
    who = now;
    follow();
  }

  const userColour = $derived.by(() => {
    void coloured;
    return colorOf(session.me?.slug ?? "");
  });

  /** the people's colours with the user's own as the settings have it (their file's header follows a moment later) */
  function withOwn(m: Record<string, number>): Record<string, number | null> {
    const slug = session.me?.slug;
    return slug && colour ? { ...m, [slug]: colour } : m;
  }

  $effect(() => {
    void colour;
    untrack(() => {
      setColours(withOwn(session.colours));
      coloured++;
      session.reload();
    });
  });

  /** the text read the first time, for the tab to be shown (`ready`) */
  const textIn = part();

  /** whether the file in the editor is as it is typed, and whether the backend was told it is not (the star of the
   *  tab and window) */
  let status = $state<Status>("saved");
  let modified = false;
  $effect(() => {
    const now = !!path && status === "editing";
    if (now !== modified) invoke("set_modified", { modified: (modified = now) });
  });

  /** The file read, with the draft of it typed and not saved, if any. */
  async function readFile(file: string): Promise<FileRead> {
    const [text, draft, history] = await Promise.all([
      invoke<string>("read_text", { path: file }),
      invoke<FileRead["draft"]>("draft_read", { path: file }).catch(() => null),
      invoke<FileRead["history"]>("history_read", { path: file }).catch(() => null),
    ]);
    return { path: file, text, draft, history };
  }

  /** The undo history kept as it changes (undo.rs), for the file to undo what was done after a reload. */
  const undoKept = {
    write: (p: string, text: string, history: unknown) => invoke<void>("history_write", { path: p, text, history }),
  };

  const drafts = {
    write: (p: string, text: string, base: string) => invoke<void>("draft_write", { path: p, text, base }),
    drop: (p: string) => invoke<void>("draft_drop", { path: p }),
  };

  /** Close ▸ Save: the file written, then its tab closed (unless the writing failed, which the editor says). */
  async function saveAndClose() {
    await editor?.flush();
    if (status !== "saved") return;
    await invoke("set_modified", { modified: (modified = false) });
    await invoke("close_tab", { label: getCurrentWebview().label });
  }

  /** Started to be measured (`PW_MEASURE`): letters typed in the middle of the text, as fast as a fast typist, with
   *  the side asked shown; the log tells each step that held the page (`held.ts`). */
  /** The notes typed in beside this text while their tab is open too (`PW_MEASURE=notes`): the notes' tab says its
   *  text and whether it is shown as saved each time that changes, this page what the pane shows. */
  /** The wheel, down to the end in steps: each time the view is thrown back said, with the sizes then. */
  async function wheelDown(pv: EditorView, sleep: (ms: number) => Promise<unknown>, note: (what: string) => Promise<unknown>) {
    const sizes = () => `height ${pv.scrollDOM.scrollHeight}, width ${pv.scrollDOM.clientWidth}x${pv.scrollDOM.clientHeight}, content ${Math.round(pv.contentDOM.getBoundingClientRect().width)}, viewport ${pv.viewport.from}-${pv.viewport.to}`;
    await note(`the wheel from the top: ${sizes()}`);
    for (let i = 0; i < 60; i++) {
      pv.dom.dispatchEvent(new WheelEvent("wheel", { bubbles: true, deltaY: 120 }));
      const [before, was] = [pv.scrollDOM.scrollTop, sizes()];
      pv.scrollDOM.scrollTop = before + 120;
      await sleep(40);
      if (pv.scrollDOM.scrollTop < before - 2) await note(`the wheel: JUMPED BACK from ${Math.round(before)} to ${Math.round(pv.scrollDOM.scrollTop)}; before ${was}; now ${sizes()}`);
    }
  }
  async function measureNotes(sleep: (ms: number) => Promise<unknown>, note: (what: string) => Promise<unknown>) {
    const notes = await invoke<{ path: string }>("project_notes");
    const drawn = (v?: EditorView) => { const c = v?.dom.querySelector(".cm-cursor"); return c ? `${getComputedStyle(c).display} ${getComputedStyle(c).opacity}${v?.hasFocus ? " keys" : ""}` : "none"; };
    const said = () => `${status}, ${current().length} chars, cursor ${editor?.view()?.state.selection.main.head} drawn ${drawn(editor?.view())}`;
    if (notes.path === path) {
      // the notes' tab: what it shows, as it changes
      let last = "";
      setInterval(() => void (said() !== last && note(`notes tab: ${(last = said())}`)), 200);
      return;
    }
    toggleNotes();
    await sleep(2500);
    await invoke("open_document", { path: notes.path });
    await sleep(4000);
    const pane = () => `pane: ${notesPane?.unsaved() ? "editing" : "saved"}, ${notesPane?.view()?.state.doc.length} chars, cursor ${notesPane?.view()?.state.selection.main.head} drawn ${drawn(notesPane?.view())}`;
    const type = (text: string) => {
      const v = notesPane?.view();
      if (v) v.dispatch({ changes: { from: 0, insert: text }, selection: { anchor: text.length }, userEvent: "input.type" });
    };
    await note(`start, ${pane()}`);
    type("abc ");
    await sleep(1500);
    await note(`typed in the pane, ${pane()}`);
    type("de ");
    await sleep(100);
    await notesPane?.flush();
    await sleep(1500);
    await note(`typed and saved at once in the pane, ${pane()}`);
    type("xyz ");
    await sleep(1500);
    const v = notesPane?.view();
    v?.dispatch({ changes: { from: 0, to: 4 }, userEvent: "delete" });
    await sleep(1500);
    await note(`typed and typed back in the pane, ${pane()}`);
    type("last ");
    await sleep(1500);
    await note(`typed again in the pane, ${pane()}`);
    // to the end of the notes, as the user goes there (a key, then the cursor and the view at the end): where the
    // pane is from then on
    const pv = notesPane?.view();
    if (!pv) return;
    const where = () => `scroll ${Math.round(pv.scrollDOM.scrollTop)} of ${pv.scrollDOM.scrollHeight - pv.scrollDOM.clientHeight}, cursor ${pv.state.selection.main.head} of ${pv.state.doc.length}`;
    await note(`before the end, ${where()}`);
    // this text's tab in front again: the pane in view, as when the user reads the notes beside the text
    bringText();
    await sleep(1500);
    const steps: [string, () => void][] = [
      ["a key and the cursor at the end", () => pv.dispatch({ selection: { anchor: pv.state.doc.length }, scrollIntoView: true, userEvent: "select" })],
      ["typing at the end", () => pv.dispatch({ changes: { from: pv.state.doc.length, insert: "\n- typed at the end" }, selection: { anchor: pv.state.doc.length + 19 }, scrollIntoView: true, userEvent: "input.type" })],
    ];
    const watch = async (step: string, ms: number) => {
      let [last, top] = ["", pv.scrollDOM.scrollTop];
      for (let i = 0; i < ms / 50; i++) {
        await sleep(50);
        if (pv.scrollDOM.scrollTop < top - 2) await note(`${step}: JUMPED BACK from ${Math.round(top)} to ${Math.round(pv.scrollDOM.scrollTop)}`);
        top = pv.scrollDOM.scrollTop;
        if (i % 10 === 9 && where() !== last) await note(`${step}, after ${(i + 1) * 50} ms: ${(last = where())}`);
      }
    };
    // the wheel, down to the end in steps, from the top
    pv.dispatch({ selection: { anchor: 0 }, scrollIntoView: true });
    await sleep(2500);
    await wheelDown(pv, sleep, note);
    await watch("the wheel to the end", 3000);
    for (const [step, act] of steps) {
      pv.dom.dispatchEvent(new KeyboardEvent("keydown", { bubbles: true, key: "End", ctrlKey: true }));
      act();
      await watch(step, 3000);
    }
    await note("done");
  }

  async function measure() {
    const side = await invoke<string | null>("measuring").catch(() => null);
    if (!side) return;
    const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
    const note = (what: string) => invoke("page_held", { what: `measure: ${what}`, ms: 0 });
    await sleep(6000);
    if (side === "main-wheel") {
      const v = editor?.view();
      if (!v) return;
      v.dispatch({ selection: { anchor: 0 }, scrollIntoView: true });
      await sleep(1000);
      await wheelDown(v, sleep, note);
      return void note("done");
    }
    if (side === "notes") return void measureNotes(sleep, note);
    const view = editor?.view();
    if (!view || !markdown) return void note("no text to type in");
    if (side === "preview" || side === "race") togglePreview();
    hurried = side === "race";
    if (side === "live") inlineFigures = true;
    await note(`side ${side}: previewing ${previewing}, tab ${previewTab}, live ${rendering}, ${view.state.doc.length} chars`);
    await sleep(8000);
    // in a line of prose near the middle
    let line = view.state.doc.lineAt(Math.floor(view.state.doc.length / 2));
    while ((line.length < 400 || !/\[@\w/.test(line.text.slice(150)) || /^[#!|{]/.test(line.text)) && line.number < view.state.doc.lines) line = view.state.doc.line(line.number + 1);
    let at = line.from + 100;
    view.dispatch({ selection: { anchor: at }, scrollIntoView: true });
    await sleep(2000);
    await note("typing");
    const text = "the quick brown fox jumps over the lazy dog and runs away from here again ";
    const frameText = () => document.querySelector<HTMLIFrameElement>('iframe[title="Preview"]')?.contentDocument?.body.textContent ?? "";
    const [took, shownIn]: number[][] = [[], []];
    let typedSoFar = "";
    let takenBack = 0;
    for (const c of text) {
      const from = performance.now();
      view.dispatch({ changes: { from: at, insert: c }, selection: { anchor: at + 1 }, userEvent: "input.type" });
      typedSoFar += c;
      // the letter drawn: the frame after it
      await new Promise((r) => requestAnimationFrame(() => r(null)));
      took.push(performance.now() - from);
      at++;
      // a word typed fast, then a pause in which the preview is made again
      const until = from + (c === " " ? 450 : 70);
      // the letter in the preview: when its text has all the letters typed
      let seen = -1;
      while (performance.now() < until) {
        const there = frameText().includes(typedSoFar.trimEnd());
        if (seen < 0 && there) seen = performance.now() - from;
        // shown, then not any more: taken back by a whole run of an earlier text
        if (seen >= 0 && !there) takenBack++;
        await sleep(4);
      }
      shownIn.push(seen);
    }
    took.sort((x, y) => x - y);
    const late = shownIn.filter((x) => x < 0).length;
    const seen = shownIn.filter((x) => x >= 0).sort((x, y) => x - y);
    await note(`typed ${took.length} letters: to the next frame, median ${took[took.length >> 1].toFixed(0)} ms, 90% ${took[Math.floor(took.length * 0.9)].toFixed(0)} ms, worst ${took[took.length - 1].toFixed(0)} ms`);
    await note(`in the preview: ${seen.length} letters before the next one, median ${seen.length ? seen[seen.length >> 1].toFixed(0) : "-"} ms, 90% ${seen.length ? seen[Math.floor(seen.length * 0.9)].toFixed(0) : "-"} ms; ${late} not before the next letter; taken back ${takenBack} times`);
    await note(`quick preview: ${JSON.stringify(quickCounts)}; whole run ${wholeTook.toFixed(0)} ms`);
    const typedBlock = [...(document.querySelector<HTMLIFrameElement>('iframe[title="Preview"]')?.contentDocument?.body.children ?? [])].find((e) => e.textContent?.includes(typedSoFar.trim()));
    const cites = [...(typedBlock?.querySelectorAll(".citation") ?? [])];
    await note(`the block typed in, before the whole run: <${typedBlock?.tagName}>, ${cites.length} citations, ${cites.filter((c) => c.textContent?.includes("@")).length} still as typed, ${typedBlock?.querySelectorAll("a[href^='#']").length} references`);
    await sleep(4000);
    // what shows: the letters typed and the images, in the preview's frame and in the editor's rendered blocks
    const roots: ParentNode[] = [...view.dom.querySelectorAll("*")].flatMap((e) => (e.shadowRoot ? [e.shadowRoot] : []));
    const body = document.querySelector<HTMLIFrameElement>('iframe[title="Preview"]')?.contentDocument?.body;
    if (body) roots.push(body);
    const images = roots.flatMap((r) => [...r.querySelectorAll("img")]);
    const typedShown = roots.some((r) => r.textContent?.includes("the quick brown fox jumps over the lazy dog and runs away from here again"));
    await note(`shown: ${roots.length} rendered parts, the typed sentence ${body ? (typedShown ? "in the preview" : "NOT in the preview") : "(no frame)"}, ${images.length} images, ${images.filter((i) => i.naturalWidth > 0).length} drawn, ${images.filter((i) => (i.getAttribute("src") ?? "").startsWith("pw-image:")).length} left unnamed`);
    const colour = (c: string) => { const e = view.dom.querySelector(c); return e ? getComputedStyle(e).color : "none"; };
    await note(`suggestions in the text: inserted ${colour(".cm-review-ins")}, deleted ${colour(".cm-review-del")}, note ${colour(".cm-critic-note")}; cursor ${getComputedStyle(view.dom.querySelector(".cm-cursor") ?? view.dom).borderLeftWidth}`);
    await note("done");
  }

  onMount(() => {
    const unheld = watchHeld();
    const stop = watchSettings(apply);
    ready(ask(), textIn.promise, frame?.loaded() ?? Promise.resolve());
    void measure();
    // the lines Add Note Here started before this text, the notes, was open
    void textIn.promise.then(() => setTimeout(takeNotesLines, 50));
    const unlisten = [
      // File ▸ Print…: the text's preview (fresh), or the text itself where it has none (LaTeX)
      listen("print", () => void printThis()),
      // the labels of the other chapters known anew (preview.rs): previewed again
      listen("preview-labels", () => void refresh()),
      listen("opened", ask),
      listen("save-and-close", saveAndClose),
      // the project's write.toml changed (Project Settings): the suggestions may be kept elsewhere now, or it is notes now
      listen("projects-changed", () => (askStore(), void askNotes())),
      listen("tools-changed", () => void askNotes()),
      // a draft of this file kept by another of its editors (the notes, beside another text): taken here too
      listen<string>("draft-changed", (e) => void (e.payload === path && editor?.draftChanged())),
      listen("file-changed", () => {
        editor?.changedOnDisk();
        session.reload(300);
        gitbar?.refresh(1000);
        frame?.loadBarLater(2000);
      }),
      listen<string>("review-menu", (e) => reviewMenu(e.payload)),
      listen("review-received", takeReceived),
      listen("review-changed", () => {
        session.reload(100);
        gitbar?.refresh(500);
        frame?.loadBarLater(1000);
      }),
      listen<string>("menu", (e) => (e.payload === "save" ? save() : builds?.run(e.payload))),
      listen<string>("edit", (e) => edit(e.payload)),
      listen<string>("git-menu", (e) => git?.run(e.payload)),
      listen<string>("exchange", (e) => exchange?.run(e.payload)),
      listen("preview", () => togglePreview()),
      listen("pdf-beside", () => togglePdf()),
      listen("notes-pane", () => toggleNotes()),
      listen("note-here", () => void noteHere()),
      // a line Add Note Here started, for this text when it is the notes
      listen("notes-line", () => void takeNotesLines()),
      listen("go-to-file", () => (goingToFile = "")),
      listen<string>("panes", (e) => setPanes(e.payload as Panes)),
      listen("preview-tab", fromPreviewTab),
      // its preview's tab closed: kept as not shown
      listen("preview-tab-closed", () => {
        previewTab = null;
        keepPane();
      }),
      listen<boolean>("tab-shown", (e) => {
        inFront = e.payload;
        if (e.payload && toConvert) convertPanes();
        if (e.payload && inTabs) setActive(false);
        // the text given the keys as its tab comes to the front, unless something of the page has them: its cursor
        // is drawn (and blinks) only with them, and a tab never clicked in showed none
        if (e.payload && (!document.activeElement || document.activeElement === document.body)) editor?.focus();
        if (!e.payload || !toFlash) return;
        const { from, to } = toFlash;
        toFlash = null;
        setTimeout(() => editor?.flash(from, to), 150);
      }),
      listen<{ query: ProjectQuery; with: string }>("replace-all", (e) => editor?.replaceAll(e.payload.query, e.payload.with)),
      listen<{ at: number; end: number; mark: boolean }>("go-to", (e) => goTo(e.payload)),
      listen("cite-key", () => listing && refs?.cite("pandoc")),
      listen<string>("find", (e) => findCommand(e.payload)),
      listen<Format>("format", (e) => editor?.format(e.payload)),
      // Go ▸ Back and Forward have ⌘[ and ⌘]: in the text, the lines indented less and more
      listen<string>("go", (e) => {
        if (!editor?.hasFocus()) return;
        if (e.payload === "back") editor.outdent();
        else if (e.payload === "forward") editor.indent();
      }),
      listen("references-changed", () => version++),
    ];
    return () => {
      unheld();
      stop();
      place.stop();
      unlisten.forEach((u) => u.then((f) => f()));
    };
  });
</script>

<Frame
  bind:this={frame}
  {path}
  {headings}
  {here}
  outlined={markdown || latex}
  offset={reviewing ? 28 : 0}
  onheading={(h) => editor?.goToHeading(h)}
  onsay={say}
  onproblem={(e) => (problem = e)}
  onfocus={() => editor?.focus()}
>
  <div class="body">
  <!-- the column of text dragged at its edges: its width kept (COLUMN_WIDTH_EVENT) -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="panes" bind:this={panes} {@attach (el) => {
    const kept = (e: Event) => invoke("set_text_width", { width: (e as CustomEvent<number>).detail });
    el.addEventListener(COLUMN_WIDTH_EVENT, kept);
    return () => el.removeEventListener(COLUMN_WIDTH_EVENT, kept);
  }}>
  <!-- the text's column: its toolbar above it, so that its tools stay with it when a pane is beside it -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="text" onfocusin={() => setActive(false)}>
  <Toolbar
    speak={spokenHere}
    live={markdown || latex ? inlineFigures : undefined}
    onlive={() => void invoke("toggle_live_preview")}
    kind={markdown ? "markdown" : latex ? "latex" : "text"}
    mode={session.mode}
    view={session.view}
    open={reviewer.open()}
    where={reviewer.where}
    {store}
    onstore={(s) => invoke("set_review_store", { store: s }).then(askStore).catch((e) => say(String(e)))}
    colour={userColour}
    {panel}
    review={reviewTools}
    reviewing={!!session.me}
    onformat={(what) => editor?.format(what)}
    oncomment={comment}
    {findbar}
    onfind={(what) => editor?.find(what)}
    onpanel={togglePanel}
    onmode={(m) => m !== session.mode && session.toggleMode()}
    onview={(v) => session.setView(v)}
    width={prefs.readable ? prefs.width : null}
    onwidth={(w) => invoke("set_text_width", { width: w })}
    {appearance}
    onsize={(by) => invoke("zoom_window", { by })}
    onappearance={(a) => invoke("set_appearance", { appearance: a })}
  />
  <div class="editor">
  {#if path !== undefined}
    {#key path}
      {@const file = path}
      <!-- the text typed is blank until said otherwise: a window is made blank, and one opened over has no text -->
      <FileEditor
        bind:this={editor}
        load={file
          ? async () => {
              try {
                return await readFile(file);
              } finally {
                textIn.done();
              }
            }
          : async () => (textIn.done(), { path: "", text: "" })}
        save={file ? (p, text) => invoke("write_text", { path: p, text }) : async () => {}}
        autosave={autosave || !file}
        drafts={file ? drafts : undefined}
        historyStore={file ? undoKept : undefined}
        mono={!markdown && !latex}
        {latex}
        {prefs}
        onsync={syncHere}
        oncontext={editorMenu}
        figures={inlineFigures && (markdown || latex) ? figureImage : undefined}
        pageSheet={PAGE}
        {symbols}
        {completion}
        {hover}
        {diagnostics}
        spelling={spelling ? speller : undefined}
        onoutline={markdown || latex ? (h, i) => ([headings, here] = [h, i]) : undefined}
        autofocus
        extensions={[cursor, scrolled, moveLines, place.extension]}
        review={inText ? undefined : session.handlers}
        critic={inText ? { initials } : undefined}
        onmarks={(m) => (marks = m)}
        onchange={changed}
        bind:error
        bind:findbar
        bind:status
      />
    {/key}
  {/if}
  </div>
  </div>
  {#if previewing && markdown}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="split" onpointerdown={drag}></div>
    <div class="pane" style:width={width ? `${width * 100}%` : "45%"} onfocusin={() => setActive(true)}>
      <Preview bind:this={previewPane} {html} error={said} {block} onscrolled={follows === "view" && !scrollsWith() ? followPreviewTab : undefined} free={scrollsWith()} onscrolledTo={scrollsWith() ? textFollows : undefined} onloaded={() => scrollsWith() && previewFollows()} onsource={previewToSource} onblock={scrollToBlock} onplace={(text, word, around, share) => void previewToSource(text, word, around, share)} onpdf={path ? previewToPdf : undefined} previous={chapters.previous} next={chapters.next} onchapter={(file, atEnd) => openChapter(file, false, atEnd)} onlink={openLink} panes={{ mode: panesMode, onpanes: setPanes }} slides={deck} />
      <button class="close-pane" onclick={() => togglePreview()} title="Hide Preview" aria-label="Hide Preview">×</button>
    </div>
  {:else if pdfBeside && path}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="split" onpointerdown={drag}></div>
    <div class="pane" style:width={width ? `${width * 100}%` : "45%"} onfocusin={() => setActive(true)}>
      <SidePdf bind:this={sidePdf} onsource={toSource} onsay={say} onpreview={markdown ? () => togglePreview() : undefined} />
      <button class="close-pane" onclick={() => togglePdf()} title="Hide PDF" aria-label="Hide PDF">×</button>
    </div>
  {:else if notesBeside && path}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="split" onpointerdown={drag}></div>
    <div class="pane" style:width={width ? `${width * 100}%` : "45%"} onfocusin={() => setActive(true)}>
      <NotesPane bind:this={notesPane} read={readFile} {drafts} {autosave} {prefs} onsay={say} onhide={() => toggleNotes()} />
      <button class="close-pane" onclick={() => toggleNotes()} title="Hide Notes" aria-label="Hide Notes">×</button>
    </div>
  {/if}
  {#if panel}
    <div class="pane review">
      {#if inText}
        <CriticPanel
          {marks}
          text={current}
          ondecide={(m, accept) => editor?.decideMarkAt(m, accept)}
          onall={(accept) => void byMarks.decideAll(accept)}
          onshow={(m) => editor?.select(m.from, m.to)}
        />
      {:else}
        <ReviewPanel {session} />
      {/if}
    </div>
  {/if}
  </div>
  {#if goingToFile !== null}
    <GoToFile
      start={goingToFile}
      headings={markdown || latex ? headings : []}
      onheading={(h) => editor?.goToHeading(h)}
      online={(n) => editor?.goToLine(n)}
      onclose={() => ((goingToFile = null), editor?.focus())}
    />
  {/if}
  {#if listing}
    {#key version}
      <RefList bind:this={refs} enter="pandoc" {search} {closest} {sources} dropped={leftOut} oninsert={inserted} onopen={openPdf} onclose={closeList} />
    {/key}
  {/if}
  {#if checking}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="sheet" role="dialog" {@attach overPage} aria-label="Check Citations" tabindex="-1" onkeydown={(e) => e.key === "Escape" && closeCheck()} use:grab>
      <header>
        <b>Check Citations</b>
        <button onclick={closeCheck}>Close</button>
      </header>
      {#if checking.error}
        <p class="error">{checking.error}</p>
      {:else if checking.check}
        {@const { missing, unused } = checking.check}
        {#if !missing.length && !unused.length}<p>Every key cited is in the bibliography, and every entry is cited.</p>{/if}
        {#if missing.length}
          <h3>Not in the bibliography ({missing.length})</h3>
          <ul>
            {#each missing as key (key)}
              <li><code>{key}</code><button onclick={() => addMissing(key)}>Add from library</button></li>
            {/each}
          </ul>
        {/if}
        {#if unused.length}
          <h3>Never cited ({unused.length})</h3>
          <ul>
            {#each unused as key (key)}<li><code>{key}</code></li>{/each}
          </ul>
        {/if}
      {/if}
    </div>
  {/if}
  <Git
    bind:this={git}
    flush={() => editor?.flush()}
    text={current}
    docName={() => (path ? nameOf(path) : "")}
    me={() => session.me?.name}
    say={(what) => say(what)}
    message={() => message(log)}
    onchange={() => (ours(), gitbar?.refresh(0))}
    onfocus={() => editor?.focus()}
    oncommitted={() => (log = [])}
    onlog={(did) => log.push({ did })}
  />
  {#if notesShown && notes}
    <NotesSearch name={notes.name} onclose={() => ((notesShown = false), editor?.focus())} />
  {/if}
  {#if commenting}<CommentBox x={commenting.x} y={commenting.y} onpost={post} oncancel={() => ((commenting = null), editor?.focus())} />{/if}
  <Exchange
    bind:this={exchange}
    bind:reviewing
    mode={session.mode}
    flush={() => editor?.flush()}
    onfocus={() => editor?.focus()}
    onlog={(did) => log.push({ did })}
  />
  <!-- the foot of the window: the build, what was just done or went wrong, the repository (in Distraction Free:
       only while something went wrong) -->
  <footer data-zen="foot">
    <Build bind:this={builds} shown={tools.build} can={buildable} flush={() => editor?.flush()} onfocus={() => editor?.focus()} ongoto={(line) => editor?.goToLine(line)} />
    <!-- View ▸ Panes, a mode of the window, at its foot -->
    {#if markdown || latex || path}
      <button class="panes-mode" onclick={panesMenu} title="The preview and the PDF: beside the text, or in tabs of their own">
        Panes: {panesMode === "side" ? "beside" : panesMode === "tabs" ? "tabs" : "auto"} ▾
      </button>
    {/if}
    {#if error || problem || session.problem}
      {@const said = problem || error || session.problem}
      <span class="said error" title={said}>{said}</span>
    {:else if note}<span class="said" title={note}>{note}</span>{:else}<span class="said"></span>{/if}
    <GitBar bind:this={gitbar} {path} bind:state={repo} onopen={() => git?.run("git-commit")} />
  </footer>
  </div>
</Frame>

<style>
  .panes-mode {
    flex: none;
    font: inherit;
    font-size: 11.5px;
    margin-left: 6px;
    padding: 1px 8px;
    color: var(--muted);
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 5px;
    cursor: pointer;
  }
  /* not a box: the panes and the foot are the frame's; what is placed absolutely is placed in its content */
  .body {
    display: contents;
    --foot: 26px;
  }
  .panes {
    flex: 1;
    min-height: 0;
    display: flex;
    position: relative;
  }
  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--foot);
    box-sizing: border-box;
    padding: 0 8px;
    border-top: 1px solid var(--line);
    background: var(--sidebar);
  }
  .said {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 11.5px;
    color: var(--muted);
  }
  .said.error {
    color: var(--error);
  }
  .text {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .editor {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .split {
    flex: none;
    width: 5px;
    cursor: col-resize;
    background: var(--line);
  }
  .pane {
    position: relative;
    flex: none;
    min-width: 240px;
    max-width: 80%;
  }
  /* the pane closed: its × at the top right */
  .close-pane {
    position: absolute;
    z-index: 4;
    top: 3px;
    right: 6px;
    width: 22px;
    height: 22px;
    padding: 0;
    font-size: 16px;
    line-height: 1;
    color: var(--muted);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 5px;
    opacity: 0.85;
  }
  .close-pane:hover {
    color: var(--fg);
    opacity: 1;
  }
  .review {
    width: 320px;
  }
  .sheet {
    position: absolute;
    z-index: 6;
    top: 12px;
    right: 14px;
    width: min(420px, calc(100% - 28px));
    max-height: calc(100% - 60px);
    overflow: auto;
    box-sizing: border-box;
    padding: 10px 14px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.18);
    font-size: 12.5px;
    outline: none;
  }
  .sheet header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .sheet h3 {
    margin: 12px 0 4px;
    font-size: 12px;
    color: var(--muted, inherit);
  }
  .sheet ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .sheet li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 2px 0;
  }
  .sheet button {
    font: inherit;
    color: var(--fg);
    background: none;
    border: 1px solid var(--border);
    border-radius: 5px;
    padding: 1px 6px;
  }
  .sheet button:hover {
    background: var(--chip);
  }
  .sheet p.error {
    margin: 0;
    padding: 4px 0;
    color: var(--error);
  }
</style>
