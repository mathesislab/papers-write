// Suggest mode, as a pure function: what the user's typing does to the editor's text and its marks (held.ts), as
// Word tracks changes. What is typed goes into the text, marked inserted; what is deleted of the file's text stays,
// struck; what is deleted of inserted text goes. The editor (own.ts) plans each change of a transaction so and applies
// the plan; tested in scripts/suggest.test.ts.
//
// - Typing at a point: the text there, inserted (inside one's own inserted text, more of it; inside struck text, in
//   it). The cursor after it.
// - A selection replaced (or deleted): its file's text struck, its inserted text gone, what is typed after it.
// - Backspace: the character before struck (inserted: gone), the cursor before it; struck text before the cursor is
//   passed over, the character before it struck. Delete the same forward, the cursor after it.
// - What is marked and touches is one suggestion (held.ts `runs`), under the least key of its marks; what is newly
//   marked takes the key of the suggestion it touches, else a new one.

import { ChangeSet, findClusterBreak } from "@codemirror/state";
import { runs, type Held, type Hold, type Range, type Span } from "./held.ts";

/** What the user did, read from a change of the text the editor was asked to make (positions of the editor's text). */
export type Edit =
  /** typing, pasting, dropping, or a selection replaced or deleted: [from, to] of the text replaced by `insert` */
  | { type: "replace"; from: number; to: number; insert: string }
  /** Backspace with the cursor at `at`: CodeMirror would delete `size` code units before it (more than a character:
   *  a word or to the start of the line, ⌥⌫ ⌘⌫) */
  | { type: "back"; at: number; size: number }
  /** Delete with the cursor at `at`, `size` code units after it */
  | { type: "forward"; at: number; size: number };

/** What an edit does: the changes of the text (positions before them), the marks set (positions after them), and
 *  where the cursor goes (after them). */
export type Plan = { changes: { from: number; to: number; insert: string }[]; hold: Hold; cursor: number };

/** The span holding the character before `pos`, or after it. */
const before = (spans: readonly Span[], pos: number) => spans.find((s) => s.from < pos && pos <= s.to);
const after = (spans: readonly Span[], pos: number) => spans.find((s) => s.from <= pos && pos < s.to);

/** The key of the suggestion that [from, to] touches, else none. */
function keyAt(held: Held, from: number, to: number): number | undefined {
  const touched = runs(held).filter((r) => r.to >= from && r.from <= to);
  return touched.length ? Math.min(...touched.map((r) => r.key)) : undefined;
}

/** What `edit` does to the editor's `text` and its marks `held`. */
export function planEdit(text: string, held: Held, edit: Edit): Plan {
  // the range taken out, and the text typed (put at its end)
  let from: number;
  let to: number;
  let insert = "";
  let back = false;
  if (edit.type === "replace") {
    ({ from, to, insert } = edit);
  } else if (edit.type === "back") {
    // struck text before the cursor is passed over: the character before it is the one struck
    let at = edit.at;
    for (let s = before(held.del, at); s; s = before(held.del, at)) at = s.from;
    const size = at === edit.at ? edit.size : at - findClusterBreak(text, at, false);
    [from, to, back] = [Math.max(0, at - size), at, true];
  } else {
    let at = edit.at;
    for (let s = after(held.del, at); s; s = after(held.del, at)) at = s.to;
    const size = at === edit.at ? edit.size : findClusterBreak(text, at, true) - at;
    [from, to] = [at, Math.min(text.length, at + size)];
  }
  const key = keyAt(held, from, to) ?? held.next;
  const next = Math.max(held.next, key + 1);

  // of the range: inserted text goes, the file's text is struck
  const changes: Plan["changes"] = [];
  const kept: Range[] = [];
  let at = from;
  for (const s of held.ins.filter((s) => s.to > from && s.from < to)) {
    const [a, b] = [Math.max(s.from, from), Math.min(s.to, to)];
    if (a > at) kept.push({ from: at, to: a });
    changes.push({ from: a, to: b, insert: "" });
    at = b;
  }
  if (to > at) kept.push({ from: at, to });
  if (insert) changes.push({ from: to, to, insert });
  const set = ChangeSet.of(changes, text.length);

  const del = kept.map((r) => ({ from: set.mapPos(r.from, 1), to: set.mapPos(r.to, -1), key }));
  const typed = set.mapPos(to, -1);
  const ins = insert ? [{ from: typed, to: typed + insert.length, key }] : [];
  const cursor = insert ? typed + insert.length : back ? set.mapPos(from, -1) : from === to ? from : set.mapPos(to, 1);
  return { changes, hold: { ins, del, next }, cursor };
}
