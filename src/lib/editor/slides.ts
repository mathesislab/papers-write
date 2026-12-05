// Slides: a Markdown text whose front matter makes it a deck, its slides counted as the tool that shows them counts
// them. Quarto and pandoc (`format: revealjs`, `beamer`, `pptx`): the title slide first when the front matter has a
// title, then a slide at each heading of level 1 or 2, and at each horizontal rule (`---`) that is not right before
// such a heading. Marp (`marp: true`): a slide from the start, and one at each horizontal rule. In Live Preview
// (`slideNumbers`, part of it), the line each slide starts on has a rule above it and the slide's number at the
// column's right edge; the preview numbers its slides alike (Preview.svelte, from `slideCount`). The text as typed
// (Live Preview off) has neither.

import { RangeSetBuilder, type EditorState, type Extension } from "@codemirror/state";
import { syntaxTree } from "@codemirror/language";
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from "@codemirror/view";

/** The front matter of `text` (between its first `---` line and the next), or "". */
export function frontMatter(text: string): string {
  const m = /^---[ \t]*\r?\n([^]*?)\r?\n(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/.exec(text);
  return m?.[1] ?? "";
}

/** The formats of Quarto and pandoc that make slides. */
const SLIDES = "revealjs|beamer|pptx|slidy|slideous|dzslides|s5";
/** One of them, or an extension's format made from it (`talk-revealjs`, as Quarto names them). */
const SLIDE_FORMAT = `(?:[\\w.]+-)*(?:${SLIDES})`;

/** How the front matter `front` makes the text a deck: "headings" (Quarto, pandoc: `format: revealjs`, or such a
 *  format among those under `format:`, an extension's too: `talk-revealjs`), "rules" (Marp: `marp: true`), or none. */
export function deckOf(front: string): "headings" | "rules" | null {
  if (/^marp:[ \t]*true\b/m.test(front)) return "rules";
  if (new RegExp(`^(?:format|output):[ \\t]*["']?${SLIDE_FORMAT}\\b`, "m").test(front)) return "headings";
  const formats = /^(?:format|output):[ \t]*\r?\n((?:[ \t]+.*(?:\r?\n|$))+)/m.exec(front)?.[1] ?? "";
  return new RegExp(`^[ \\t]+["']?${SLIDE_FORMAT}["']?[ \\t]*:`, "m").test(formats) ? "headings" : null;
}

/** Whether the text is a deck of slides. */
export const isDeck = (state: EditorState) => deckOf(frontMatter(state.sliceDoc(0, Math.min(state.doc.length, 4000)))) !== null;

/** Whether the front matter `front` has a title (a title slide). */
const hasTitle = (front: string) => /^title:[ \t]*\S/m.test(front);

/** The slides of the text, each the place its first line starts and its number; none when it is not a deck. */
export function slidesOf(state: EditorState): { from: number; number: number }[] {
  const front = frontMatter(state.sliceDoc(0, Math.min(state.doc.length, 4000)));
  const deck = deckOf(front);
  if (!deck) return [];
  const starts: number[] = [];
  let body = 0;
  syntaxTree(state).iterate({
    enter(node) {
      if (node.name === "FrontMatter") {
        body = node.to;
        return false;
      }
      if (node.name === "FencedCode") return false;
      if (deck === "headings" && /^(?:ATXHeading|SetextHeading)[12]$/.test(node.name)) {
        starts.push(node.from);
        return false;
      }
      if (node.name === "HorizontalRule" && (deck === "rules" || !headingNext(state, node.to))) starts.push(node.from);
    },
  });
  if (deck === "rules") {
    // Marp's first slide: the first line of text after the front matter (none: the text is empty)
    for (let n = state.doc.lineAt(body).number + (body ? 1 : 0); n <= state.doc.lines; n++) {
      const line = state.doc.line(n);
      if (line.from < body || !line.text.trim()) continue;
      if (line.from < (starts[0] ?? Infinity)) starts.unshift(line.from);
      break;
    }
    return starts.map((from, i) => ({ from, number: i + 1 }));
  }
  const first = hasTitle(front) ? 2 : 1;
  return starts.map((from, i) => ({ from, number: first + i }));
}

/** Whether the first line that is not blank after `at` is a heading of level 1 or 2 (a rule right before one makes
 *  no slide of its own). */
function headingNext(state: EditorState, at: number): boolean {
  for (let n = state.doc.lineAt(at).number + 1; n <= state.doc.lines; n++) {
    const text = state.doc.line(n).text;
    if (!text.trim()) continue;
    return /^ {0,3}#{1,2}(?:[ \t]|$)/.test(text);
  }
  return false;
}

/** The number of a slide, at the right of its first line (the line placed: `.cm-lp-slide`). */
class SlideNumber extends WidgetType {
  readonly number: number;
  constructor(number: number) {
    super();
    this.number = number;
  }
  eq(other: SlideNumber) {
    return other.number === this.number;
  }
  toDOM() {
    const dom = document.createElement("span");
    dom.className = "cm-slide-number";
    dom.textContent = String(this.number);
    dom.title = `Slide ${this.number}`;
    return dom;
  }
  ignoreEvent() {
    return false;
  }
}

function numbers(view: EditorView): DecorationSet {
  const builder = new RangeSetBuilder<Decoration>();
  for (const slide of slidesOf(view.state)) {
    const at = view.state.doc.lineAt(slide.from).from;
    builder.add(at, at, Decoration.line({ class: "cm-lp-slide" }));
    builder.add(at, at, Decoration.widget({ widget: new SlideNumber(slide.number), side: -1 }));
  }
  return builder.finish();
}

/** A deck's slides in Live Preview: a rule above the line each starts on, its number at the column's right edge. */
export function slideNumbers(): Extension {
  return [
    ViewPlugin.fromClass(
      class {
        decorations: DecorationSet;
        constructor(view: EditorView) {
          this.decorations = numbers(view);
        }
        update(u: ViewUpdate) {
          if (u.docChanged || syntaxTree(u.state) !== syntaxTree(u.startState)) this.decorations = numbers(u.view);
        }
      },
      { decorations: (v) => v.decorations },
    ),
    EditorView.baseTheme({
      // the rule across the column (the line's text box), above the line
      ".cm-line.cm-lp-slide": {
        position: "relative",
        paddingTop: "14px",
        backgroundImage: "linear-gradient(var(--muted), var(--muted))",
        backgroundRepeat: "no-repeat",
        backgroundOrigin: "content-box",
        backgroundSize: "100% 1px",
        backgroundPosition: "0 -8px",
      },
      // at the right of the line, under the rule (`--line-room`: the lines' room beside the column, editor.ts)
      ".cm-slide-number": {
        position: "absolute",
        top: "14px",
        right: "var(--line-room, 18px)",
        font: "600 11px/1 system-ui, sans-serif",
        color: "var(--muted)",
        border: "1px solid currentColor",
        borderRadius: "3px",
        padding: "2px 4px",
        whiteSpace: "nowrap",
      },
    }),
  ];
}

/** A keyword of Marp's in an image's alt text (`![bg left:40% w:300](a.png)`): its size, background, filters. */
const MARP_KEYWORD =
  /^(?:bg|contain|cover|fit|auto|left|right|vertical|(?:w|width|h|height):\S+|(?:left|right):\d+(?:\.\d+)?%|\d+(?:\.\d+)?%|x\d+(?:\.\d+)?|(?:blur|brightness|contrast|drop-shadow|grayscale|hue-rotate|invert|opacity|saturate|sepia)(?::\S+)?)$/;

/** What Marp makes of an image: its size, whether it is the background, on which side (a split background). */
export type MarpImage = { width?: string; height?: string; background: boolean; side?: "left" | "right"; split?: string };

/** A line that is a Marp directive: an HTML comment of `key: value` (`<!-- _class: lead -->`, `<!-- paginate: true -->`). */
export const MARP_DIRECTIVE = /^\s*<!--\s*_?[\w-]+\s*:[^]*?-->\s*$/;

/** An image of a Marp deck, from its alt text: its width and height (CSS lengths: a bare number is px), whether it is
 *  the slide's background (`bg`). Marp shows no caption: the rest of the alt text is only that. */
export function marpImage(alt: string): MarpImage {
  const out: MarpImage = { background: false };
  const length = (v: string) => (/^\d+(?:\.\d+)?$/.test(v) ? `${v}px` : v);
  for (const word of alt.trim().split(/\s+/)) {
    if (!MARP_KEYWORD.test(word)) continue;
    if (word === "bg") out.background = true;
    // a background beside the slide's content (Marp's split backgrounds): on that side, half the slide or as said
    const side = /^(left|right)(?::(\d+(?:\.\d+)?%))?$/.exec(word);
    if (side) [out.side, out.split] = [side[1] as "left" | "right", side[2] ?? "50%"];
    const m = /^(w|width|h|height):(\S+)$/.exec(word);
    if (m) out[m[1].startsWith("w") ? "width" : "height"] = length(m[2]);
  }
  return out;
}

/** For the preview: how the text's slides are counted (`deckOf`) and the number of the first one counted there (2
 *  after a title slide), or none for a text that is not a deck. */
export function slideCount(text: string): { deck: "headings" | "rules"; first: number } | null {
  const front = frontMatter(text.slice(0, 4000));
  const deck = deckOf(front);
  if (!deck) return null;
  return { deck, first: deck === "headings" && hasTitle(front) ? 2 : 1 };
}

/** Where a text opens: the line after its front matter (`---` … `---` or `...`), else its start. */
export function startAfterFrontMatter(text: string): number {
  const front = /^---[ \t]*\r?\n[\s\S]*?\r?\n(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/.exec(text);
  return front ? front[0].length : 0;
}
