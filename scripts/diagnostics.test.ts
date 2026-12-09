// The pure parts of the diagnostics (src/lib/editor/diagnostics.ts): labels not defined, labels defined twice, the keys cited.

import { strict as assert } from "node:assert";
import { test } from "node:test";
import { markdown } from "@codemirror/lang-markdown";
import { parsed } from "./parsed.ts";
import { EditorState } from "@codemirror/state";
import { citationKeys, labelProblems } from "../src/lib/editor/diagnostics.ts";
import { paperMarkdown, tex } from "../src/lib/editor/lang/index.ts";

const make = (doc: string, latex = false) => {
  const state = EditorState.create({ doc, extensions: [latex ? tex : markdown({ extensions: paperMarkdown })] });
  return parsed(state);
};
const texts = (doc: string, latex = false) => labelProblems(make(doc, latex)).map((p) => [doc.slice(p.from, p.to), p.message]);

test("a reference to a label the document does not define", () => {
  const doc = "# A {#sec:a}\n\n![Loop](l.png){#fig:loop}\n\nSee @fig:loop, @sec:a and @fig:nope [@eq:gone].\n";
  assert.deepEqual(texts(doc), [
    ["fig:nope", "no label fig:nope in the document"],
    ["eq:gone", "no label eq:gone in the document"],
  ]);
  assert.deepEqual(texts("# A {#sec:a}\n\nSee @sec:a.\n"), []);
});

test("Quarto's references and the labels of code cells", () => {
  const doc = "![Loop](l.png){#fig-loop}\n\n```{julia}\n#| label: fig-run\nplot(x)\n```\n\nSee @fig-loop, @fig-run and @fig-nope.\n";
  assert.deepEqual(texts(doc), [["fig-nope", "no label fig-nope in the document"]]);
  assert.deepEqual(texts("```{r}\n#| label: fig-a\n```\n\n![A](a.png){#fig-a}\n"), [
    ["fig-a", "label fig-a is defined more than once"],
    ["fig-a", "label fig-a is defined more than once"],
  ]);
});

test("labels in math environments and in LaTeX", () => {
  assert.deepEqual(texts("\\begin{equation}\n x \\label{eq:x}\n\\end{equation}\n\nSee \\ref{eq:x} and \\eqref{eq:y}.\n"), [["eq:y", "no label eq:y in the document"]]);
  assert.deepEqual(texts("\\label{a}\n\\ref{a} \\ref{b,a} % \\ref{c}\n", true), [["b", "no label b in the document"]]);
});

test("a LaTeX file that takes files in: the labels of those files count as defined", () => {
  const doc = "\\input{part}\n\\label{a}\n\\ref{a} \\ref{b} \\ref{c}\n";
  const problems = (included: string[]) => labelProblems(make(doc, true), included).map((p) => doc.slice(p.from, p.to));
  assert.deepEqual(problems([]), ["b", "c"]);
  assert.deepEqual(problems(["b"]), ["c"]);
  assert.deepEqual(problems(["b", "c", "x"]), []);
  // a label of an included file does not make the text's own a duplicate, nor hide a real one
  assert.deepEqual(labelProblems(make("\\label{a}\n\\label{a}\n", true), ["a"]).length, 2);
  assert.deepEqual(labelProblems(make("\\label{a}\n", true), ["a"]), []);
});

test("a label defined twice is underlined at both", () => {
  const doc = "# A {#sec:a}\n\n# B {#sec:a}\n\n![x](x.png){#fig:x}\n";
  assert.deepEqual(texts(doc), [
    ["sec:a", "label sec:a is defined more than once"],
    ["sec:a", "label sec:a is defined more than once"],
  ]);
  assert.deepEqual(texts("\\label{x} \\label{x}\n", true).length, 2);
});

test("the citation keys, where they are", () => {
  const doc = "As [@a2020; @b2021, p. 3] and @c2022 show, @fig:x and me@example.org; \\cite{d,e}.";
  const state = make(doc);
  assert.deepEqual(
    citationKeys(state).map((k) => k.key),
    ["a2020", "b2021", "c2022", "d", "e"],
  );
  const [first] = citationKeys(state);
  assert.equal(doc.slice(first.from, first.to), "a2020");
  assert.deepEqual(citationKeys(make("\\cite{p,q} \\citep[see]{r}", true)).map((k) => k.key), ["p", "q", "r"]);
});

test("a figure without a label written has one from its file's name, as texmark gives it", () => {
  const doc = "![A](/images/sat-ano.png)\n\n![B](b.png){width=50%}\n\n![C](c.png){#fig:own}\n\nSee \\ref{fig:sat-ano}, @fig:b, @fig:c and @fig:own.\n";
  assert.deepEqual(texts(doc), [["fig:c", "no label fig:c in the document"]]);
  // an image within a paragraph is no figure
  assert.deepEqual(texts("Text ![A](a.png) more.\n\nSee @fig:a.\n"), [["fig:a", "no label fig:a in the document"]]);
});
