// The tiles of the project bar (src/lib/project/bar.ts).

import { strict as assert } from "node:assert";
import { test } from "node:test";
import { initials, label } from "../src/lib/project/bar.ts";

test("the first letters of the first two words, in capitals", () => {
  assert.equal(initials("Ice sheet paper"), "IS");
  assert.equal(initials("egusphere-2026-1234"), "E2");
  assert.equal(initials("review"), "R");
  assert.equal(initials("  élan vital "), "ÉV");
  assert.equal(initials(""), "");
});

test("a tile says the short name when set, else the initials, smaller as it grows", () => {
  assert.deepEqual(label("Ice sheet paper", null), { lines: ["IS"], size: 13 });
  assert.deepEqual(label("Ice sheet paper", "  "), { lines: ["IS"], size: 13 });
  assert.deepEqual(label("Ice sheet paper", "GMD1"), { lines: ["GMD1"], size: 13 });
  assert.deepEqual(label("Ice sheet paper", "Review"), { lines: ["Review"], size: 13 });
  assert.deepEqual(label("Ice sheet paper", "Greenld"), { lines: ["Greenld"], size: 13 });
  assert.deepEqual(label("", null), { lines: [], size: 13 });
});

test("a long name wraps to two lines, at a break near the middle, else in halves", () => {
  assert.deepEqual(label("x", "Ice sheets"), { lines: ["Ice", "sheets"], size: 11 });
  assert.deepEqual(label("x", "ice-sheets"), { lines: ["ice-", "sheets"], size: 11 });
  assert.deepEqual(label("x", "Greenland1"), { lines: ["Green", "land1"], size: 11 });
  assert.deepEqual(label("x", "ABCDEFGH"), { lines: ["ABCD", "EFGH"], size: 11 });
  // a break that leaves a line too long is not taken
  assert.deepEqual(label("x", "a bcdefghi"), { lines: ["a bcd", "efghi"], size: 11 });
});

test("a short name holds ten letters at most", () => {
  assert.deepEqual(label("x", "Greenland1234"), { lines: ["Green", "land1"], size: 11 });
});

test("with full names, a tile says the whole name on up to three lines, broken after a space, _, - or .", async () => {
  const { fullLabel } = await import("../src/lib/project/bar.ts");
  assert.deepEqual(fullLabel("thesis", null).lines, ["thesis"]);
  assert.deepEqual(fullLabel("papers-write", null).lines, ["papers-", "write"]);
  assert.deepEqual(fullLabel("Ice sheet paper", null).lines, ["Ice sheet", "paper"]);
  assert.deepEqual(fullLabel("my_big_project_2026", null).lines, ["my_big_", "project_", "2026"]);
  // a word longer than a line in pieces; more than three lines cut
  assert.deepEqual(fullLabel("supercalifragilistic", null).lines, ["supercalifr", "agilistic"]);
  assert.deepEqual(fullLabel("a b c d e f g h i j k l m n o p q r s t u v w x y z", null).lines.length, 3);
  assert.ok(fullLabel("a b c d e f g h i j k l m n o p q r s t u v w x y z", null).lines[2].endsWith("…"));
  // a short name set wins
  assert.deepEqual(fullLabel("Ice sheet paper", "ISP").lines, ["ISP"]);
  // smaller as the longest line grows, within bounds
  assert.ok(fullLabel("abc", null).size === 12 && fullLabel("abcdefghijk", null).size >= 9);
});
