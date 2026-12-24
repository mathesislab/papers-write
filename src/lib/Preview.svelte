<script lang="ts">
  import { marpImage } from "$lib/editor/slides";
  // The quick preview: the HTML pandoc made of the text, in a sandboxed frame (no scripts) with a stylesheet of its
  // own, like a preprint's page. `block` is the index of the top-level block the cursor is in; the frame is scrolled
  // to the same one (pandoc's Markdown reader has no source positions, so the blocks are matched by their order).
  // `error` is what pandoc said, in a bar at the foot.


  import { followButtons, popupReleased } from "papers-write/project";
  import { readAloudItems } from "$lib/readAloud";
  import { invoke } from "@tauri-apps/api/core";
  import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";
  import { LogicalPosition } from "@tauri-apps/api/dpi";
  import { showPdfImages } from "$lib/pdfImage";
  import { timed } from "$lib/held";
  import { quickBlockOr } from "$lib/previewQuick";
  import { sameEnds } from "$lib/previewBlocks";
  import { keys } from "papers-write/editor";
  // the page's colours and font, Live Preview's too
  import PAPER from "$lib/paper.css?raw";
  import PAGE from "$lib/preview.css?raw";

  let {
    html,
    error = "",
    block = 0,
    onsource,
    onblock,
    onplace,
    onpdf,
    previous = null,
    next = null,
    onchapter,
    onlink,
    onscrolled,
    inTab = false,
    panes,
    slides = null,
    free = false,
    onscrolledTo,
    onloaded,
  }: {
    html: string;
    error?: string;
    block?: number;
    /** ⌃-click (⌘ on macOS) on the preview, or Go to Source in its menu: the text of the block clicked, and the word */
    onsource?: (text: string, word: string, around: { before: string[]; after: string[] }) => void;
    /** a click in the preview (not a selection): the index of the top-level block clicked, for the text to scroll
     *  to it */
    onblock?: (index: number) => void;
    /** a plain click: the word clicked, as `onsource` has it, and its height in the frame (a share of it), to be
     *  shown in the text at that height, the preview not moved (in place of `onblock`) */
    onplace?: (text: string, word: string, around: { before: string[]; after: string[] }, share: number) => void;
    /** Show in PDF, in the menu: the place clicked found in the text, then shown in the PDF (the block, the word) */
    onpdf?: (text: string, word: string, around: { before: string[]; after: string[] }) => void;
    /** the chapters before and after this one in its document (`chapter_neighbours`), linked at the top and the end */
    previous?: Chapter | null;
    next?: Chapter | null;
    /** a click on one of them: that chapter opened (at its end, going up), its preview shown as this one is */
    onchapter?: (path: string, atEnd: boolean) => void;
    /** a link of the text clicked (not an anchor of the page): its target as written, to open (the frame never goes
     *  there itself: a file of the computer is no page of the frame, a 404) */
    onlink?: (target: string) => void;
    /** scrolled (by hand or not): the index of the top-level block at the top of what shows */
    onscrolled?: (index: number) => void;
    /** the preview in a tab of its own (it then always follows the view) */
    inTab?: boolean;
    /** View ▸ Panes, in the right-click menu too: the form chosen, and the choice */
    panes?: { mode: "side" | "tabs" | "auto"; onpanes: (mode: "side" | "tabs" | "auto") => void };
    /** the text a deck (slides.ts, `slideCount`): how its slides are counted, and the number of the first counted */
    slides?: { deck: "headings" | "rules"; first: number } | null;
    /** scrolled by the page, with the text (`scrollToY`), not to `block` (but by Show in Preview) */
    free?: boolean;
    /** scrolled by hand: the top of what shows (px), told each frame */
    onscrolledTo?: (top: number) => void;
    /** a new page drawn in the frame */
    onloaded?: () => void;
  } = $props();

  type Chapter = { path: string; title: string };

  /** The ▾ in the corner: Follows the Cursor or the View (beside the text), the suggestions in the text marked,
   *  accepted or rejected, Panes ▸, Settings ▸ Editor. */
  async function settingsMenu() {
    const now = await invoke<{ preview_follows: "cursor" | "view"; preview_changes: "marked" | "accepted" | "original" }>("settings").catch(() => null);
    const items = await Promise.all([
      // in a tab of its own the preview always follows the view
      ...(!inTab
        ? (["cursor", "view"] as const).map((how) =>
            CheckMenuItem.new({
              text: how === "cursor" ? "Follows the Cursor" : "Follows the View",
              checked: (now?.preview_follows ?? "cursor") === how,
              action: () => void invoke("set_preview_follows", { how }),
            }),
          )
        : []),
      ...(!inTab ? [PredefinedMenuItem.new({ item: "Separator" })] : []),
      ...(
        [
          ["marked", "Suggestions Marked"],
          ["accepted", "Suggestions Accepted"],
          ["original", "Suggestions Rejected"],
        ] as const
      ).map(([how, text]) =>
        CheckMenuItem.new({ text, checked: (now?.preview_changes ?? "marked") === how, action: () => void invoke("set_preview_changes", { how }) }),
      ),
      PredefinedMenuItem.new({ item: "Separator" }),
      ...(panes
        ? [
            Submenu.new({
              text: "Panes",
              items: await Promise.all(
                (
                  [
                    ["side", "Beside the Text"],
                    ["tabs", "In Tabs of Their Own"],
                    ["auto", "In Tabs on a Narrow Window"],
                  ] as const
                ).map(([mode, text]) => CheckMenuItem.new({ text, checked: panes.mode === mode, action: () => panes.onpanes(mode) })),
              ),
            }),
          ]
        : []),
      PredefinedMenuItem.new({ item: "Separator" }),
      MenuItem.new({ text: "Settings…", action: () => void invoke("show_settings", { section: "editor" }) }),
    ]);
    // at the pointer, by the arrow
    await popupReleased(await Menu.new({ items }));
  }
  /** the chapters whose previews were made ahead */
  const prepared = new Set<string>();

  let frame: HTMLIFrameElement;

  /** The blocks of the text in the frame: the body's children, but the links to the chapters around. */
  const blocks = (body: HTMLElement) => [...body.children].filter((e) => !e.classList.contains("pw-chapter")) as HTMLElement[];

  /** The ways on, at the top and the end: the previous chapter (opened at its end) and To the Bottom; the next
   *  chapter (at its start) and To the Top. The two jumps only on a text longer than a screen and a half. */
  function chapterLinks() {
    const doc = frame?.contentDocument;
    const win = frame?.contentWindow;
    if (!doc?.body || !win) return;
    doc.querySelectorAll(".pw-chapter").forEach((n) => n.remove());
    const long = doc.body.scrollHeight > win.innerHeight * 1.5;
    // the arrow, then the words (left out on a narrow pane: the arrow alone, the words in the tip)
    const link = (text: string, title: string, data: Record<string, string>) => {
      const a = doc.createElement("a");
      a.href = "#";
      const [arrow, words] = text.startsWith("↑") ? ["↑", text.slice(1)] : ["↓", text.slice(0, -1)];
      const w = doc.createElement("span");
      w.className = "words";
      w.textContent = words;
      const r = doc.createElement("span");
      r.textContent = arrow;
      if (text.startsWith("↑")) a.append(r, w);
      else a.append(w, r);
      a.title = `${title}: ${words.trim()}`;
      Object.assign(a.dataset, data);
      return a;
    };
    const nav = (which: "previous" | "next", links: HTMLElement[]) => {
      const n = doc.createElement("nav");
      n.className = `pw-chapter ${which}`;
      n.append(...links);
      return n;
    };
    const top = [
      ...(previous ? [link(`↑ ${previous.title}`, "The previous chapter, at its end", { chapter: previous.path, end: "1" })] : []),
      ...(long ? [link("To the bottom ↓", "The end of this text", { jump: "bottom" })] : []),
    ];
    const end = [
      ...(long ? [link("↑ To the top", "The start of this text", { jump: "top" })] : []),
      ...(next ? [link(`${next.title} ↓`, "The next chapter, at its start", { chapter: next.path })] : []),
    ];
    // the chapters around made ahead (once each while this preview shows), for their previews to show at once
    for (const c of [next, previous]) {
      if (c && !prepared.has(c.path)) {
        prepared.add(c.path);
        void invoke("prepare_preview", { path: c.path }).catch(() => prepared.delete(c.path));
      }
    }
    if (top.length) doc.body.prepend(nav("previous", top));
    if (end.length) doc.body.append(nav("next", end));
  }
  $effect(() => {
    void previous;
    void next;
    chapterLinks();
  });

  const SHEET = PAPER + PAGE;

  /** light or dark as the window is (`data-theme` of its root, Settings ▸ Appearance), else as the system is */
  let theme = $state(document.documentElement.dataset.theme ?? "");
  /** the editor's text size (editor.ts `setEditorFont`), which the page's follows as Live Preview's does (paper.css) */
  let editorSize = $state(document.documentElement.style.getPropertyValue("--editor-size"));
  $effect(() => {
    const watch = new MutationObserver(() => {
      theme = document.documentElement.dataset.theme ?? "";
      editorSize = document.documentElement.style.getPropertyValue("--editor-size");
    });
    watch.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "style"] });
    return () => watch.disconnect();
  });
  // No script of the document runs (its policy); the frame allows scripts only so that the page's own listeners on it
  // run (⌃-click and the menu to the source): WebKit runs no listener in a frame that has none.
  const POLICY = `<meta http-equiv="Content-Security-Policy" content="script-src 'none'; object-src 'none'">`;
  // The frame's page without the text: loaded once, and again only as its look changes (the theme, the size). The
  // text is put in it (`put`), and as it changes only the blocks that differ are replaced: the others stay as drawn
  // (their images decoded, their PDF figures drawn), and the frame where it is scrolled. Loading the whole page at
  // each change of the text (every pause in the typing) held the window's one thread long enough to slow the typing.
  const doc = $derived(`<!doctype html><html${theme ? ` data-theme="${theme}"` : ""}${editorSize ? ` style="--editor-size: ${editorSize}"` : ""}><meta charset="utf-8">${POLICY}<style>${SHEET}</style><body></body></html>`);
  /** the frame's page is loaded (its listeners on), and the text it was loaded for put in it */
  let ready = false;
  /** the HTML each block of the frame was made of (pandoc's: the page changes some after, their slide's number,
   *  their PDF figures) */
  const madeOf = new WeakMap<Element, string>();
  /** the text last put in the frame */
  let shown: string | null = null;

  /** The text put in the frame: all of it in a page just loaded; else the blocks that differ from those there (the
   *  same ones at the start and at the end are kept). */
  function put() {
    const body = frame?.contentDocument?.body;
    if (!body || !ready || html === shown) return;
    const first = shown === null;
    shown = html;
    const keep = held;
    held = null;
    const page = body.ownerDocument.createElement("template");
    page.innerHTML = html;
    const next = [...page.content.children];
    const sources = next.map((e) => e.outerHTML);
    const old = blocks(body);
    // text of its own among the blocks (not pandoc's): the whole put again
    const loose = [...page.content.childNodes].some((n) => n.nodeType === Node.TEXT_NODE && n.textContent?.trim());
    let [a, b] = [0, 0];
    if (!loose && !first) {
      ({ start: a, end: b } = sameEnds(old.map((e) => madeOf.get(e)), sources));
    }
    if (loose || first) {
      for (const n of [...body.childNodes]) if (!(n.nodeType === 1 && (n as Element).classList.contains("pw-chapter"))) n.remove();
      const end = body.querySelector(":scope > .pw-chapter.next");
      next.forEach((e, i) => madeOf.set(e, sources[i]));
      body.insertBefore(page.content, end);
    } else {
      // the block being typed, already shown as it is now (`quick`), while this text is an earlier one: kept, the
      // others replaced each in its place
      if (next.length === old.length && keep !== null && old[keep] && wasOf.has(old[keep])) {
        let changed = false;
        for (let i = a; i < old.length - b; i++) {
          if (i === keep) {
            wasOf.set(old[i], sources[i]);
          } else if (madeOf.get(old[i]) !== sources[i]) {
            madeOf.set(next[i], sources[i]);
            old[i].replaceWith(next[i]);
            changed = true;
          }
        }
        if (!changed) return;
        dress();
        onloaded?.();
        return;
      }
      const before = b ? old[old.length - b] : body.querySelector(":scope > .pw-chapter.next");
      for (const e of old.slice(a, old.length - b)) e.remove();
      next.slice(a, next.length - b).forEach((e, i) => {
        madeOf.set(e, sources[a + i]);
        body.insertBefore(e, before);
      });
      // nothing differs (the same text again)
      if (a + b >= old.length && a + b >= next.length) return;
    }
    dress();
    if (first) reveal();
    onloaded?.();
  }
  /** the block made by `quick`: the HTML the last whole run made of its place (what `madeOf` holds of the others) */
  const wasOf = new WeakMap<Element, string>();
  /** a block made by `quick` has this in `madeOf`: no whole run makes it, so the next one replaces it */
  const QUICK = "\0quick";
  /** the block to keep at the next `put` (`hold`) */
  let held: number | null = null;
  /** The next text put is of before the letters last typed: its block `index`, shown as typed since (`quick`), is
   *  kept as it is rather than taken back to what it was. */
  export function hold(index: number | null) {
    held = index;
  }
  /** The HTML the last whole run made of the block `index` (the one `quick` works from); undefined when none. */
  export function wholeOf(index: number): string | undefined {
    const body = frame?.contentDocument?.body;
    const el = body && ready ? blocks(body)[index] : undefined;
    return el && (wasOf.get(el) ?? madeOf.get(el));
  }
  /** The block `index` shown as its text is typed now, before the next whole run (previewQuick.ts): `alone` is the
   *  block's text as the last whole run had it, made on its own, and `now` its text as typed, made on its own.
   *  Returns why it is left as it is (not prose, not the block these are of), or "" when shown. */
  export function quick(index: number, alone: string, now: string): string {
    const body = frame?.contentDocument?.body;
    if (!body || !ready) return "no page yet";
    const el = blocks(body)[index];
    if (!el) return `no block ${index}`;
    const was = wasOf.get(el) ?? madeOf.get(el);
    if (!was || was === QUICK) return "a block no whole run made";
    const made = quickBlockOr(body.ownerDocument, was, alone, now);
    if (typeof made === "string") return made;
    wasOf.set(made, was);
    madeOf.set(made, QUICK);
    if (el.dataset.slide) (made as HTMLElement).dataset.slide = el.dataset.slide;
    el.replaceWith(made);
    return "";
  }
  /** What the page adds to the text in the frame: its PDF figures drawn, its slides numbered, the links to the
   *  chapters around. */
  function dress() {
    const body = frame?.contentDocument?.body;
    if (!body) return;
    void showPdfImages(body);
    for (const el of blocks(body)) delete el.dataset.slide;
    if (slides) numberSlides(body, slides);
    if (slides?.deck === "rules") marpImages(body);
    chapterLinks();
  }
  $effect(() => {
    void html;
    timed("preview put", put);
  });
  $effect(() => {
    void slides;
    if (ready) dress();
  });
  // the page loaded again (its look changed): the text put in it anew
  $effect(() => {
    void doc;
    ready = false;
    shown = null;
  });

  /** where `reveal` last scrolled the frame (as far as it could go): a scroll that ends there is not told
   *  (`onscrolled`), or a text the preview follows would be scrolled back to the block at the top of the frame,
   *  which near the end, where the frame cannot go as far, is an earlier one */
  let revealedAt = -1;
  /** The frame scrolled so that the block is a little below its top. */
  function reveal(force = false) {
    // scrolled by the page (`free`), with the text: not to the block, but when asked (Show in Preview)
    if (free && !force) return;
    const body = frame?.contentDocument?.body;
    const win = frame?.contentWindow;
    if (!body || !win) return;
    const all = blocks(body);
    const el = all[Math.min(block, all.length - 1)];
    if (!el) return;
    const top = Math.max(0, Math.min(el.offsetTop - 48, body.scrollHeight - win.innerHeight));
    revealedAt = Math.round(top);
    win.scrollTo({ top });
  }

  $effect(() => {
    block;
    reveal();
  });

  /** Where the blocks of the frame begin (px from its top), in order: for the page to match them to the text's. */
  export function tops(): number[] {
    const body = frame?.contentDocument?.body;
    return body ? blocks(body).map((el) => el.offsetTop) : [];
  }

  /** The frame's scroll: the top of what shows, its height, and the height of the whole page (px). */
  export function scrollState(): { top: number; height: number; total: number } | null {
    const win = frame?.contentWindow;
    const body = frame?.contentDocument?.body;
    return win && body ? { top: win.scrollY, height: win.innerHeight, total: body.scrollHeight } : null;
  }

  /** The frame scrolled to `top` by the page (not told back, `onscrolledTo`). */
  export function scrollToY(top: number) {
    const win = frame?.contentWindow;
    const body = frame?.contentDocument?.body;
    if (!win || !body) return;
    const to = Math.round(Math.max(0, Math.min(top, body.scrollHeight - win.innerHeight)));
    if (Math.abs(to - win.scrollY) < 1) return;
    revealedAt = to;
    win.scrollTo({ top: to });
  }

  /** The block the cursor is in brought into view and marked a moment (Show in Preview). */
  /** The keys to the preview (its side was the one worked in). */
  export function focus() {
    frame?.contentWindow?.focus();
  }

  export function flash(at?: Place | null) {
    reveal(true);
    const body = frame?.contentDocument?.body;
    const all = body ? blocks(body) : [];
    const el = all[Math.min(block, all.length - 1)];
    if (!el) return;
    // the word of the text's cursor in its block, lit; else the block
    const mark = at?.word ? markWord(el, at) : null;
    const lit = mark ?? el;
    if (mark) mark.scrollIntoView({ block: "nearest" });
    lit.classList.add("synced");
    setTimeout(() => {
      lit.classList.remove("synced");
      // the mark taken out after its light has faded, its text left in its place
      if (mark) setTimeout(() => mark.replaceWith(...mark.childNodes), 1300);
    }, 1400);
  }

  /** A word of the text and the words before and after it there (`flash`). */
  type Place = { word: string; before: string[]; after: string[] };

  /** The place of `at.word` in the block `el` whose words around are most like `at`'s: wrapped in a span, returned;
   *  null when the word is not in the block (or across elements there). */
  function markWord(el: HTMLElement, at: Place): HTMLElement | null {
    const doc = el.ownerDocument;
    const walker = doc.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    const nodes: { node: Text; start: number }[] = [];
    let text = "";
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      nodes.push({ node: n as Text, start: text.length });
      text += n.textContent ?? "";
    }
    const words = (t: string) => t.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [];
    const escaped = at.word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    let best: { at: number; score: number } | null = null;
    for (const m of text.matchAll(new RegExp(`(?<![\\p{L}\\p{N}])${escaped}(?![\\p{L}\\p{N}])`, "gu"))) {
      const i = m.index ?? 0;
      const before = words(text.slice(Math.max(0, i - 80), i)).slice(-at.before.length);
      const after = words(text.slice(i + at.word.length, i + at.word.length + 80)).slice(0, at.after.length);
      const score = at.before.filter((w) => before.includes(w.toLowerCase())).length + at.after.filter((w) => after.includes(w.toLowerCase())).length;
      if (!best || score > best.score) best = { at: i, score };
    }
    if (!best) return null;
    const end = best.at + at.word.length;
    const holder = nodes.findLast((n) => n.start <= best.at);
    if (!holder || end > holder.start + (holder.node.textContent?.length ?? 0)) return null;
    const range = doc.createRange();
    range.setStart(holder.node, best.at - holder.start);
    range.setEnd(holder.node, end - holder.start);
    const mark = doc.createElement("span");
    range.surroundContents(mark);
    return mark;
  }

  /** What was clicked in the frame: the text of its block (a paragraph, an item, a heading, a caption) and the word. */
  function clicked(e: MouseEvent): { text: string; word: string; around: { before: string[]; after: string[] } } | null {
    const doc = frame?.contentDocument;
    const target = e.target as Element | null;
    const block = target?.closest?.("p, li, h1, h2, h3, h4, h5, h6, figcaption, td, th, blockquote, dd, dt");
    if (!doc || !block) return null;
    const range = doc.caretRangeFromPoint?.(e.clientX, e.clientY);
    const node = range?.startContainer;
    let word = "";
    const around = { before: [] as string[], after: [] as string[] };
    if (range && node?.nodeType === Node.TEXT_NODE) {
      const t = node.textContent ?? "";
      const isWord = (c: string) => /[\p{L}\p{N}_-]/u.test(c);
      let [a, b] = [range.startOffset, range.startOffset];
      while (a > 0 && isWord(t[a - 1])) a--;
      while (b < t.length && isWord(t[b])) b++;
      word = t.slice(a, b);
      // the words around it in its block, which pick its place in the text among the word's places
      const pre = doc.createRange();
      pre.setStart(block, 0);
      pre.setEnd(node, a);
      const post = doc.createRange();
      post.setStart(node, b);
      post.setEndAfter(block.lastChild ?? block);
      const words = (s: string) => s.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter((w) => w.length > 1);
      around.before = words(pre.toString()).slice(-6);
      around.after = words(post.toString()).slice(0, 6);
    }
    return { text: (block.textContent ?? "").replace(/\s+/g, " ").trim(), word, around };
  }

  /** A deck's slides numbered as the text's margin numbers them (slides.ts): the blocks that start one marked with its
   *  number (`data-slide`), shown at their right. Quarto's: a heading of level 1 or 2, a rule not right before one;
   *  Marp's: the first block, and each rule. */
  function numberSlides(body: HTMLElement, { deck, first }: { deck: "headings" | "rules"; first: number }) {
    const all = blocks(body);
    const heading = (el: Element | null | undefined) => !!el && /^H[12]$/.test(el.tagName);
    let number = first;
    all.forEach((el, i) => {
      const starts =
        deck === "headings"
          ? heading(el) || (el.tagName === "HR" && !heading(all[i + 1]))
          : el.tagName === "HR" || (i === 0 && el.tagName !== "HR");
      if (starts) el.dataset.slide = String(number++);
    });
  }

  /** A Marp deck's images as Marp shows them: no caption (the alt text is keywords, `bg left:40% w:300`), their size
   *  from the keywords, a mark on those that are the slide's background (slides.ts, `marpImage`). */
  function marpImages(body: HTMLElement) {
    for (const img of body.querySelectorAll("img")) {
      const alt = img.getAttribute("alt") ?? "";
      const { width, height, background, side, split } = marpImage(alt);
      if (width) img.style.setProperty("width", width, "important");
      if (height) img.style.setProperty("height", height, "important");
      const figure = img.closest("figure");
      const caption = figure?.querySelector("figcaption");
      if (caption && caption.textContent?.trim() === alt.trim()) caption.remove();
      const holder = figure ?? img.parentElement;
      if (background && holder) {
        holder.classList.add("pw-bg");
        holder.dataset.bg = side ? `background, ${side} ${split}` : "background";
      }
      // a split background: beside the slide's content, on its side, its share of the width
      if (background && side && holder) {
        holder.classList.add(`pw-bg-${side}`);
        holder.style.width = split ?? "50%";
      }
    }
  }

  /** The frame loaded: its PDF figures drawn as images (WebKitGTK does not draw them), ⌃-click and its menu taken
   *  to the source, the block in view. */
  function loaded() {
    const doc = frame?.contentDocument;
    // scrolled on past the end (or the start) with insistence: a bar fills, and when full the next chapter opens (the
    // previous, at its end); a pause empties it
    if (doc && frame?.contentWindow) {
      const win = frame.contentWindow;
      const FULL = 700;
      let pull = 0;
      let way: "down" | "up" | null = null;
      let rest: ReturnType<typeof setTimeout> | undefined;
      let bar: HTMLElement | null = null;
      const clear = () => {
        pull = 0;
        way = null;
        bar?.remove();
        bar = null;
      };
      doc.addEventListener(
        "wheel",
        (e) => {
          const dy = e.deltaY * (e.deltaMode === 1 ? 16 : 1);
          const atEnd = win.scrollY + win.innerHeight >= doc.documentElement.scrollHeight - 2;
          const atStart = win.scrollY <= 0;
          const now = dy > 0 && atEnd && next ? "down" : dy < 0 && atStart && previous ? "up" : null;
          if (!now || (way && way !== now)) return clear();
          way = now;
          pull += Math.abs(dy);
          const chapter = (now === "down" ? next : previous)!;
          if (!bar) {
            bar = doc.createElement("div");
            bar.className = `pw-pull ${now}`;
            bar.innerHTML = "<i></i><span></span>";
            doc.documentElement.append(bar);
          }
          bar.querySelector("span")!.textContent = `Keep scrolling for ${chapter.title}`;
          (bar.querySelector("i") as HTMLElement).style.transform = `scaleX(${Math.min(1, pull / FULL)})`;
          clearTimeout(rest);
          rest = setTimeout(clear, 450);
          if (pull >= FULL) {
            const end = now === "up";
            clear();
            onchapter?.(chapter.path, end);
          }
        },
        { passive: true },
      );
    }
    // the block at the top of what shows, told as it changes (once a frame)
    let atTop = -1;
    let pending = 0;
    frame?.contentWindow?.addEventListener("scroll", () => {
      if ((!onscrolled && !onscrolledTo) || pending) return;
      pending = requestAnimationFrame(() => {
        pending = 0;
        // scrolled by hand, its place told at once (the page's own scroll, `scrollToY`, not)
        if (onscrolledTo) {
          const y = frame?.contentWindow?.scrollY ?? 0;
          if (Math.abs(y - revealedAt) <= 1) return;
          revealedAt = -1;
          return onscrolledTo(y);
        }
        // the margin a block is shown at (`block`: 48 px below the top), and the text's (+page: TOP_MARGIN): a block
        // put at the top is the one told, or the preview and a text following each other would creep upwards
        const top = (frame?.contentWindow?.scrollY ?? 0) + 49;
        const all = doc?.body ? blocks(doc.body) : [];
        const index = all.findIndex((el) => el.offsetTop + el.offsetHeight > top);
        // the frame's own scroll (`reveal`): its block kept, not told
        if (Math.abs((frame?.contentWindow?.scrollY ?? 0) - revealedAt) <= 1) {
          atTop = index;
          return;
        }
        revealedAt = -1;
        if (index >= 0 && index !== atTop) onscrolled?.((atTop = index));
      });
    });
    if (doc) {
      followButtons(doc);
      // the keys typed in the frame given to the page too (its own keys: ⌃Tab, ⌃+, ⌃ let go), which a frame's keep
      for (const type of ["keydown", "keyup"] as const) {
        doc.addEventListener(type, (e) => {
          const { key, code, ctrlKey, shiftKey, altKey, metaKey, repeat } = e;
          window.dispatchEvent(new KeyboardEvent(type, { key, code, ctrlKey, shiftKey, altKey, metaKey, repeat }));
        });
      }
    }
    if (doc && onsource) {
      doc.addEventListener("click", (e) => {
        if (e.button !== 0) return;
        const chapter = (e.target as Element | null)?.closest?.("a[data-chapter], a[data-jump]") as HTMLAnchorElement | null;
        if (chapter) {
          e.preventDefault();
          if (chapter.dataset.jump) {
            const win = frame?.contentWindow;
            win?.scrollTo({ top: chapter.dataset.jump === "top" ? 0 : doc.body.scrollHeight, behavior: "smooth" });
          } else onchapter?.(chapter.dataset.chapter ?? "", chapter.dataset.end === "1");
          return;
        }
        const link = (e.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
        const href = link?.getAttribute("href") ?? "";
        if (link && !href.startsWith("#")) {
          e.preventDefault();
          let target = href;
          try {
            target = decodeURI(href);
          } catch {}
          onlink?.(target);
          return;
        }
        if (!(e.ctrlKey || e.metaKey)) {
          // a plain click, not the end of a selection: the text scrolled to the block, as the preview follows the
          // cursor; on a figure, the figure as wide as the pane too, or back to the column
          if (doc.getSelection()?.toString()) return;
          if (e.target instanceof (doc.defaultView?.HTMLImageElement ?? HTMLImageElement)) (e.target as HTMLElement).classList.toggle("pw-wide");
          let el = e.target as Element | null;
          while (el && el.parentElement && el.parentElement !== doc.body) el = el.parentElement;
          // the word clicked found in the text, by the words around it (`onplace`); else its block, by its index
          const at = onplace ? clicked(e) : null;
          if (at) return onplace?.(at.text, at.word, at.around, e.clientY / (doc.defaultView?.innerHeight || 1));
          const index = el && el.parentElement === doc.body ? blocks(doc.body).indexOf(el as HTMLElement) : -1;
          if (index >= 0) onblock?.(index);
          return;
        }
        const at = clicked(e);
        if (!at) return;
        e.preventDefault();
        onsource(at.text, at.word, at.around);
      });
      // a double-click: Go to Source, as ⌃-click; one whose pointer moved before it was let go is a selection made by
      // double-tap and drag, and stays one
      let secondPress: { x: number; y: number } | null = null;
      doc.addEventListener("mousedown", (e) => {
        if (e.detail >= 2) secondPress = { x: e.clientX, y: e.clientY };
      });
      doc.addEventListener("dblclick", (e) => {
        if (e.button !== 0) return;
        const moved = secondPress && Math.hypot(e.clientX - secondPress.x, e.clientY - secondPress.y) > 4;
        secondPress = null;
        if (moved) return;
        const at = clicked(e);
        if (!at) return;
        doc.getSelection()?.removeAllRanges();
        onsource(at.text, at.word, at.around);
      });
      doc.addEventListener("contextmenu", async (e) => {
        const at = clicked(e);
        if (!at) return;
        e.preventDefault();
        // Read Aloud: the selection, else the block (paragraph) clicked
        const selected = doc.getSelection()?.toString().trim() ?? "";
        const reading = await readAloudItems(selected || at.text, selected ? "Read Aloud" : "Read Aloud Paragraph");
        const items = await Promise.all([
          MenuItem.new({ text: keys("Go to Source (⌘-click)"), action: () => onsource(at.text, at.word, at.around) }),
          ...(onpdf ? [MenuItem.new({ text: "Show in PDF", action: () => onpdf(at.text, at.word, at.around) })] : []),
          PredefinedMenuItem.new({ item: "Separator" }),
          PredefinedMenuItem.new({ item: "Copy" }),
          ...(panes
            ? [
                PredefinedMenuItem.new({ item: "Separator" }),
                Submenu.new({
                  text: "Panes",
                  items: await Promise.all(
                    (
                      [
                        ["side", "Beside the Text"],
                        ["tabs", "In Tabs of Their Own"],
                        ["auto", "In Tabs on a Narrow Window"],
                      ] as const
                    ).map(([mode, text]) => CheckMenuItem.new({ text, checked: panes.mode === mode, action: () => panes.onpanes(mode) })),
                  ),
                }),
              ]
            : []),
          ...reading,
        ]);
        // at the pointer: the frame's own place added to where the click is in it
        const box = frame.getBoundingClientRect();
        await popupReleased(await Menu.new({ items }), new LogicalPosition(box.left + e.clientX, box.top + e.clientY));
      });
    }
    ready = true;
    shown = null;
    put();
  }
</script>

<aside>
  <!-- allow-scripts only for the page's own listeners on the frame: the document's policy runs none of its scripts;
       allow-same-origin for the page to scroll it -->
  <iframe bind:this={frame} title="Preview" sandbox="allow-same-origin allow-scripts" srcdoc={doc} onload={loaded}></iframe>
  {#if error}<p class="error">{error}</p>{/if}
  <!-- the preview's settings, in its corner (settings at the foot, as Build's): whether it follows the cursor, the panes -->
  <button class="settings" onclick={settingsMenu} title="The preview's settings" aria-label="Preview settings">Preview ▾</button>
</aside>

<style>
  /* in the corner, over the preview, faint till hovered */
  .settings {
    position: absolute;
    right: 10px;
    bottom: 8px;
    font: 11.5px system-ui, sans-serif;
    padding: 1px 8px;
    color: var(--muted, #888);
    background: var(--bg, transparent);
    border: 1px solid var(--border, #888);
    border-radius: 5px;
    opacity: 0.6;
    cursor: pointer;
  }
  .settings:hover {
    opacity: 1;
  }
  aside {
    position: relative;
    height: 100%;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  iframe {
    flex: 1;
    min-height: 0;
    width: 100%;
    border: 0;
  }
  .error {
    flex: none;
    margin: 0;
    max-height: 30%;
    overflow: auto;
    padding: 6px 14px;
    background: var(--chip);
    border-top: 1px solid var(--line);
    color: var(--error);
    font-size: 12px;
    white-space: pre-wrap;
  }
</style>
