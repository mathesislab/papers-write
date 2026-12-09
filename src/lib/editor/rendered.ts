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
  StateEffect,
  StateField,
  type EditorState,
  type Extension,
  type Range,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  WidgetType,
  type DecorationSet,
} from "@codemirror/view";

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

/** The elements of the blocks drawn, by their HTML, per editor: at most `CACHED`, the oldest dropped. */
const CACHED = 400;
const caches = new WeakMap<EditorView, Map<string, HTMLElement>>();
function cacheOf(view: EditorView): Map<string, HTMLElement> {
  let cache = caches.get(view);
  if (!cache) caches.set(view, (cache = new Map()));
  return cache;
}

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
    if (kept && !kept.isConnected) return kept;
    const dom = this.make(view);
    cache.set(this.key, dom);
    if (cache.size > CACHED) cache.delete(cache.keys().next().value as string);
    return dom;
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

/** The blocks given, moved with the text; those a change touched taken out (shown as typed). */
const kept = StateField.define<Kept | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setRendered)) value = e.value;
    if (!value || !tr.docChanged) return value;
    const blocks: RenderedBlock[] = [];
    for (const b of value.blocks) {
      if (tr.changes.touchesRange(b.from, b.to)) continue;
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

/** Whether the pointer is on a scroll bar of one of the elements it is over (`path`: the event's composed path). */
function onScrollbar(path: EventTarget[], x: number, y: number): boolean {
  for (const t of path) {
    if (!(t instanceof Element) || t.classList.contains("cm-content")) break;
    const r = t.getBoundingClientRect();
    if (t.scrollWidth > t.clientWidth && y > r.top + t.clientTop + t.clientHeight) return true;
    if (t.scrollHeight > t.clientHeight && x > r.left + t.clientLeft + t.clientWidth) return true;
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
    view.dispatch({ selection: { anchor, head: pos }, userEvent: "select.pointer" });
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
        fontSize: "var(--paper-size, var(--editor-size))",
        "--md-heading": "var(--paper-fg, var(--fg))",
        "--md-quote": "var(--paper-muted, var(--muted))",
        "--md-quote-style": "normal",
      },
      "&.cm-live-preview .cm-scroller": {
        fontFamily: "var(--paper-font, var(--editor-font))",
      },
      "&.cm-live-preview .cm-content": { lineHeight: "var(--paper-line, 1.6)" },
      "&.cm-live-preview .cm-line": { textAlign: "justify", hyphens: "auto" },
      // the suggestions as the preview has them: inserted in green, deleted in red (the review's colour is its author's)
      "&.cm-live-preview .cm-review-ins, &.cm-live-preview .cm-review-acc": {
        "--review-color": "var(--paper-ins, var(--review-author))",
      },
      "&.cm-live-preview .cm-review-del": {
        "--review-color": "var(--paper-del, var(--review-author))",
        color: "var(--review-color)",
      },
      "&.cm-live-preview .cm-critic-note": {
        opacity: "1",
        font: "italic 0.78em/1.3 system-ui, sans-serif",
        color: "var(--paper-muted, var(--muted))",
        background: "var(--paper-code, transparent)",
        borderRadius: "3px",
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
