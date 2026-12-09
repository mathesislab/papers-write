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
  constructor(
    readonly html: string,
    readonly css: string,
    readonly tail = false,
  ) {
    super();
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

/** The stylesheet of a block, after the page's: the block as wide as the editor's column, its first and last
 *  elements without the margin the blank lines around it already give. */
const HOST = `
:host { display: block; color: var(--fg); font: var(--paper-size, 16px)/var(--paper-line, 1.55) var(--paper-font, serif); hyphens: auto; overflow-wrap: break-word; cursor: text; }
:host > :first-child { margin-top: 0; }
:host > :last-child { margin-bottom: 0; }
img { cursor: text; }
/* a block the page does not show (a comment, the front matter): its kind, small */
.pw-hidden { display: inline-block; margin: 0; font: 0.75em/1.4 system-ui, sans-serif; color: var(--muted); border: 1px solid currentColor; border-radius: 4px; padding: 0 4px; opacity: 0.7; }
`;

/** Live Preview by the app's rendering: `sheet` the stylesheet of its page (its colours too). */
export function rendered(sheet: string): Extension {
  const css = sheet + HOST;
  return [
    kept,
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
      ".cm-content > .cm-rendered": { contain: "inline-size", overflowX: "auto" },
      ".cm-rendered-tail": { marginTop: "2em" },
    }),
  ];
}
