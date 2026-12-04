// Slides (src/lib/editor/slides.ts): which texts are decks, and where their slides start, as Quarto and Marp count.

import { strict as assert } from "node:assert";
import { test } from "node:test";
import { markdown } from "@codemirror/lang-markdown";
import { EditorState } from "@codemirror/state";
import { parsed } from "./parsed.ts";
import { MARP_DIRECTIVE, deckOf, marpImage, slideCount, slidesOf } from "../src/lib/editor/slides.ts";
import { paperMarkdown } from "../src/lib/editor/lang/index.ts";

const md = (doc: string) => parsed(EditorState.create({ doc, extensions: [markdown({ extensions: paperMarkdown })] }));
/** The first line of each slide, with its number. */
const slides = (doc: string) => {
  const state = md(doc);
  return slidesOf(state).map((s) => [s.number, state.doc.lineAt(s.from).text]);
};

test("the front matter makes a deck: Quarto's and pandoc's slide formats, Marp", () => {
  assert.equal(deckOf("format: revealjs"), "headings");
  assert.equal(deckOf("title: x\nformat:\n  revealjs:\n    theme: dark\n  pdf: default"), "headings");
  assert.equal(deckOf("output: beamer_presentation"), null);
  assert.equal(deckOf("format: beamer"), "headings");
  // an extension's format (Quarto: the extension's name before it)
  assert.equal(deckOf("format:\n  talk-revealjs:\n    theme: [default, talk.scss]\ntitle-logos:\n  - x"), "headings");
  assert.equal(deckOf("format: acme-revealjs"), "headings");
  assert.equal(deckOf("format: myrevealjs"), null);
  assert.equal(deckOf("marp: true\ntheme: gaia"), "rules");
  assert.equal(deckOf("format: pdf"), null);
  assert.equal(deckOf("format:\n  html: default"), null);
});

test("Quarto: a title slide, then one at each heading of level 1 or 2 and each rule not right before one", () => {
  const doc = "---\ntitle: Talk\nformat: revealjs\n---\n\n# Part\n\n## One\n\ntext\n\n### not a slide\n\n---\n\nmore\n\n---\n\n## Two\n\n```\n## in code\n```\n";
  assert.deepEqual(slides(doc), [
    [2, "# Part"],
    [3, "## One"],
    [4, "---"],
    [5, "## Two"],
  ]);
  assert.deepEqual(slideCount(doc), { deck: "headings", first: 2 });
  assert.deepEqual(slides("---\nformat: revealjs\n---\n\n## One\n"), [[1, "## One"]]);
});

test("Marp: a slide from the first line of text, then one at each rule; headings make none", () => {
  const doc = "---\nmarp: true\n---\n\n# Title\n\n---\n\n## One\n\ntext\n\n---\n\n## Two\n";
  assert.deepEqual(slides(doc), [
    [1, "# Title"],
    [2, "---"],
    [3, "---"],
  ]);
  assert.deepEqual(slideCount(doc), { deck: "rules", first: 1 });
});

test("a paper is no deck: no slides", () => {
  assert.deepEqual(slides("---\ntitle: Paper\n---\n\n# Intro\n\n---\n"), []);
});

test("Marp's image keywords: size, background; the rest is no caption", () => {
  assert.deepEqual(marpImage("bg left:40% w:300"), { background: true, width: "300px", side: "left", split: "40%" });
  assert.deepEqual(marpImage("bg right"), { background: true, side: "right", split: "50%" });
  assert.deepEqual(marpImage("h:10em a map"), { background: false, height: "10em" });
  assert.deepEqual(marpImage("A plain alt"), { background: false });
});

test("Marp's directives are comments of a key and a value", () => {
  assert.ok(MARP_DIRECTIVE.test("<!-- _class: lead -->"));
  assert.ok(MARP_DIRECTIVE.test("  <!-- paginate: true -->"));
  assert.ok(!MARP_DIRECTIVE.test("<!-- a plain comment -->"));
});
