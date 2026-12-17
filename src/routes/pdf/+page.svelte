<script lang="ts">
  // The page of a tab that shows a PDF (PDFKit on macOS, pdf.js elsewhere: PdfjsView), in the project bar and sidebar of every tab (Frame): its tools are
  // Back and Forward (the page a link or a jump left: ⌘[ ⌘]), the page in view (and the field to go to one), the zoom
  // (⌘= ⌘- ⌘0, the PDF menu) and Find (⌘F, ⌘G; the menu says them as `pdf`). The Go menu comes as `go`: Back, Forward,
  // the previous, next, first and last page, Go to Page… (⌥⌘G). The PDF is read again, at the same page, when it
  // changes on disk (`file-changed`: a build writes it, in several passes: a moment after the last). A ⌘-click on its
  // text (Ctrl elsewhere) opens the source there (`open_source_at`). Either view (pdf.ts) does all of this.
  // The project's notes are shown beside the PDF (View ▸ Show Notes, Add Note Here: NotesPane, as beside a text), or
  // in their tab while the panes are in tabs (View ▸ Panes, a narrow window).

  import { showSourceIn } from "$lib/pdfPlace";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount, tick } from "svelte";
  import PdfView from "$lib/PdfView.svelte";
  import PdfjsView from "$lib/PdfjsView.svelte";
  import PdfTools from "$lib/PdfTools.svelte";
  import { sectionAt, type OutlineItem, type PdfViewer, type Spot } from "$lib/pdf";
  import { listen } from "$lib/events";
  import { part, ready, showMenu } from "papers-write/project";
  import { Menu, MenuItem, PredefinedMenuItem } from "@tauri-apps/api/menu";
  import { LogicalPosition } from "@tauri-apps/api/dpi";
  import { mac, PREFS, type EditorPrefs, type FileRead } from "papers-write/editor";
  import NotesPane from "$lib/NotesPane.svelte";
  import { applyEditor, watchSettings } from "$lib/settings";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import Frame from "$lib/Frame.svelte";
  import Build from "$lib/Build.svelte";
  import "$lib/theme.css";
  import { printPdf } from "$lib/print";

  let path = $state<string | null | undefined>();
  let view = $state<PdfViewer>();
  /** PDFKit is macOS's */
  const Viewer = mac ? PdfView : PdfjsView;
  let count = $state(0);
  let current = $state(1);
  /** the tools over the PDF (PdfTools): Find and Go to Page are theirs */
  let tools = $state<PdfTools>();
  /** how many times the PDF was read again: the view is made anew */
  let reads = $state(0);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const name = $derived(path?.split("/").pop() ?? "");
  /** the tab is in front: the PDF (drawn by PDFKit above the page) hides with its tab */
  let front = $state(true);

  /** the PDF opened the first time, for the tab to be shown (`ready`) */
  const opened = part();
  let frame = $state<Frame>();
  /** the PDF's outline (its bookmarks), shown as the sidebar's Outline shows a text's headings */
  let outline = $state.raw<OutlineItem[]>([]);
  const headings = $derived(outline.map((o, i) => ({ level: o.level, title: o.title, from: i })));
  /** what was just done or went wrong, for a moment */
  let note = $state("");
  let noteTimer: ReturnType<typeof setTimeout> | undefined;

  /** The PDF's name clicked: the project's other PDFs and the one built from the text, the text's PDF from then on
   *  (as the PDF beside the text chooses it), brought forward in its tab. */
  async function changeMenu(e: MouseEvent) {
    const anchor = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const offered = await invoke<{ path: string; name: string }[]>("pdf_tab_offered").catch(() => []);
    const choose = (pdf: string | null) => void invoke("pdf_tab_choose", { pdf }).catch((e) => say(String(e)));
    const items = await Promise.all([
      ...offered.filter((o) => o.path !== path).slice(0, 15).map((o) => MenuItem.new({ text: o.name, action: () => choose(o.path) })),
      PredefinedMenuItem.new({ item: "Separator" }),
      MenuItem.new({ text: "The One Built from the Text", action: () => choose(null) }),
    ]);
    await showMenu(await Menu.new({ items }), new LogicalPosition(anchor.left, anchor.bottom + 2));
  }

  /** A place of a text to show here (Show in PDF with the panes in tabs: panetabs.rs), once the PDF is read: from the
   *  build's map, else by the words of its line. */
  async function showAsked() {
    await opened.promise;
    const asked = await invoke<{ source: string; line: number; along: number; word: string; before: string[]; after: string[]; phrases: string[] } | null>(
      "take_show_source",
    ).catch(() => null);
    if (!asked || !view || !path) return;
    const shown = await showSourceIn(view, path, asked.source, asked.line, asked.word, asked.along, asked.before, asked.after);
    if (shown.page) return say(shown.status);
    for (const phrase of asked.phrases) if (await view.find(phrase)) return say(`Found by its words: “${phrase}”`);
    say("Not found in the PDF");
  }

  /** ⌘-click on the PDF's text: its source opened there, found by its words in the project's Markdown and LaTeX. */
  async function toSource({ line, at, word, before, after }: Spot) {
    if (!path) return;
    try {
      const found = await invoke<boolean>("open_source_at", { pdf: path, text: line, at, word, around: { before, after } });
      if (!found) say("Not found in the project's sources");
    } catch (e) {
      say(String(e));
    }
  }

  // The notes beside the PDF: the pane of a text's page (its width kept for the window, its form View ▸ Panes').
  let notesBeside = $state(false);
  let notesPane = $state<NotesPane>();
  let panes = $state<HTMLElement>();
  let prefs = $state<EditorPrefs>(PREFS);
  let autosave = $state(false);
  const NARROW = 1440;
  const readPanes = () => {
    try {
      return localStorage.getItem("panes") ?? "side";
    } catch {
      return "side";
    }
  };
  let panesMode = $state(readPanes());
  let narrow = $state(window.innerWidth < NARROW);
  const inTabs = $derived(panesMode === "tabs" || (panesMode === "auto" && narrow));
  const widthKey = `pane-share:${getCurrentWebview().label}`;
  let width = $state(Number(localStorage.getItem(widthKey)) || 0);
  async function readFile(file: string): Promise<FileRead> {
    const [text, draft, history] = await Promise.all([
      invoke<string>("read_text", { path: file }),
      invoke<FileRead["draft"]>("draft_read", { path: file }).catch(() => null),
      invoke<FileRead["history"]>("history_read", { path: file }).catch(() => null),
    ]);
    return { path: file, text, draft, history };
  }
  const drafts = {
    write: (p: string, text: string, base: string) => invoke<void>("draft_write", { path: p, text, base }),
    drop: (p: string) => invoke<void>("draft_drop", { path: p }),
  };
  /** The split dragged: the width of the notes, kept for the window. */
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
  // View ▸ Show Notes says Hide while they are shown: told as it changes, and as the window comes to the front
  $effect(() => {
    const shown = { preview: false, pdf: false, notes: notesBeside, panes: panesMode };
    const tell = () => invoke("view_shown", shown).catch(() => {});
    tell();
    window.addEventListener("focus", tell);
    return () => window.removeEventListener("focus", tell);
  });

  /** the pane beside a file, kept per file as a text's page keeps its own (`pane:<file>`) */
  const paneKey = (file: string) => `pane:${file}`;
  function keepPane() {
    if (!path) return;
    try {
      if (notesBeside) localStorage.setItem(paneKey(path), "notes");
      else localStorage.removeItem(paneKey(path));
    } catch {}
  }
  /** View ▸ Show Notes in a PDF's tab: the project's notes beside the PDF; with the panes in tabs, in their tab (from
   *  there, back here). */
  function showNotes() {
    if (inTabs) return void invoke("notes_tab_show").catch((e) => say(String(e)));
    notesBeside = !notesBeside;
    keepPane();
    if (notesBeside) setTimeout(() => notesPane?.focus(), 100);
    else view?.focus();
  }
  /** Add Note Here: a line started in the notes with the date and a link to the page in view, the notes shown. */
  async function noteHere() {
    const d = new Date();
    const date = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    try {
      // the words selected in the PDF, quoted in the note and looked for on its page when its link is followed
      const quote = window.getSelection()?.toString().replace(/\s+/g, " ").trim() || null;
      await invoke("note_here", { date, place: { page: current, quote } });
      if (inTabs) return void (await invoke("notes_tab_show"));
      // the pane takes the line as it opens
      if (notesBeside) await notesPane?.takeLines();
      else notesBeside = true;
      keepPane();
      setTimeout(() => notesPane?.focus(), 100);
    } catch (e) {
      say(String(e));
    }
  }
  /** The page a link asked for (a link of the notes): the page the PDF opens at, when it is not read yet; else gone
   *  to, and again a moment later if the view was not ready for it (a tab just brought forward). */
  async function pageAsked() {
    const asked = await invoke<{ page: number; quote: string | null } | null>("take_page").catch(() => null);
    if (!asked) return;
    const { page, quote } = asked;
    current = page;
    await opened.promise;
    view?.pageTo(page);
    setTimeout(() => current !== page && view?.pageTo(page), 400);
    // the words quoted, found from that page on
    if (quote) setTimeout(async () => !(await view?.find(quote)) && say(`“${quote}” not found: at page ${page}`), 600);
  }

  function say(what: string) {
    note = what;
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => (note = ""), 4000);
  }

  /** the PDF of the page not known (an internal error), said in its place */
  let unknown = $state("");

  async function ask() {
    try {
      path = (await invoke<{ path: string | null }>("document")).path;
      unknown = "";
      // the notes beside this PDF when it was shown last (the app quit, its tab closed): beside it again
      // (whatever the window's width is now: a page just made is not yet as wide as its window; shown only beside)
      if (path && localStorage.getItem(paneKey(path)) === "notes") notesBeside = true;
    } catch (e) {
      unknown = String(e);
      opened.done();
    }
  }

  function changed() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      count = 0;
      reads++;
    }, 500);
  }

  function command(what: string) {
    switch (what) {
      case "zoom-in":
        return view?.zoom(1);
      case "zoom-out":
        return view?.zoom(-1);
      case "zoom-fit":
        return view?.zoom(0);
      case "find":
      case "find-replace":
        return tools?.focusFind();
      case "find-next":
      case "find-previous":
        return tools?.findAgain(what === "find-previous");
      case "find-selection":
        return tools?.findSelection();
    }
  }

  /** A choice of the Go menu. */
  function go(what: string) {
    switch (what) {
      case "back":
        return view?.back();
      case "forward":
        return view?.forward();
      case "previous-page":
        return view?.turn("previous");
      case "next-page":
        return view?.turn("next");
      case "first-page":
        return view?.turn("first");
      case "last-page":
        return view?.turn("last");
      case "go-to-page":
        if (count) tools?.askPage();
    }
  }

  onMount(() => {
    ready(opened.promise, frame?.loaded() ?? Promise.resolve());
    ask();
    void showAsked();
    void pageAsked();
    // started to be measured (`PW_MEASURE=pdfnotes`): the notes shown beside the PDF unless they are already (kept
    // from the run before), and what the page shows said in the log
    void invoke<string | null>("measuring").then((side) => {
      if (side !== "pdfnotes") return;
      const note = (what: string) => invoke("page_held", { what: `measure: ${what}`, ms: 0 });
      const said = () => `width ${window.innerWidth}, in tabs ${inTabs}, notes beside ${notesBeside}, pane ${!!document.querySelector(".pane aside")}`;
      void note(`at the start: ${said()}`);
      setTimeout(() => {
        void note(`after 3 s: ${said()}`);
        if (!notesBeside) showNotes();
        setTimeout(() => void note(`at the end: ${said()}`), 1500);
      }, 3000);
    });
    const stop = watchSettings((s) => {
      prefs = applyEditor(s);
      autosave = s.autosave;
    });
    const resized = () => (narrow = window.innerWidth < NARROW);
    const stored = (e: StorageEvent) => void (e.key === "panes" && (panesMode = readPanes()));
    window.addEventListener("resize", resized);
    window.addEventListener("storage", stored);
    const unlisten = [
      listen<string>("panes", (e) => (panesMode = e.payload)),
      listen("show-source", () => void showAsked()),
      listen("page-to", () => void pageAsked()),
      // File ▸ Save: the notes beside the PDF, what is typed in them written
      listen<string>("menu", (e) => void (e.payload === "save" && notesBeside && notesPane?.flush())),
      listen("notes-pane", showNotes),
      listen("note-here", () => void noteHere()),
      // View ▸ Show PDF with this PDF in front (shown from a text, panes in tabs): back to the text, as a toggle
      listen("pdf-beside", () => void invoke("tab_back").catch(() => false)),
      // File ▸ Print…: the PDF's pages
      listen("print", () => void (path ? printPdf(path).catch((e) => say(`Print: ${e}`)) : undefined)),
      listen("opened", ask), listen("file-changed", changed), listen<string>("pdf", (e) => command(e.payload)), listen<boolean>("tab-shown", (e) => (front = e.payload)), listen<string>("find", (e) => command(e.payload)), listen<string>("go", (e) => go(e.payload))];
    return () => {
      stop();
      window.removeEventListener("resize", resized);
      window.removeEventListener("storage", stored);
      clearTimeout(timer);
      clearTimeout(noteTimer);
      unlisten.forEach((u) => u.then((f) => f()));
    };
  });
</script>

<Frame
  bind:this={frame}
  {path}
  {headings}
  here={sectionAt(outline, current)}
  outlined={outline.length > 0}
  onheading={(h) => view?.goToOutline(h.from)}
  onsay={say}
  onfocus={() => view?.focus()}
>
  <PdfTools bind:this={tools} {view} {current} {count} {outline}>
    {#snippet lead()}<button class="name" class:said={note} title={note || path || ""} onclick={changeMenu}>{note || name} ▾</button>{/snippet}
  </PdfTools>
  <div class="panes" bind:this={panes}>
  <div class="viewer">
    {#if path}
      {#key `${path}:${reads}`}
        <Viewer
          bind:this={view}
          {path}
          page={current}
          covered={!front}
          onpage={(p) => (current = p)}
          onoutline={(items) => (outline = items)}
          onsource={toSource}
          onopen={(c) => {
            count = c;
            current = Math.min(current, c);
            opened.done();
          }}
        />
      {/key}
    {:else if unknown}
      <p class="unknown">This window's PDF could not be known: {unknown}</p>
    {/if}
  </div>
  {#if notesBeside && path && !inTabs}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="split" onpointerdown={drag}></div>
    <div class="pane" style:width={width ? `${width * 100}%` : "45%"}>
      <NotesPane bind:this={notesPane} read={readFile} {drafts} {autosave} {prefs} onsay={say} onhide={showNotes} />
      <button class="close-pane" onclick={showNotes} title="Hide Notes" aria-label="Hide Notes">×</button>
    </div>
  {/if}
  </div>
  <!-- the foot, as a text's: the project's build (Build With, Also Build on Save) and what runs in the background, so
       that a PDF in a tab of its own shows it too -->
  {#if path}
    <footer data-zen="foot">
      <Build can={true} flush={() => {}} onfocus={() => view?.focus()} />
    </footer>
  {/if}
</Frame>

<style>
  footer {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--foot, 26px);
    box-sizing: border-box;
    padding: 0 8px;
    border-top: 1px solid var(--line);
    background: var(--sidebar);
  }
  /* the PDF's name, a click on it offering the others */
  .name {
    flex: 0 1 auto;
    min-width: 0;
    /* a long name cut short rather than taking a line of its own */
    max-width: 14em;
    margin-right: auto;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font: inherit;
    text-align: left;
    background: none;
    border: none;
    border-radius: 5px;
    padding: 1px 6px;
    cursor: pointer;
  }
  .name:hover {
    background: var(--hover, rgba(0, 0, 0, 0.06));
  }
  .name.said {
    color: var(--fg);
  }
  .panes {
    flex: 1;
    min-height: 0;
    display: flex;
    position: relative;
  }
  .viewer {
    background: var(--viewer);
    flex: 1;
    position: relative;
    min-width: 0;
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
    cursor: pointer;
  }
  .close-pane:hover {
    color: var(--fg);
    opacity: 1;
  }
  .unknown {
    margin: 3em auto;
    max-width: 36em;
    padding: 0 1em;
    color: var(--error);
    text-align: center;
  }
</style>
