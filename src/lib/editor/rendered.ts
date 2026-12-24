// Live Preview of a Markdown text: its blocks drawn as the app's preview renders them (its HTML, block by block), but
// the blocks the cursor or the selection is in, which are shown as typed. The editor renders nothing itself: the app
// gives the HTML of each block, with the range of the text it is of (`setRendered`), for the text as it is; the
// HTML of the end of the page that is of no block (the references, the footnotes) is drawn after the text. As the
// text changes, a block the change touches is shown as typed until the app gives its HTML again; the others are
// kept, moved with the text.
//
// Each block is drawn in a shadow root with the stylesheet given (`rendered(sheet)`), so that the page's styles
// (the preview's) and the editor's do not meet. A click on a block puts the cursor in it, which shows it as typed;
// a link in it is not followed from there.

import {
  Annotation,
  EditorState,
  StateEffect,
  StateField,
  type Extension,
  type Range,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
} from "@codemirror/view";
import { marks } from "./marks.ts";

/** A block of the text and its HTML. */
export type RenderedBlock = { from: number; to: number; html: string };

/** What the app gives: the blocks of the text as it is now, and the HTML after them (none: Live Preview draws
 *  nothing, the text all as typed). */
export type Rendered = { blocks: RenderedBlock[]; tail: string };

/** The HTML of the text's blocks, given by the app for the text as it is when it is dispatched. */
export const setRendered = StateEffect.define<Rendered | null>();

/** the stylesheets made, by their text: one for every block of every editor */
const sheets = new Map<string, CSSStyleSheet>();
function sheetOf(css: string): CSSStyleSheet {
  let sheet = sheets.get(css);
  if (!sheet) {
    sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    sheets.set(css, sheet);
  }
  return sheet;
}

/** The elements of blocks drawn and taken out since (scrolled away), by their HTML, per editor: at most `CACHED`,
 *  the oldest dropped. An element is in one place at a time: it is kept when its block is taken out (`destroy`),
 *  and given to the next block of that HTML, which takes it from here. */
const CACHED = 400;
const caches = new WeakMap<EditorView, Map<string, HTMLElement>>();
function cacheOf(view: EditorView): Map<string, HTMLElement> {
  let cache = caches.get(view);
  if (!cache) caches.set(view, (cache = new Map()));
  return cache;
}
/** the cache an element goes back to */
const homes = new WeakMap<HTMLElement, Map<string, HTMLElement>>();

class BlockWidget extends WidgetType {
  readonly html: string;
  readonly css: string;
  readonly tail: boolean;
  constructor(html: string, css: string, tail = false) {
    super();
    this.html = html;
    this.css = css;
    this.tail = tail;
  }
  eq(other: BlockWidget) {
    return other.html === this.html && other.css === this.css;
  }
  toDOM(view: EditorView) {
    // a block drawn before and out of sight since (scrolled away): its element again, its images decoded already
    const cache = cacheOf(view);
    const kept = cache.get(this.key);
    if (kept) cache.delete(this.key);
    const dom = kept && !kept.isConnected ? kept : this.make(view);
    homes.set(dom, cache);
    return dom;
  }
  destroy(dom: HTMLElement) {
    const cache = homes.get(dom);
    if (!cache) return;
    cache.delete(this.key);
    cache.set(this.key, dom);
    if (cache.size > CACHED) cache.delete(cache.keys().next().value as string);
  }
  get key() {
    return (this.tail ? "tail:" : "") + this.html;
  }
  make(view: EditorView) {
    const dom = document.createElement("div");
    // in the readable column, as the lines' text (editor.ts `.cm-in-column`)
    dom.className = this.tail
      ? "cm-rendered cm-in-column cm-rendered-tail"
      : "cm-rendered cm-in-column";
    const root = dom.attachShadow({ mode: "open" });
    root.adoptedStyleSheets = [sheetOf(this.css)];
    root.innerHTML = this.html;
    // a link is not followed from the text (the frame would go there); the click puts the cursor in the block
    root.addEventListener("click", (e) => {
      if ((e.target as Element | null)?.closest?.("a")) e.preventDefault();
    });
    // the height known once an image is drawn
    for (const img of root.querySelectorAll("img"))
      img.addEventListener("load", () => view.requestMeasure());
    return dom;
  }
  ignoreEvent() {
    return false;
  }
}

type Kept = { blocks: RenderedBlock[]; tail: string };

/** The HTML of blocks a transaction changes, as they are after it, by where they start before it: these stay drawn. */
export const redrawn = StateEffect.define<ReadonlyMap<number, string>>();

/** The blocks given, moved with the text; those a change touched taken out (shown as typed), unless redrawn. */
const kept = StateField.define<Kept | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setRendered)) value = e.value;
    if (!value || !tr.docChanged) return value;
    const blocks: RenderedBlock[] = [];
    const again = tr.effects.find((e) => e.is(redrawn))?.value as ReadonlyMap<number, string> | undefined;
    for (const b of value.blocks) {
      if (tr.changes.touchesRange(b.from, b.to)) {
        const html = again?.get(b.from);
        // what is put in at its ends is the block's
        if (html !== undefined) blocks.push({ from: tr.changes.mapPos(b.from, -1), to: tr.changes.mapPos(b.to, 1), html });
        continue;
      }
      blocks.push({
        from: tr.changes.mapPos(b.from),
        to: tr.changes.mapPos(b.to),
        html: b.html,
      });
    }
    return { blocks, tail: value.tail };
  },
});

/** The lines the selection is on, as ranges of the text. */
function selectedLines(state: EditorState) {
  return state.selection.ranges.map((r) => ({
    from: state.doc.lineAt(r.from).from,
    to: state.doc.lineAt(r.to).to,
  }));
}

/** The blocks of the text that have their HTML. */
export const renderedBlocks = (state: EditorState): readonly RenderedBlock[] => state.field(kept, false)?.blocks ?? [];

/** The block drawn (not shown as typed) that `pos` is in, if any. */
export function drawnAt(state: EditorState, pos: number): RenderedBlock | null {
  const block = renderedBlocks(state).find((b) => b.from <= pos && pos <= b.to);
  return block && !selectedLines(state).some((l) => l.from <= block.to && l.to >= block.from) ? block : null;
}

/** The drawn part of a CriticMarkup mark that a mouse event is on, and where that mark (or note) starts in the text:
 *  its block's HTML says it from the block's start (`data-critic`). */
export function criticUnder(view: EditorView, e: MouseEvent): { span: Element; at: number } | null {
  const path = e.composedPath();
  const span = path.find((t): t is Element => t instanceof Element && t.hasAttribute("data-critic"));
  const dom = path.find((t): t is HTMLElement => t instanceof HTMLElement && t.classList.contains("cm-rendered"));
  if (!span || !dom || !view.contentDOM.contains(dom) || dom.classList.contains("cm-rendered-tail")) return null;
  const line = view.posAtDOM(dom);
  const block = renderedBlocks(view.state).find((b) => view.state.doc.lineAt(b.from).from === line);
  return block ? { span, at: block.from + Number(span.getAttribute("data-critic")) } : null;
}

function decorations(state: EditorState, css: string): DecorationSet {
  const value = state.field(kept);
  if (!value) return Decoration.none;
  const lines = selectedLines(state);
  const ranges: Range<Decoration>[] = [];
  for (const b of value.blocks) {
    if (lines.some((l) => l.from <= b.to && l.to >= b.from)) continue;
    // a block's range is whole lines (previewBlocks): drawn in their place
    const from = state.doc.lineAt(b.from).from;
    const to = state.doc.lineAt(b.to).to;
    ranges.push(
      Decoration.replace({
        widget: new BlockWidget(b.html, css),
        block: true,
      }).range(from, to),
    );
  }
  if (value.tail)
    ranges.push(
      Decoration.widget({
        widget: new BlockWidget(value.tail, css, true),
        block: true,
        side: 1,
      }).range(state.doc.length),
    );
  return Decoration.set(ranges, true);
}

/** The effect that keeps the text where it is on screen through a change of what is drawn (Live Preview switched,
 *  its blocks given): the cursor's line at its height while it shows; else, with `top`, the first line that starts
 *  in view (without: null, CodeMirror keeps the top of the view itself). Null when nothing is drawn yet. To dispatch
 *  with the change. */
export function keepPlace(view: EditorView, top = true): StateEffect<unknown> | null {
  const box = view.scrollDOM.getBoundingClientRect();
  if (!box.height) return null;
  const head = view.state.selection.main.head;
  const at = view.coordsAtPos(head);
  if (at && at.top >= box.top && at.bottom <= box.bottom)
    return EditorView.scrollIntoView(head, { y: "start", yMargin: at.top - box.top });
  if (!top) return null;
  let block = view.lineBlockAtHeight(box.top - view.documentTop);
  if (block.top + view.documentTop < box.top && block.to < view.state.doc.length) {
    const next = view.lineBlockAt(block.to + 1);
    if (next.top + view.documentTop < box.bottom) block = next;
  }
  return EditorView.scrollIntoView(block.from, { y: "start", yMargin: block.top + view.documentTop - box.top });
}

/** The blocks of `value` the selection of `state` is in (shown as typed), as their starts joined. */
function typedBlocks(state: EditorState, value: Kept | null): string {
  if (!value) return "";
  const lines = selectedLines(state);
  return value.blocks.filter((b) => lines.some((l) => l.from <= b.to && l.to >= b.from)).map((b) => b.from).join(",");
}

/** a move of the cursor whose place on screen is set already (a click on a rendered block) */
const placed = Annotation.define<boolean>();

/** The height of a line of the text (px), as the page lays it out. */
const lineHeight = (view: EditorView) => parseFloat(getComputedStyle(view.contentDOM).lineHeight) || view.defaultLineHeight;

/** The room between the top of a line and the top of the cursor in it (px): a place of the text is told as its
 *  cursor's, shorter than its line. */
function inset(view: EditorView): number {
  const at = view.coordsAtPos(view.state.selection.main.head);
  const height = at ? at.bottom - at.top : 0;
  const line = lineHeight(view);
  return height > 1 && height < line ? (line - height) / 2 : 0;
}

/** The effect that puts the line of `head` with its top at `y` (px from the top of the window), or with `foot` its
 *  foot there; kept within what shows. The block the cursor comes into is measured only once it is drawn as typed,
 *  after the scroll: the place is set again then (`settle`), the lines above the cursor in its block having their
 *  heights. */
function lineAt(view: EditorView, head: number, y: number, foot = false): StateEffect<unknown> {
  const box = view.scrollDOM.getBoundingClientRect();
  const room = Math.max(0, box.height - 2 * lineHeight(view));
  const margin = Math.max(0, Math.min(room, foot ? box.bottom - y : y - box.top));
  wanted.set(view, { head, y: foot ? box.bottom - margin : box.top + margin, foot });
  return EditorView.scrollIntoView(head, { y: foot ? "end" : "start", yMargin: margin });
}
/** the place asked for last (`lineAt`), per editor, until it is settled */
const wanted = new WeakMap<EditorView, { head: number; y: number; foot: boolean }>();

/** The place asked for (`lineAt`) set again once the text is drawn and measured, when it is off by more than a px. */
function settle(view: EditorView, turns = 2) {
  const want = wanted.get(view);
  if (!want) return;
  requestAnimationFrame(() => {
    if (wanted.get(view) !== want) return;
    wanted.delete(view);
    if (view.state.selection.main.head !== want.head) return;
    const at = view.coordsAtPos(want.head);
    if (!at) return;
    const off = (want.foot ? at.bottom : at.top) - want.y;
    if (Math.abs(off) < 1 || Math.abs(off) > view.scrollDOM.clientHeight) return;
    view.scrollDOM.scrollTop += off;
    if (turns > 1) {
      wanted.set(view, want);
      settle(view, turns - 1);
    }
  });
}

/** A move of the cursor that changes which blocks are shown as typed (out of one, into another: their heights
 *  change): the cursor's line kept where its place was on screen before, rather than moved by the change of the
 *  blocks above it. CodeMirror alone keeps the top of the view in place, and the line being read moves. */
function steady(): Extension {
  const holder: { view: EditorView | null } = { view: null };
  return [
    ViewPlugin.define((view) => {
      holder.view = view;
      return {
        update() {
          settle(view);
        },
        destroy() {
          if (holder.view === view) holder.view = null;
        },
      };
    }),
    EditorState.transactionExtender.of((tr) => {
      const view = holder.view;
      if (!view || view.state !== tr.startState || !tr.selection || tr.docChanged || tr.annotation(placed)) return null;
      const value = tr.startState.field(kept, false);
      if (!value) return null;
      // the same blocks as typed after as before: nothing changes height
      const before = typedBlocks(tr.startState, value);
      const head = tr.selection.main.head;
      const lines = tr.selection.ranges.map((r) => ({ from: tr.startState.doc.lineAt(r.from).from, to: tr.startState.doc.lineAt(r.to).to }));
      const after = value.blocks.filter((b) => lines.some((l) => l.from <= b.to && l.to >= b.from)).map((b) => b.from).join(",");
      if (before === after) return null;
      try {
        const box = view.scrollDOM.getBoundingClientRect();
        const at = view.coordsAtPos(head);
        // out of what shows: as CodeMirror scrolls there
        if (!at || !box.height || at.bottom < box.top || at.top > box.bottom) return null;
        // into a rendered block: its place there is the block's box. Nearer its start, the cursor's line where the
        // block's first line is; else (come up into it, at its end) the line's foot where the block's is
        const block = value.blocks.find((b) => b.from <= head && head <= b.to);
        if (!block || before.split(",").includes(String(block.from))) return { effects: lineAt(view, head, at.top) };
        const gap = inset(view);
        return head - block.from <= block.to - head
          ? { effects: lineAt(view, head, at.top + gap) }
          : { effects: lineAt(view, head, at.bottom - gap, true) };
      } catch {
        return null;
      }
    }),
  ];
}

/** Where in `source` the word `word` is whose words around are most like `before` and `after` (lower case): the
 *  start of that word, plus `offset` within it; null when the word is not in `source`. */
export function placeOf(source: string, word: string, before: string[], after: string[], offset = 0): number | null {
  const words = (t: string) => t.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [];
  const escaped = word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  let best: { at: number; score: number } | null = null;
  for (const m of source.matchAll(new RegExp(`(?<![\\p{L}\\p{N}])${escaped}(?![\\p{L}\\p{N}])`, "gu"))) {
    const i = m.index ?? 0;
    const was = words(source.slice(Math.max(0, i - 120), i)).slice(-before.length || undefined);
    const next = words(source.slice(i + word.length, i + word.length + 120)).slice(0, after.length);
    const score = before.filter((w) => was.includes(w)).length + after.filter((w) => next.includes(w)).length;
    if (!best || score > best.score) best = { at: i, score };
  }
  return best ? best.at + Math.min(offset, word.length) : null;
}

/** The text node and offset under the pointer in a block's shadow root, or null. */
function caretIn(root: ShadowRoot, x: number, y: number): { node: Node; offset: number } | null {
  const doc = root.ownerDocument as Document & {
    caretPositionFromPoint?: (x: number, y: number, o?: { shadowRoots: ShadowRoot[] }) => { offsetNode: Node; offset: number } | null;
  };
  const p = doc.caretPositionFromPoint?.(x, y, { shadowRoots: [root] });
  if (p && root.contains(p.offsetNode)) return { node: p.offsetNode, offset: p.offset };
  const r = doc.caretRangeFromPoint?.(x, y);
  if (r && root.contains(r.startContainer)) return { node: r.startContainer, offset: r.startOffset };
  return null;
}

/** The room at the edge of a box where a scroll bar drawn over its content takes the pointer (px): 20 measured in
 *  WebKitGTK 2.52. */
const OVERLAY_BAR = 21;

/** Whether the pointer is on a scroll bar of one of the elements it is over (`path`: the event's composed path). A bar
 *  with its own room is past the element's client box. One drawn over the content (WebKitGTK, macOS) takes no room:
 *  the pointer is then near the edge, and the event's target is the element that scrolls, not the text in it. */
function onScrollbar(path: EventTarget[], x: number, y: number): boolean {
  for (const t of path) {
    if (!(t instanceof Element) || t.classList.contains("cm-content")) break;
    const style = getComputedStyle(t);
    const scrolls = (overflow: string) => overflow === "auto" || overflow === "scroll";
    const r = t.getBoundingClientRect();
    const over = t === path[0] ? OVERLAY_BAR : 0;
    if (scrolls(style.overflowX) && t.scrollWidth > t.clientWidth) {
      const foot = r.top + t.clientTop + t.clientHeight;
      if (y > foot - over) return true;
    }
    if (scrolls(style.overflowY) && t.scrollHeight > t.clientHeight) {
      const side = r.left + t.clientLeft + t.clientWidth;
      if (x > side - over) return true;
    }
  }
  return false;
}

/** Where a click is in the text: on a rendered block, the word clicked there (`placeOf` in the block's source, the
 *  block's start when not found); elsewhere what CodeMirror finds under the pointer. */
export function clickPos(view: EditorView, e: MouseEvent): number | null {
  const path = e.composedPath();
  const dom = path.find((t) => t instanceof HTMLElement && t.classList.contains("cm-rendered")) as HTMLElement | undefined;
  if (!dom?.shadowRoot || dom.classList.contains("cm-rendered-tail")) return view.posAtCoords({ x: e.clientX, y: e.clientY });
  const from = view.posAtDOM(dom);
  const block = view.state.field(kept, false)?.blocks.find((b) => view.state.doc.lineAt(b.from).from === from);
  const to = block ? view.state.doc.lineAt(block.to).to : view.state.doc.lineAt(from).to;
  const at = caretIn(dom.shadowRoot, e.clientX, e.clientY);
  if (!at || at.node.nodeType !== Node.TEXT_NODE) return from;
  const text = at.node.textContent ?? "";
  const isWord = (c: string) => /[\p{L}\p{N}]/u.test(c);
  let [a, b] = [at.offset, at.offset];
  while (a > 0 && isWord(text[a - 1])) a--;
  while (b < text.length && isWord(text[b])) b++;
  if (a === b) return from;
  // the words around, in the block's whole text
  const all = dom.shadowRoot.textContent ?? "";
  const words = (t: string) => t.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? [];
  const start = all.indexOf(text);
  const head = start >= 0 ? all.slice(0, start + a) : text.slice(0, a);
  const tail = start >= 0 ? all.slice(start + b) : text.slice(b);
  const place = placeOf(view.state.sliceDoc(from, to), text.slice(a, b), words(head).slice(-3), words(tail).slice(0, 3), at.offset - a);
  return place == null ? from : from + place;
}

/** A click on a rendered block: the cursor put at the word clicked (CodeMirror's own would put it at the block's
 *  end); on a scroll bar of the block, only the scroll. Shift extends the selection. ⌃/⌘-click is the app's. */
const clicks = EditorView.domEventHandlers({
  mousedown(e, view) {
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey) return false;
    const path = e.composedPath();
    if (!path.some((t) => t instanceof HTMLElement && t.classList.contains("cm-rendered") && !t.classList.contains("cm-rendered-tail"))) return false;
    if (onScrollbar(path, e.clientX, e.clientY)) return true;
    const pos = clickPos(view, e);
    if (pos == null) return false;
    e.preventDefault();
    const anchor = e.shiftKey ? view.state.selection.main.anchor : pos;
    // the word clicked stays under the pointer: its line put at the height of the click, whatever the blocks above
    // become (the one the cursor leaves is rendered again, this one shown as typed)
    view.dispatch({
      selection: { anchor, head: pos },
      effects: lineAt(view, pos, e.clientY - lineHeight(view) / 2 + inset(view)),
      annotations: placed.of(true),
      userEvent: "select.pointer",
    });
    view.focus();
    return true;
  },
});

/** The stylesheet of a block, after the page's: the block as wide as the editor's column, its first and last
 *  elements without the margin the blank lines around it already give. */
const HOST = `
:host { display: block; white-space: normal; color: var(--fg); font: var(--paper-size, 16px)/var(--paper-line, 1.55) var(--paper-font, serif); hyphens: auto; overflow-wrap: break-word; cursor: text; }
:host > :first-child { margin-top: 0; }
:host > :last-child { margin-bottom: 0; }
img { cursor: text; max-width: 100%; }
/* wide display math scrolled across in its own box, as tables are (preview.css); the block itself never */
.math.display { display: block; max-width: 100%; overflow-x: auto; overflow-y: hidden; }
:host { overflow-x: clip; }
/* a block the page does not show (a comment, the front matter): its kind, small */
.pw-hidden { display: inline-block; margin: 0; font: 0.75em/1.4 system-ui, sans-serif; color: var(--muted); border: 1px solid currentColor; border-radius: 4px; padding: 0 4px; opacity: 0.7; }
`;

/** Live Preview by the app's rendering: `sheet` the stylesheet of its page (its colours too). */
export function rendered(sheet: string): Extension {
  const css = sheet + HOST;
  return [
    kept,
    clicks,
    steady(),
    // in the blocks shown as typed, the marks hidden
    marks(),
    EditorView.decorations.compute([kept, "selection"], (state) =>
      decorations(state, css),
    ),
    EditorView.editorAttributes.of({ class: "cm-live-preview" }),
    EditorView.baseTheme({
      // the look of the preview's page (the app's paper.css, which the preview's frame takes too): its font, colours and
      // background; the headings in the text's colour, quotes upright (the editor's highlighting, by its variables). Its size
      // follows the editor's (Settings, A− A+). Each with the editor's own as a fallback.
      "&.cm-live-preview": {
        color: "var(--paper-fg, var(--fg))",
        background: "var(--paper-bg, transparent)",
        "--md-heading": "var(--paper-fg, var(--fg))",
        "--md-quote": "var(--paper-muted, var(--muted))",
        "--md-quote-style": "normal",
      },
      // the cursor among rendered text, where it is the only sign of the place typed at: thicker than in the source
      "&.cm-live-preview .cm-cursor": { borderLeftWidth: "3px", marginLeft: "-1px" },
      "&.cm-live-preview .cm-scroller": {
        fontFamily: "var(--paper-font, var(--editor-font))",
        // the size on the text, not on the editor: the column's width (`--column`, in the editor's em) is then the
        // same with Live Preview on and off, and the margins do not move
        fontSize: "var(--paper-size, var(--editor-size))",
      },
      "&.cm-live-preview .cm-content": { lineHeight: "var(--paper-line, 1.6)" },
      "&.cm-live-preview .cm-line": { textAlign: "justify", hyphens: "auto" },
      // the notes of the review as the preview sets them (their colours are the same in the source: criticMode.ts)
      "&.cm-live-preview .cm-critic-note": {
        opacity: "1",
        font: "italic 0.78em/1.3 system-ui, sans-serif",
        padding: "0 0.35em",
      },
      // the lines' padding, without the readable column (which sets it otherwise)
      ".cm-rendered": { marginInline: "18px" },
      // as wide as the column whatever it holds (a wide table or formula scrolls across in its place, rather than
      // widening every line)
      ".cm-content > .cm-rendered": { contain: "inline-size" },
      ".cm-rendered-tail": { marginTop: "2em" },
    }),
  ];
}
