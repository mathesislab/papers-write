// The blocks of a Markdown text as its preview shows them, in order: the preview's HTML has no source positions
// (pandoc's Markdown reader keeps none), so a block of the preview is matched to the text by its index among these.
// Everything that goes from one to the other (a click in the preview, the preview following the cursor or the view,
// the text following the preview's tab) takes its blocks from here.
//
// The editor parses CommonMark, pandoc its own Markdown, and the two cut blocks differently: in CommonMark a comment,
// a heading, a quote, a list, a rule or display math can start right after a line of a paragraph, ending it; in
// pandoc's Markdown they cannot (they need a blank line before them), and the lines are part of the paragraph (a
// comment in it is not shown, a `# heading` is text). Fenced code ends a paragraph in both. And a paragraph of LaTeX
// commands alone (`\clearpage`, `\bibliographystyle{plainnat}`) is raw LaTeX to pandoc, not in its HTML.

import type { Text } from "@codemirror/state";
import type { SyntaxNode, Tree } from "@lezer/common";

/** Top-level blocks that are not in pandoc's HTML: front matter, link definitions, comments, raw LaTeX. */
const HIDDEN = new Set(["FrontMatter", "LinkReference", "CommentBlock", "LatexEnvironment"]);

/** LaTeX commands alone, with their arguments: `\name*[...]{...}`, `{...}` holding one level of braces */
const LATEX_ONLY = /^(?:\s*\\[A-Za-z@]+\*?(?:\s*(?:\[[^\]]*\]|\{(?:[^{}]|\{[^{}]*\})*\}))*)+\s*$/;

/** Blocks that end a paragraph in CommonMark when they start on its next line, but not in pandoc's Markdown. */
const NOT_ENDING = new Set([
  "CommentBlock",
  "ATXHeading1",
  "ATXHeading2",
  "ATXHeading3",
  "ATXHeading4",
  "ATXHeading5",
  "ATXHeading6",
  "Blockquote",
  "BulletList",
  "OrderedList",
  "HorizontalRule",
  "DisplayMath",
  "MathEnvironment",
  "LatexEnvironment",
]);

export interface Block {
  from: number;
  to: number;
}

/** The blocks the preview shows, in its order: of the text `doc`, parsed as `tree`. */
export function previewBlocks(tree: Tree, doc: Text): Block[] {
  return previewParts(tree, doc).blocks;
}

/** A block of the text the preview does not show: what it is ("comment", "front matter", "LaTeX"). */
export type HiddenBlock = Block & { kind: string };

/** The blocks the preview shows (`previewBlocks`), and those it does not (`HIDDEN`, raw LaTeX). */
export function previewParts(tree: Tree, doc: Text): { blocks: Block[]; hidden: HiddenBlock[] } {
  const line = (pos: number) => doc.lineAt(pos).number;
  const blocks: Block[] = [];
  const hidden: HiddenBlock[] = [];
  /** the last block taken was a paragraph (or one that went on as part of it) */
  let paragraph = false;
  /** the last block taken was display math */
  let math = false;
  for (let n: SyntaxNode | null = tree.topNode.firstChild; n; n = n.nextSibling) {
    const last = blocks[blocks.length - 1];
    const next = last && paragraph && line(n.from) === line(last.to) + 1;
    // starting on the paragraph's next line: pandoc goes on with the paragraph
    if (next && (NOT_ENDING.has(n.name) || n.name === "Paragraph")) {
      last.to = n.to;
      continue;
    }
    // a paragraph of an equation's label alone after it (`$$ x $$`, a blank line, `{#eq:x}`): the equation's, as the
    // preview's filter takes it (crossref.lua); one of a label and text is a paragraph of its own there too
    if (last && math && n.name === "Paragraph" && LABEL_ONLY.test(doc.sliceString(n.from, n.to))) {
      last.to = n.to;
      math = false;
      continue;
    }
    math = MATH.has(n.name) || (n.name === "Paragraph" && n.firstChild?.name === "DisplayMath" && n.firstChild.to === n.to);
    const latex = n.name === "Paragraph" && LATEX_ONLY.test(doc.sliceString(n.from, n.to));
    paragraph = n.name === "Paragraph" && !latex;
    if (!HIDDEN.has(n.name) && !latex) blocks.push({ from: n.from, to: n.to });
    else hidden.push({ from: n.from, to: n.to, kind: KINDS[n.name] ?? "LaTeX" });
  }
  return { blocks, hidden };
}

/** Display math, as the editor parses it. */
const MATH = new Set(["DisplayMath", "MathEnvironment"]);
/** An equation's label alone. */
const LABEL_ONLY = /^\s*\{#eq:[^\s}]+\}\s*$/;

const KINDS: Record<string, string> = { FrontMatter: "front matter", LinkReference: "link", CommentBlock: "comment", LatexEnvironment: "LaTeX" };

/** The index of the block (among `previewBlocks`) that `pos` is in or comes after; -1 before the first. */
export function blockIndexAt(blocks: Block[], pos: number): number {
  let index = -1;
  for (const b of blocks) {
    if (b.from > pos) break;
    index++;
  }
  return index;
}

/** The words of a text that say what it is about, to compare a block of the text with one of the preview: lower case,
 *  of three letters or more (the marks, the numbers and the math left out). */
function wordsOf(text: string): Set<string> {
  return new Set(text.toLowerCase().match(/\p{L}{3,}/gu) ?? []);
}

/** How alike two sets of words are: the share of the smaller one in both (0 when one has none). */
function alike(a: Set<string>, b: Set<string>): number {
  if (!a.size || !b.size) return 0;
  let both = 0;
  for (const w of a) if (b.has(w)) both++;
  return both / Math.min(a.size, b.size);
}

/** The blocks of the text (`sources`, their text as typed) paired with those of the preview (`shown`, their text as
 *  read): for each source, the index of its block of the preview, or null. The two readings of the text may cut it
 *  differently (previewBlocks: CommonMark's and pandoc's; a comment one ends where the other does not): blocks are
 *  paired by their words, in order (the pairing with the most words in common), and those without words to compare
 *  (display math) by their order between two pairs, when as many are on each side. */
export function pairBlocks(sources: string[], shown: string[]): (number | null)[] {
  const a = sources.map(wordsOf);
  const b = shown.map(wordsOf);
  const [n, m] = [a.length, b.length];
  const THRESHOLD = 0.4;
  // the best score of the first i sources with the first j shown, and the step that made it
  const score = Array.from({ length: n + 1 }, () => new Float64Array(m + 1));
  const step = Array.from({ length: n + 1 }, () => new Uint8Array(m + 1));
  for (let i = 1; i <= n; i++)
    for (let j = 1; j <= m; j++) {
      let best = score[i - 1][j];
      let how = 1;
      if (score[i][j - 1] > best) [best, how] = [score[i][j - 1], 2];
      const s = alike(a[i - 1], b[j - 1]);
      if (s >= THRESHOLD && score[i - 1][j - 1] + s > best) [best, how] = [score[i - 1][j - 1] + s, 3];
      score[i][j] = best;
      step[i][j] = how;
    }
  const pairs: (number | null)[] = new Array(n).fill(null);
  for (let i = n, j = m; i > 0 && j > 0; ) {
    const how = step[i][j];
    if (how === 3) pairs[--i] = --j;
    else if (how === 1) i--;
    else j--;
  }
  // between two pairs (or an end), as many left on each side: paired in order
  let [i, j] = [0, 0];
  while (i <= n) {
    let k = i;
    while (k < n && pairs[k] === null) k++;
    const next = k < n ? (pairs[k] as number) : m;
    if (k - i === next - j) for (let x = 0; x < k - i; x++) pairs[i + x] = j + x;
    i = k + 1;
    j = next + 1;
  }
  return pairs;
}

/** How many blocks two pages have the same at their start and at their end (each block as its HTML): the blocks
 *  between are the ones to replace when the page `old` becomes `next`. */
export function sameEnds(old: readonly (string | undefined)[], next: readonly string[]): { start: number; end: number } {
  let [start, end] = [0, 0];
  while (start < old.length && start < next.length && old[start] === next[start]) start++;
  while (end < old.length - start && end < next.length - start && old[old.length - 1 - end] === next[next.length - 1 - end]) end++;
  return { start, end };
}
