// The user's suggestions held in the editor's text (src/lib/editor/review/held.ts): the marks, the file's text and
// positions, the runs, and the marks through changes, undo and redo.

import { strict as assert } from "node:assert";
import { test } from "node:test";
import { EditorState, type TransactionSpec } from "@codemirror/state";
import { history, redo, undo } from "@codemirror/commands";
import { applyHold, EMPTY, fileTextOf, heldOf, holdEffect, holding, ownOf, runs, toEditor, toFile, type Held } from "../src/lib/editor/review/held.ts";

// the file: "the grounding line retreats"; the user inserts "new " at 4 and replaces "retreats" by "retreat"
const DOC = "the new grounding line retreatsretreat";
const HELD: Held = applyHold(EMPTY, { ins: [{ from: 4, to: 8, key: 1 }, { from: 31, to: 38, key: 2 }], del: [{ from: 23, to: 31, key: 2 }], next: 3 });

function editor(doc = DOC, held = HELD) {
  let state = EditorState.create({ doc, extensions: [history(), holding] });
  state = state.update({ effects: holdEffect.of({ ins: [...held.ins], del: [...held.del], next: held.next }) }).state;
  const view = {
    get state() {
      return state;
    },
    dispatch: (spec: TransactionSpec) => (state = state.update(spec).state),
  };
  return view;
}

test("the file's text is the editor's without the inserted text", () => {
  assert.equal(fileTextOf(editor().state), "the grounding line retreats");
});

test("positions: the file's of the editor's, and back, inserted text before or after", () => {
  // in and after the inserted "new "
  assert.deepEqual([0, 4, 6, 8, 23, 31, 38].map((p) => toFile(HELD, p)), [0, 4, 4, 4, 19, 27, 27]);
  // at 4 of the file: before "new " or after it
  assert.equal(toEditor(HELD, 4, -1), 4);
  assert.equal(toEditor(HELD, 4, 1), 8);
  assert.equal(toEditor(HELD, 19), 23);
  assert.equal(toEditor(HELD, 27, -1), 31);
  assert.equal(toEditor(HELD, 27, 1), 38);
});

test("runs: inserted and struck spans that touch are one suggestion, as the file sees it", () => {
  assert.deepEqual(runs(HELD), [
    { key: 1, from: 4, to: 8 },
    { key: 2, from: 23, to: 38 },
  ]);
  assert.deepEqual(ownOf(editor().state.doc, HELD), [
    { key: 1, from: 4, to: 4, insert: "new " },
    { key: 2, from: 19, to: 27, insert: "retreat" },
  ]);
});

test("marks carried through changes: text typed at an end stays out, inside in", () => {
  const view = editor();
  view.dispatch({ changes: [{ from: 0, insert: "> " }, { from: 6, insert: "X" }, { from: 8, insert: "!" }] });
  // "> the neXw !grounding…": X inside "new " is inserted text, "!" after it is not
  const h = heldOf(view.state);
  assert.deepEqual(h.ins[0], { from: 6, to: 11, key: 1 });
  assert.equal(fileTextOf(view.state), "> the !grounding line retreats");
});

test("undo and redo set the marks back: deleted marked text marked again, marks set taken away", () => {
  const view = editor();
  // a deletion across inserted and struck text, then a strike of the file's text
  view.dispatch({ changes: { from: 6, to: 26 } });
  view.dispatch({ effects: holdEffect.of({ del: [{ from: 0, to: 3, key: 3 }], next: 4 }) });
  undo(view as never);
  undo(view as never);
  assert.equal(view.state.doc.toString(), DOC);
  assert.deepEqual(heldOf(view.state).ins, HELD.ins);
  assert.deepEqual(heldOf(view.state).del, HELD.del);
  redo(view as never);
  redo(view as never);
  assert.deepEqual(heldOf(view.state).del.map((s) => [s.from, s.to]), [[0, 3], [6, 11]]);
});

test("marks taken away (accepted) come back on undo", () => {
  const view = editor();
  view.dispatch({ changes: { from: 23, to: 31 }, effects: holdEffect.of({ unIns: [{ from: 23, to: 30 }] }) });
  assert.equal(fileTextOf(view.state), "the grounding line retreat");
  undo(view as never);
  assert.equal(fileTextOf(view.state), "the grounding line retreats");
  assert.deepEqual(runs(heldOf(view.state)), runs(HELD));
});
