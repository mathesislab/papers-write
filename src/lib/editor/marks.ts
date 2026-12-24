// Live Preview of a Markdown text, in the blocks shown as typed (rendered.ts: those the cursor or the selection is
// in): the marks of the inline markup are hidden, so that the lines wrap much as the rendered block's do. Hidden are
// the marks of emphasis and code, the `#` of a heading and its attributes, the brackets and the address of a link, the
// backslash of an escape. A construct the cursor or the selection touches (its ends included) shows its marks; a
// heading shows them with the cursor anywhere on its line. The headings have the sizes of the preview's.
//
// Left as typed: tables (hiding marks would move their columns), figures, code blocks, math, citations.

import { syntaxTree } from "@codemirror/language";
import type { Extension, Range, Text } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import type { SyntaxNode, Tree } from "@lezer/common";

type Span = { from: number; to: number };

/** What `marksIn` finds: the ranges to hide, the headings (their start and level), the inline code. */
export type Marks = { hide: Span[]; headings: { at: number; level: number }[]; code: Span[] };

/** A line of a table: of dashes and the marks of columns alone (a pipe table's, a grid table's, a simple table's). */
const TABLE = /^[ \t]*[|+:]?[ \t|+:=-]*-{3,}[ \t|+:=-]*$/m;
const HEADING = /^ATXHeading([1-6])$/;
const BLANK = /[ \t]/;

/** The marks to hide between `from` and `to` of the text `doc` parsed as `tree`, with the selection `selection`. */
export function marksIn(tree: Tree, doc: Text, selection: readonly Span[], from: number, to: number): Marks {
  const out: Marks = { hide: [], headings: [], code: [] };
  const touched = (n: Span) => selection.some((r) => r.from <= n.to && r.to >= n.from);
  const headingOf = (n: SyntaxNode) => {
    for (let p = n.parent; p; p = p.parent) if (HEADING.test(p.name)) return p;
    return null;
  };
  tree.iterate({
    from,
    to,
    enter(ref) {
      const name = ref.name;
      if (name === "Paragraph" || name === "SetextHeading1" || name === "SetextHeading2")
        return !TABLE.test(doc.sliceString(ref.from, ref.to));
      // a figure, code, math, raw HTML: as typed
      if (name === "Image" || name === "FencedCode" || name === "CodeBlock" || name === "HTMLBlock" || name === "InlineMath" || name === "DisplayMath")
        return false;
      const level = HEADING.exec(name)?.[1];
      if (level) {
        out.headings.push({ at: ref.from, level: Number(level) });
        if (touched(ref)) return;
        const node = ref.node;
        const marks = node.getChildren("HeaderMark");
        const open = marks[0];
        if (open && open.from === node.from) {
          let end = open.to;
          while (end < node.to && BLANK.test(doc.sliceString(end, end + 1))) end++;
          out.hide.push({ from: open.from, to: end });
        }
        const close = marks.length > 1 ? marks[marks.length - 1] : null;
        if (close) {
          let start = close.from;
          while (start > node.from && BLANK.test(doc.sliceString(start - 1, start))) start--;
          out.hide.push({ from: start, to: close.to });
        }
        return;
      }
      if (name === "Attributes") {
        const heading = headingOf(ref.node);
        if (!heading || touched(heading)) return false;
        let start = ref.from;
        while (start > heading.from && BLANK.test(doc.sliceString(start - 1, start))) start--;
        out.hide.push({ from: start, to: ref.to });
        return false;
      }
      if (name === "Emphasis" || name === "StrongEmphasis") {
        if (!touched(ref)) for (const m of ref.node.getChildren("EmphasisMark")) out.hide.push({ from: m.from, to: m.to });
        return;
      }
      if (name === "InlineCode") {
        out.code.push({ from: ref.from, to: ref.to });
        if (!touched(ref)) for (const m of ref.node.getChildren("CodeMark")) out.hide.push({ from: m.from, to: m.to });
        return false;
      }
      if (name === "Link") {
        if (touched(ref)) return;
        const node = ref.node;
        const [open, close] = node.getChildren("LinkMark");
        // with an address or a label after its text only: `[text]` alone is a span, a footnote's mark
        if (!open || !close || open.from !== node.from || !(node.getChild("URL") || node.getChild("LinkLabel"))) return;
        out.hide.push({ from: open.from, to: open.to }, { from: close.from, to: node.to });
        return;
      }
      if (name === "Autolink") {
        if (!touched(ref)) for (const m of ref.node.getChildren("LinkMark")) out.hide.push({ from: m.from, to: m.to });
        return false;
      }
      if (name === "Escape") {
        if (!touched(ref)) out.hide.push({ from: ref.from, to: ref.from + 1 });
        return false;
      }
    },
  });
  out.hide.sort((a, b) => a.from - b.from || a.to - b.to);
  return out;
}

const hide = Decoration.replace({});
const code = Decoration.mark({ class: "cm-lp-code" });
const headings = [1, 2, 3, 4, 5, 6].map((n) => Decoration.line({ class: `cm-lp-heading cm-lp-h${n}` }));

function build(view: EditorView): DecorationSet {
  const { state } = view;
  const tree = syntaxTree(state);
  const ranges: Range<Decoration>[] = [];
  for (const { from, to } of view.visibleRanges) {
    const found = marksIn(tree, state.doc, state.selection.ranges, from, to);
    for (const h of found.headings) ranges.push(headings[h.level - 1].range(state.doc.lineAt(h.at).from));
    for (const c of found.code) ranges.push(code.range(c.from, c.to));
    // one inside another (a link's address in an emphasis hidden whole) is hidden already
    let end = -1;
    for (const h of found.hide) {
      // not across a line break (a link's title on its next line): a plugin's decoration may not replace one
      if (h.from < end || h.from === h.to || state.doc.lineAt(h.from).to < h.to) continue;
      ranges.push(hide.range(h.from, h.to));
      end = h.to;
    }
  }
  return Decoration.set(ranges, true);
}

/** The marks hidden in the blocks Live Preview shows as typed. */
export function marks(): Extension {
  return [
    ViewPlugin.fromClass(
      class {
        decorations: DecorationSet;
        constructor(view: EditorView) {
          this.decorations = build(view);
        }
        update(u: ViewUpdate) {
          if (u.docChanged || u.viewportChanged || u.selectionSet || syntaxTree(u.state) !== syntaxTree(u.startState))
            this.decorations = build(u.view);
        }
      },
      { decorations: (v) => v.decorations },
    ),
    EditorView.baseTheme({
      // the headings as the preview's (preview.css)
      ".cm-lp-heading": { lineHeight: "1.25" },
      ".cm-lp-h1": { fontSize: "var(--paper-h1, 1.6em)" },
      ".cm-lp-h2": { fontSize: "var(--paper-h2, 1.3em)" },
      ".cm-lp-h3": { fontSize: "var(--paper-h3, 1.1em)" },
      ".cm-lp-h4": { fontStyle: "italic" },
      ".cm-lp-code": { background: "var(--paper-code, transparent)", borderRadius: "3px" },
    }),
  ];
}
