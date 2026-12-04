// Suggest mode: the user's typing as their own suggestions, held in the editor's text as Word tracks changes
// (src/lib/editor/review/suggest.ts, own.ts, held.ts).

import { strict as assert } from "node:assert";
import { test } from "node:test";
import { EditorState, type TransactionSpec } from "@codemirror/state";
import { history, redo, undo } from "@codemirror/commands";
import { EMPTY, fileChange, fileTextOf, heldOf, holdEffect, holding, runs, type Held } from "../src/lib/editor/review/held.ts";
import { planEdit, type Edit } from "../src/lib/editor/review/suggest.ts";
import { setItems } from "../src/lib/editor/review/overlay.ts";
import { setMode } from "../src/lib/editor/review/mode.ts";
import { Sender, ownField, ownNow } from "../src/lib/editor/review/own.ts";
import { accept, itemsAt, review } from "../src/lib/editor/review/review.ts";
import type { ReviewItem } from "../src/lib/editor/review/types.ts";

const TEXT = "the grounding line retreats rapidly";

// ---- the plan of an edit, on the text and its marks

/** The edits planned and applied one after the other: the editor's text, the file's, the marks and the cursor. */
function run(text: string, held: Held, ...edits: Edit[]) {
  let state = EditorState.create({ doc: text, extensions: holding });
  state = state.update({ effects: holdEffect.of({ ins: [...held.ins], del: [...held.del], next: held.next }) }).state;
  let cursor = 0;
  for (const e of edits) {
    const plan = planEdit(state.doc.toString(), heldOf(state), e);
    state = state.update({ changes: plan.changes, effects: holdEffect.of(plan.hold) }).state;
    cursor = plan.cursor;
  }
  const h = heldOf(state);
  const slice = (s: { from: number; to: number }) => state.sliceDoc(s.from, s.to);
  return { text: state.doc.toString(), file: fileTextOf(state), ins: h.ins.map(slice), del: h.del.map(slice), cursor, held: h };
}

const type = (at: number, insert: string): Edit => ({ type: "replace", from: at, to: at, insert });
const back = (at: number, size = 1): Edit => ({ type: "back", at, size });
const del = (at: number, size = 1): Edit => ({ type: "forward", at, size });

test("typing at a point: the text there, inserted; the cursor after it", () => {
  const r = run(TEXT, EMPTY, type(4, "new "));
  assert.equal(r.text, "the new grounding line retreats rapidly");
  assert.equal(r.file, TEXT);
  assert.deepEqual(r.ins, ["new "]);
  assert.equal(r.cursor, 8);
});

test("inside one's own inserted text: typed into and Backspaced as any text", () => {
  // "\mathrm{" suggested, then edited in its middle
  const r = run(TEXT, EMPTY, type(4, "\\mathrm{"), type(7, "X"), back(8), back(7));
  assert.equal(r.text, "the \\mthrm{grounding line retreats rapidly");
  assert.deepEqual(r.ins, ["\\mthrm{"]);
  assert.equal(r.cursor, 6);
  assert.equal(r.file, TEXT);
});

test("Backspace over the file's text strikes it, the cursor before; again, past the struck text", () => {
  const r = run(TEXT, EMPTY, back(35), back(34));
  assert.equal(r.text, TEXT);
  assert.deepEqual(r.del, ["ly"]);
  assert.equal(r.cursor, 33);
  // from after the struck text: the character before it
  const again = run(TEXT, r.held, back(35));
  assert.deepEqual(again.del, ["dly"]);
  assert.equal(again.cursor, 32);
});

test("Delete strikes forward, the cursor after", () => {
  const r = run(TEXT, EMPTY, del(0), del(1));
  assert.deepEqual(r.del, ["th"]);
  assert.equal(r.cursor, 2);
});

test("a selection replaced: its text struck, what is typed after it, one suggestion", () => {
  const r = run(TEXT, EMPTY, { type: "replace", from: 19, to: 27, insert: "retreat" });
  assert.equal(r.text, "the grounding line retreatsretreat rapidly");
  assert.deepEqual(r.del, ["retreats"]);
  assert.deepEqual(r.ins, ["retreat"]);
  assert.equal(r.cursor, 34);
  assert.equal(runs(r.held).length, 1);
});

test("typing inside struck text: in it, the struck text either side, one suggestion", () => {
  const r = run(TEXT, EMPTY, { type: "replace", from: 4, to: 13, insert: "" }, type(8, "X"));
  assert.equal(r.text, "the grouXnding line retreats rapidly");
  assert.deepEqual(r.del, ["grou", "nding"]);
  assert.deepEqual(r.ins, ["X"]);
  assert.equal(runs(r.held).length, 1);
});

test("a selection over inserted and file's text: the inserted text goes, the file's is struck", () => {
  const first = run(TEXT, EMPTY, type(4, "new "));
  const r = run(first.text, first.held, { type: "replace", from: 2, to: 10, insert: "" });
  assert.equal(r.text, TEXT);
  assert.deepEqual(r.ins, []);
  assert.deepEqual(r.del, ["e gr"]);
});

// ---- in the editor's state

const handlers = { me: "jane-doe", suggest: async () => "jane-doe-1", withdraw: async () => {} };

function item(id: string, from: number, to: number, replacement: string, author = "Jane Doe"): ReviewItem {
  return {
    id,
    kind: "suggestion",
    author,
    record: { id, kind: "suggestion", time: "2026-11-05T14:00:00Z", insert: replacement },
    thread: [],
    state: "open",
    at: { from, to },
    status: { type: "exact" },
    replacement,
  };
}

function editor(mode: "edit" | "suggest" = "suggest", doc = TEXT) {
  let state = EditorState.create({ doc, extensions: [history(), review(handlers)] });
  const view = {
    get state() {
      return state;
    },
    dispatch: (spec: TransactionSpec) => void (state = state.update(spec).state),
  };
  view.dispatch({ effects: setMode.of(mode) });
  return {
    view,
    go: view.dispatch,
    get state() {
      return state;
    },
    own: () => ownNow(state).map(({ from, to, insert }) => ({ from, to, insert })),
    file: () => fileTextOf(state),
  };
}

test("in suggest mode what is typed is in the editor's text, the file's text as it was", () => {
  const ed = editor();
  ed.go({ selection: { anchor: 4 } });
  ed.go({ changes: { from: 4, insert: "x" }, userEvent: "input.type" });
  ed.go({ changes: { from: 5, insert: "y" }, userEvent: "input.type" });
  assert.equal(ed.state.doc.toString(), "the xygrounding line retreats rapidly");
  assert.equal(ed.file(), TEXT);
  assert.deepEqual(ed.own(), [{ from: 4, to: 4, insert: "xy" }]);
  assert.equal(ed.state.selection.main.head, 6);
  // the app's own changes go through
  ed.go({ changes: { from: 0, insert: "> " } });
  assert.equal(ed.file(), `> ${TEXT}`);
  assert.deepEqual(ed.own(), [{ from: 6, to: 6, insert: "xy" }]);
});

test("Backspace in suggest mode: struck, the file's text as it was", () => {
  const ed = editor();
  ed.go({ selection: { anchor: 35 } });
  ed.go({ changes: { from: 34, to: 35 }, userEvent: "delete.backward" });
  ed.go({ changes: { from: 33, to: 34 }, userEvent: "delete.backward" });
  assert.equal(ed.state.doc.toString(), TEXT);
  assert.deepEqual(ed.own(), [{ from: 33, to: 35, insert: "" }]);
  assert.equal(ed.state.selection.main.head, 33);
});

test("typed back to the text it struck: the suggestion goes", () => {
  const ed = editor();
  ed.go({ selection: { anchor: 35 } });
  ed.go({ changes: { from: 34, to: 35 }, userEvent: "delete.backward" });
  ed.go({ selection: { anchor: 35 } });
  ed.go({ changes: { from: 35, insert: "y" }, userEvent: "input.type" });
  assert.equal(ed.state.doc.toString(), TEXT);
  assert.deepEqual(ed.own(), []);
});

test("someone else's items placed on the editor's text; typing in their range suggests on the text beneath", () => {
  const ed = editor();
  ed.go({ selection: { anchor: 4 } });
  ed.go({ changes: { from: 4, insert: "new " }, userEvent: "input.type" });
  // of the file's text: "retreats" at 19
  ed.go({ effects: setItems.of([item("joe-1", 19, 27, "retreat", "Joe")]) });
  assert.deepEqual(
    itemsAt(ed.state, 25).map((i) => [i.id, i.at]),
    [["joe-1", { from: 23, to: 31 }]],
  );
  ed.go({ selection: { anchor: 26 } });
  ed.go({ changes: { from: 26, insert: "x" }, userEvent: "input.type" });
  assert.deepEqual(ed.own(), [
    { from: 4, to: 4, insert: "new " },
    { from: 22, to: 22, insert: "x" },
  ]);
});

test("the user's own items from the app are put into the text, typed into, and kept as typed", () => {
  const ed = editor();
  ed.go({ effects: setItems.of([item("jane-doe-3", 4, 4, "new ")]) });
  assert.equal(ed.state.doc.toString(), "the new grounding line retreats rapidly");
  assert.equal(ed.file(), TEXT);
  ed.go({ selection: { anchor: 6 } });
  ed.go({ changes: { from: 6, insert: "!" }, userEvent: "input.type" });
  assert.deepEqual(ed.own(), [{ from: 4, to: 4, insert: "ne!w " }]);
  // the app's items again (before the change was sent): the one typed into is kept as typed
  ed.go({ effects: setItems.of([item("jane-doe-3", 4, 4, "new ")]) });
  assert.deepEqual(ed.own(), [{ from: 4, to: 4, insert: "ne!w " }]);
  assert.deepEqual(
    itemsAt(ed.state, 5).map((i) => [i.id, i.replacement]),
    [["jane-doe-3", "ne!w "]],
  );
});

test("the user's item accepted or gone from the app: taken out of the text", () => {
  const ed = editor();
  ed.go({ effects: setItems.of([item("jane-doe-3", 4, 4, "new "), item("jane-doe-4", 28, 35, "")]) });
  assert.equal(ed.state.doc.toString(), "the new grounding line retreats rapidly");
  ed.go({ effects: setItems.of([{ ...item("jane-doe-3", 4, 4, "new "), state: "accepted" }, item("jane-doe-4", 28, 35, "")]) });
  assert.equal(ed.state.doc.toString(), TEXT);
  assert.deepEqual(ed.own(), [{ from: 28, to: 35, insert: "" }]);
  ed.go({ effects: setItems.of([]) });
  assert.deepEqual(ed.own(), []);
  assert.deepEqual(heldOf(ed.state).del, []);
});

test("undo and redo in suggest mode: the editor's, the marks with the text", () => {
  const ed = editor();
  ed.go({ selection: { anchor: 4 } });
  ed.go({ changes: { from: 4, insert: "abc" }, userEvent: "input.type" });
  ed.go({ selection: { anchor: 38 } });
  ed.go({ changes: { from: 37, to: 38 }, userEvent: "delete.backward" });
  assert.deepEqual(ed.own(), [
    { from: 4, to: 4, insert: "abc" },
    { from: 34, to: 35, insert: "" },
  ]);
  undo(ed.view as never);
  assert.deepEqual(ed.own(), [{ from: 4, to: 4, insert: "abc" }]);
  undo(ed.view as never);
  assert.deepEqual(ed.own(), []);
  assert.equal(ed.state.doc.toString(), TEXT);
  redo(ed.view as never);
  redo(ed.view as never);
  assert.deepEqual(ed.own(), [
    { from: 4, to: 4, insert: "abc" },
    { from: 34, to: 35, insert: "" },
  ]);
});

test("in edit mode typing edits the file, and the suggestions move with it; inside inserted text, more of it", () => {
  const ed = editor("edit");
  ed.go({ effects: setItems.of([item("jane-doe-3", 19, 27, "retreat")]) });
  ed.go({ changes: { from: 0, insert: "> " }, userEvent: "input.type" });
  assert.equal(ed.file(), `> ${TEXT}`);
  assert.deepEqual(ed.own(), [{ from: 21, to: 29, insert: "retreat" }]);
  // "> the grounding line retreatsretreat rapidly": inside the inserted "retreat"
  ed.go({ changes: { from: 33, insert: "e" }, userEvent: "input.type" });
  assert.deepEqual(ed.own(), [{ from: 21, to: 29, insert: "retreeat" }]);
});

test("the file read again: the suggestions where it did not change kept, none withdrawn", () => {
  const ed = editor();
  // as editor.ts replaceText
  const replaceText = (view: typeof ed.view, text: string) => {
    const changes = fileChange(view.state, text);
    if (changes) view.dispatch({ changes });
  };
  ed.go({ effects: setItems.of([item("jane-doe-3", 4, 4, "new ")]) });
  replaceText(ed.view as never, `${TEXT}.`);
  assert.equal(ed.file(), `${TEXT}.`);
  assert.equal(ed.state.doc.toString(), "the new grounding line retreats rapidly.");
  // changed before it: kept after the change
  replaceText(ed.view as never, `> ${TEXT}.`);
  assert.deepEqual(ed.own(), [{ from: 6, to: 6, insert: "new " }]);
  // changed across it: it is lost, not withdrawn, till the app's items have it again
  replaceText(ed.view as never, "> theXrounding line retreats rapidly.");
  assert.equal(ed.file(), "> theXrounding line retreats rapidly.");
  assert.deepEqual(ed.own(), []);
  assert.deepEqual([...ed.state.field(ownField).lost], [1]);
  ed.go({ effects: setItems.of([item("jane-doe-3", 6, 6, "new ")]) });
  assert.deepEqual(ed.own(), [{ from: 6, to: 6, insert: "new " }]);
  assert.deepEqual([...ed.state.field(ownField).lost], []);
});

test("sent to the app 400 ms after the last change, of the file's text; changes while a new one's id is awaited go after, with it", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const calls: string[] = [];
  let answer: (id: string) => void = () => {};
  const app = {
    me: "jane-doe",
    suggest: (s: { id?: string; from: number; to: number; insert: string }) => {
      calls.push(`suggest ${s.id ?? "new"} ${s.from}-${s.to} ${JSON.stringify(s.insert)}`);
      return new Promise<string>((resolve) => (answer = resolve));
    },
    withdraw: async (id: string) => void calls.push(`withdraw ${id}`),
  };
  let state = EditorState.create({ doc: TEXT, extensions: review(app) });
  const sender = new Sender(() => state, (spec) => go(spec));
  const go = (spec: TransactionSpec) => {
    const before = state;
    state = state.update(spec).state;
    sender.update(before);
  };
  const settle = async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  };
  go({ effects: setMode.of("suggest"), selection: { anchor: 4 } });
  go({ changes: { from: 4, insert: "a" }, userEvent: "input.type" });
  t.mock.timers.tick(300);
  go({ changes: { from: 5, insert: "b" }, userEvent: "input.type" });
  t.mock.timers.tick(300);
  assert.deepEqual(calls, []);
  t.mock.timers.tick(100);
  assert.deepEqual(calls, ['suggest new 4-4 "ab"']);
  // typed on while the app writes it: not a second new one
  go({ changes: { from: 6, insert: "c" }, userEvent: "input.type" });
  t.mock.timers.tick(400);
  assert.equal(calls.length, 1);
  answer("jane-doe-1");
  await settle();
  t.mock.timers.tick(400);
  assert.deepEqual(calls, ['suggest new 4-4 "ab"', 'suggest jane-doe-1 4-4 "abc"']);
  // the app gives a new id for the edited one; typed away, that one is withdrawn
  answer("jane-doe-2");
  await settle();
  for (let i = 7; i > 4; i--) go({ selection: { anchor: i }, changes: { from: i - 1, to: i }, userEvent: "delete.backward" });
  t.mock.timers.tick(400);
  await settle();
  assert.deepEqual(calls.slice(2), ["withdraw jane-doe-2"]);
  assert.deepEqual(ownNow(state), []);
  assert.deepEqual([...state.field(ownField).ids], []);
});

test("a suggestion accepted: its text put in as an edit, in suggest mode too, and no longer shown", () => {
  const ed = editor();
  ed.go({ effects: setItems.of([item("joe-1", 19, 27, "retreat", "Joe"), item("jane-doe-2", 4, 4, "new ")]) });
  assert.equal(accept(ed.view as never, item("joe-1", 19, 27, "retreat", "Joe")), true);
  assert.equal(ed.file(), "the grounding line retreat rapidly");
  assert.deepEqual(itemsAt(ed.state, 24), []);
  // one of the user's own, held in the text: its inserted text the file's
  assert.equal(accept(ed.view as never, item("jane-doe-2", 0, 0, "new ")), true);
  assert.equal(ed.file(), "the new grounding line retreat rapidly");
  assert.equal(ed.state.doc.toString(), "the new grounding line retreat rapidly");
  assert.deepEqual(ed.own(), []);
});
