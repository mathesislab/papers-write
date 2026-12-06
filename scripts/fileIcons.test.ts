// The icons of the file tree's files (src/lib/project/fileIcons.ts).

import { strict as assert } from "node:assert";
import { test } from "node:test";
import {
  FILE_ICONS,
  fileIcon,
  fileKind,
} from "../src/lib/project/fileIcons.ts";

test("a file's icon comes from its extension, whatever its case, else from its name", () => {
  assert.equal(fileIcon("paper.md"), "markdown");
  assert.equal(fileIcon("Main.TEX"), "latex");
  assert.equal(fileIcon("references.bib"), "lines");
  assert.equal(fileIcon("requirements.txt"), "lines");
  assert.equal(fileIcon("article.pdf"), "pdf");
  assert.equal(fileIcon("Makefile"), "config");
  assert.equal(fileIcon("page.html"), "html");
  assert.equal(fileIcon("write.toml"), "config");
});

test("the files one edits or looks at stand out, the others are quiet", () => {
  assert.equal(fileKind("paper.md")[1], "edit");
  assert.equal(fileKind("figure.png")[1], "view");
  assert.equal(fileKind("main.pdf")[1], "view");
  assert.equal(fileKind("main.log")[1], "quiet");
  assert.equal(fileKind("agu.cls")[1], "quiet");
  assert.deepEqual(fileKind("main.aux"), ["latex", "quiet"]);
  assert.deepEqual(fileKind("main.synctex.gz"), ["latex", "quiet"]);
  assert.deepEqual(fileKind("main.run.xml"), ["latex", "quiet"]);
  assert.deepEqual(fileKind("main.log"), ["lines", "quiet"]);
  assert.deepEqual(fileKind("settings.json"), ["config", "quiet"]);
  assert.deepEqual(fileKind("run.sh"), ["shell", "quiet"]);
  assert.deepEqual(fileKind("data.csv"), ["table", "quiet"]);
  assert.deepEqual(fileKind("slides.html"), ["html", "view"]);
  assert.equal(fileKind("Makefile")[1], "quiet");
});

test("a file of no known kind, or a name that is only an extension, is a quiet dot", () => {
  assert.deepEqual(fileKind("S0012821X05005996.xyz"), ["other", "quiet"]);
  assert.equal(fileIcon(".md"), "other");
  assert.equal(fileIcon("notes"), "other");
});

test("every icon has a drawing", () => {
  for (const drawing of Object.values(FILE_ICONS))
    assert.match(drawing, /<path|<circle|<polyline/);
});
