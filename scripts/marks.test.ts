// The marks Live Preview hides in a block shown as typed (src/lib/editor/marks.ts).

import { strict as assert } from "node:assert";
import { test } from "node:test";
import { commonmarkLanguage } from "@codemirror/lang-markdown";
import { Text } from "@codemirror/state";
import { paperMarkdown } from "../src/lib/editor/lang/index.ts";
import { marksIn } from "../src/lib/editor/marks.ts";

const parser = commonmarkLanguage.parser.configure(paperMarkdown);

/** The text as shown with the cursor at `cursor` (none: -1): what is hidden taken out. */
function shown(text: string, cursor = -1): string {
  const selection = cursor < 0 ? [] : [{ from: cursor, to: cursor }];
  const { hide } = marksIn(parser.parse(text), Text.of(text.split("\n")), selection, 0, text.length);
  let out = "";
  let at = 0;
  for (const h of hide) {
    if (h.from < at) continue;
    out += text.slice(at, h.from);
    at = h.to;
  }
  return out + text.slice(at);
}

test("emphasis, code, links and escapes without their marks", () => {
  assert.equal(shown("An *old* and **new** `x_1` idea."), "An old and new x_1 idea.");
  assert.equal(shown("See [the site](https://example.org/a/long/path \"T\") and <https://x.org>."), "See the site and https://x.org.");
  assert.equal(shown("See [the site][site] there."), "See the site there.");
  assert.equal(shown("A \\* star and 3 \\< 4."), "A * star and 3 < 4.");
  assert.equal(shown("**bold *both* x**"), "bold both x");
});

test("the construct the cursor touches keeps its marks, the others not", () => {
  const text = "An *old* and **new** idea.";
  assert.equal(shown(text, 5), "An *old* and new idea.");
  assert.equal(shown(text, 3), "An *old* and new idea.");
  assert.equal(shown(text, 8), "An *old* and new idea.");
  assert.equal(shown(text, 10), "An old and new idea.");
  assert.equal(shown("**bold *both* x**", 9), "**bold *both* x**");
  assert.equal(shown("**bold *both* x**", 3), "**bold both x**");
  assert.equal(shown("See [the site](https://example.org) now.", 6), "See [the site](https://example.org) now.");
});

test("a heading without its marks and attributes, but with the cursor on its line", () => {
  const text = "## Methods and *data* {#sec:methods}\n\nText.\n";
  assert.equal(shown(text), "Methods and data\n\nText.\n");
  assert.equal(shown(text, 10), "## Methods and data {#sec:methods}\n\nText.\n");
  assert.equal(shown("# Closed #\n"), "Closed\n");
  const { headings } = marksIn(parser.parse(text), Text.of(text.split("\n")), [], 0, text.length);
  assert.deepEqual(headings, [{ at: 0, level: 2 }]);
});

test("left as typed: spans, footnotes, citations, math, figures, tables", () => {
  for (const text of [
    "A [span]{.smallcaps} and a note[^1].",
    "As shown [@smith2020, p. 3] and @doe2021.",
    "So $a*b*c$ and $x_1$.",
    "![A *figure*](fig/a.pdf){#fig:a width=80%}",
    "| a | *b* |\n|---|-----|\n| 1 | `2` |",
  ])
    assert.equal(shown(text), text);
});
