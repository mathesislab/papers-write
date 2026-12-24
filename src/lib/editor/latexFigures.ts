// Live Preview of a LaTeX file: each figure (`\includegraphics{path}`) drawn under its line, which stays as typed. A
// Markdown text has the app's rendering instead (rendered.ts). The images come from the app (`image`: a data URI;
// null: not found), each asked once while the editor lives; a figure is drawn once its image has come. Its corner's
// button makes it as wide as the editor, beyond the column, and back.

import { StateEffect, StateField, type EditorState, type Extension, type Range } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet } from "@codemirror/view";
import { INCLUDE, isFile } from "./hover.ts";

/** A figure of the text: the path of its image, and the end of the line it is on (the figure drawn under it). */
export type LatexFigure = { path: string; at: number };

/** The figures of a LaTeX text, in order: of a path that is a file. */
export function figuresOf(state: EditorState): LatexFigure[] {
  const found: LatexFigure[] = [];
  for (const m of state.doc.toString().matchAll(INCLUDE)) {
    const path = m[1].trim();
    if (isFile(path)) found.push({ path, at: state.doc.lineAt((m.index ?? 0) + m[0].length).to });
  }
  return found;
}

/** An image come: its data URI, or null when there is none. */
const imageCome = StateEffect.define<{ path: string; src: string | null }>();

class FigureWidget extends WidgetType {
  constructor(readonly src: string) {
    super();
  }
  eq(other: FigureWidget) {
    return other.src === this.src;
  }
  get estimatedHeight() {
    return 200;
  }
  toDOM(view: EditorView) {
    // in the readable column, as the lines' text (editor.ts `.cm-in-column`)
    const dom = document.createElement("div");
    dom.className = "cm-figure cm-in-column";
    const img = dom.appendChild(document.createElement("img"));
    // the height known once the image is drawn
    img.onload = () => view.requestMeasure();
    img.src = this.src;
    const wide = dom.appendChild(document.createElement("button"));
    wide.className = "cm-figure-wide-button";
    wide.textContent = "⤢";
    wide.title = "Larger or smaller";
    wide.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      dom.classList.toggle("cm-figure-wide");
      view.requestMeasure();
    });
    return dom;
  }
  ignoreEvent() {
    return false;
  }
}

/** The images come, by path (null: none). */
const images = StateField.define<ReadonlyMap<string, string | null>>({
  create: () => new Map(),
  update(value, tr) {
    let next: Map<string, string | null> | null = null;
    for (const e of tr.effects) if (e.is(imageCome)) (next ??= new Map(value)).set(e.value.path, e.value.src);
    return next ?? value;
  },
});

function decorations(state: EditorState): DecorationSet {
  const come = state.field(images);
  const ranges: Range<Decoration>[] = [];
  for (const f of figuresOf(state)) {
    const src = come.get(f.path);
    if (src) ranges.push(Decoration.widget({ widget: new FigureWidget(src), block: true, side: 1 }).range(f.at));
  }
  return Decoration.set(ranges, true);
}

const theme = EditorView.baseTheme({
  // a figure as wide as the column at most
  ".cm-figure": { position: "relative", padding: "6px 0 10px", textAlign: "center" },
  ".cm-figure img": { maxWidth: "100%", maxHeight: "60vh", height: "auto", borderRadius: "3px" },
  ".cm-content > .cm-in-column.cm-figure-wide": { marginInline: "0" },
  ".cm-figure-wide img": { maxHeight: "none" },
  ".cm-figure-wide-button": {
    position: "absolute",
    top: "10px",
    right: "4px",
    font: "14px/1 system-ui, sans-serif",
    padding: "3px 6px",
    border: "1px solid var(--border, rgba(127, 127, 127, 0.4))",
    borderRadius: "4px",
    background: "var(--bg, #fff)",
    color: "var(--fg)",
    opacity: "0",
    cursor: "pointer",
  },
  ".cm-figure:hover .cm-figure-wide-button, .cm-figure-wide .cm-figure-wide-button": { opacity: "0.85" },
});

/** Live Preview of a LaTeX file: its figures under their lines, their images from `image`. */
export function latexFigures(image: (path: string) => Promise<string | null>): Extension {
  const asked = new Set<string>();
  // the images of the figures asked as they appear in the text
  const asker = ViewPlugin.define((view) => {
    const ask = (state: EditorState) => {
      for (const { path } of figuresOf(state)) {
        if (asked.has(path)) continue;
        asked.add(path);
        image(path)
          .catch(() => null)
          .then((src) => view.dispatch({ effects: imageCome.of({ path, src: src || null }) }));
      }
    };
    ask(view.state);
    return { update: (u) => void (u.docChanged && ask(u.state)) };
  });
  return [images, EditorView.decorations.compute([images, "doc"], decorations), asker, theme];
}
