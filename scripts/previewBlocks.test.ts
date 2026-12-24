// The blocks of a text as its preview shows them (src/lib/previewBlocks.ts), as pandoc's Markdown cuts them; the
// counts below are those of pandoc 3 (`pandoc -f markdown -t html5`) on the same texts.

import { strict as assert } from "node:assert";
import { test } from "node:test";
import { commonmarkLanguage } from "@codemirror/lang-markdown";
import { Text } from "@codemirror/state";
import { paperMarkdown } from "../src/lib/editor/lang/index.ts";
import { blockIndexAt, pairBlocks, previewBlocks, sameEnds } from "../src/lib/previewBlocks.ts";

const parser = commonmarkLanguage.parser.configure(paperMarkdown);

/** The blocks of a text, as their texts. */
function blocks(text: string): string[] {
  return previewBlocks(parser.parse(text), Text.of(text.split("\n"))).map((b) => text.slice(b.from, b.to));
}

test("blocks apart, a blank line between them; comments, front matter, link definitions not shown", () => {
  const text = "---\ntitle: T\n---\n\n# One\n\nA paragraph.\n\n<!-- a note -->\n\n[x]: http://x\n\nAnother.\n";
  assert.deepEqual(blocks(text), ["# One", "A paragraph.", "Another."]);
});

test("on the next line of a paragraph, what pandoc keeps in the paragraph: one block", () => {
  for (const between of ["<!-- a note -->", "# Not a heading", "> not a quote", "- not a list", "1. not a list", "***", "$$\nx\n$$", "\\begin{equation}\nx\n\\end{equation}"]) {
    const text = `A line.\n${between}\nNext line.\n\nAfter.\n`;
    assert.deepEqual(blocks(text), [`A line.\n${between}\nNext line.`, "After."], between);
  }
});

test("a paragraph of LaTeX commands alone is not shown; one with text is", () => {
  const text = "Aa.\n\n\\clearpage\n\n\\bibliographystyle{plainnat}\n\n\\renewcommand{\\bibliography}[1]{}\n\n\\noindent Some text.\n";
  assert.deepEqual(blocks(text), ["Aa.", "\\noindent Some text."]);
});

test("fenced code ends a paragraph in pandoc too", () => {
  assert.deepEqual(blocks("A line.\n```\ncode\n```\nNext line.\n"), ["A line.", "```\ncode\n```", "Next line."]);
});

test("a comment after a blank line is apart, and the paragraph right after it is one of its own", () => {
  assert.deepEqual(blocks("A line.\n\n<!-- a note -->\nNext line.\n"), ["A line.", "Next line."]);
});

test("the thesis's case: a comment between two paragraphs without blank lines, the blocks after it in step", () => {
  const text = "To mitigate.\n<!-- a note -->\nMore work.\nWith a constraint.\n\nThe far end.\n\n<!-- one -->\n<!-- two -->\nGlobal mean temperature.\n";
  const all = blocks(text);
  assert.deepEqual(all, ["To mitigate.\n<!-- a note -->\nMore work.\nWith a constraint.", "The far end.", "Global mean temperature."]);
});

test("the block of a place: the one it is in or after", () => {
  const text = "# One\n\nA.\n\n<!-- c -->\n\nB.\n";
  const b = previewBlocks(parser.parse(text), Text.of(text.split("\n")));
  assert.equal(blockIndexAt(b, 0), 0);
  assert.equal(blockIndexAt(b, text.indexOf("A.")), 1);
  assert.equal(blockIndexAt(b, text.indexOf("<!--")), 1);
  assert.equal(blockIndexAt(b, text.indexOf("B.")), 2);
});

test("blocks paired by their words, where the two readings cut the text differently", () => {
  const sources = ["# Introduction", "First paragraph about glaciers and ice.", "$$ x = y $$", "Second paragraph on oceans and salinity."];
  // the preview has one more block (a paragraph the editor took for a comment), and the heading numbered
  const shown = ["1 Introduction", "First paragraph about glaciers and ice.", "x=y", "A stray paragraph pandoc showed.", "Second paragraph on oceans and salinity."];
  assert.deepEqual(pairBlocks(sources, shown), [0, 1, null, 4]);
  // as many without words between two pairs: in order
  assert.deepEqual(pairBlocks(["Glaciers are cold.", "$$a$$", "Oceans are deep."], ["Glaciers are cold.", "a", "Oceans are deep."]), [0, 1, 2]);
});

test("an equation's label alone in the paragraph after it is the equation's", () => {
  assert.deepEqual(blocks("$$\na = b\n$$\n\n{#eq:x}\n\nText.\n"), ["$$\na = b\n$$\n\n{#eq:x}", "Text."]);
  // with text after it, a paragraph of its own
  assert.deepEqual(blocks("$$\na = b\n$$\n\n{#eq:x}\nwhere a.\n"), ["$$\na = b\n$$", "{#eq:x}\nwhere a."]);
});

test("a click on a rendered word finds it in the source by the words around it", async () => {
  const { placeOf } = await import("../src/lib/editor/rendered.ts");
  const src = "The *model* runs. The **model** fails here [@a2020].";
  assert.equal(placeOf(src, "model", ["the"], ["runs"]), src.indexOf("model"));
  assert.equal(placeOf(src, "model", ["the"], ["fails", "here"], 2), src.lastIndexOf("model") + 2);
  assert.equal(placeOf(src, "absent", [], []), null);
});

test("the blocks two pages share at their start and end: those between are replaced", () => {
  assert.deepEqual(sameEnds(["a", "b", "c", "d"], ["a", "b", "X", "d"]), { start: 2, end: 1 });
  assert.deepEqual(sameEnds(["a", "b"], ["a", "b"]), { start: 2, end: 0 });
  // a block added, a block taken out, the same block twice
  assert.deepEqual(sameEnds(["a", "c"], ["a", "b", "c"]), { start: 1, end: 1 });
  assert.deepEqual(sameEnds(["a", "b", "c"], ["a", "c"]), { start: 1, end: 1 });
  assert.deepEqual(sameEnds(["a", "a"], ["a", "a", "a"]), { start: 2, end: 0 });
  assert.deepEqual(sameEnds([], ["a"]), { start: 0, end: 0 });
  // a block the page did not make (no HTML kept for it) is not the same as any
  assert.deepEqual(sameEnds([undefined, "b"], ["a", "b"]), { start: 0, end: 1 });
});
