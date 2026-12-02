// The user's own suggestions in the editor, and suggest mode. They are held in the editor's text (held.ts): in suggest
// mode a transaction filter turns what the user types into marked text (suggest.ts), so the editor shows the file with
// the user's changes in it, as Word does, and what they inserted is typed into, selected and deleted as any text.
// Undo and redo are the editor's own, the marks with the text.
//
// The app knows the suggestions as the file sees them (held.ts `ownOf`): each is sent as it changes (400 ms after its
// last change; one request at a time for each, so that a new one is never written twice), and the app's items of the
// user's are put into the text (`setItems`, of the file's text) where they are not as the editor holds them; the
// others' items are placed on the editor's text for the overlay (`placeItems`).

import { ChangeSet, EditorState, StateEffect, StateField, Transaction, type Extension, type TransactionSpec } from "@codemirror/state";
import { ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { heldOf, holdEffect, holding, ownOf, runs, spansOf, toEditor, toFile, type Held, type Own } from "./held.ts";
import { modeField, suggesting } from "./mode.ts";
import { claimedFacet, handlersFacet, hideItem, placeItems, setItems, shownFacet, slugOf, type Shown } from "./overlay.ts";
import { planEdit, type Edit } from "./suggest.ts";
import type { ReviewItem } from "./types.ts";

export type OwnState = {
  /** the app's id of each suggestion (by key), once known */
  ids: ReadonlyMap<number, string>;
  /** what the app has of each (of the file's text), as last answered or given */
  sent: ReadonlyMap<number, Own>;
  /** those asked of the app and not yet answered */
  busy: ReadonlySet<number>;
  /** ids the app gave that were since replaced or withdrawn: not taken from its items again */
  retired: ReadonlySet<string>;
  /** ids of the user's seen in the app's items */
  seen: ReadonlySet<string>;
  /** suggestions gone from the text by a change not the user's (the file read again): not withdrawn, put back when
   *  the app's items have them */
  lost: ReadonlySet<number>;
};

const EMPTY: OwnState = { ids: new Map(), sent: new Map(), busy: new Set(), retired: new Set(), seen: new Set(), lost: new Set() };

/** A suggestion asked of the app (suggest or withdraw). */
const asking = StateEffect.define<number>();
/** The app's answer: the id it gave and what was sent (none: it failed). */
const answered = StateEffect.define<{ key: number; id: string; sent: Own } | { key: number; failed: true }>();
/** A suggestion withdrawn by the app: its key and id done with. */
const forget = StateEffect.define<{ key: number; id: string }>();
/** The app's items taken in: what is known of the user's suggestions now. */
const reconciled = StateEffect.define<OwnState>();

const same = (a: Own | undefined, b: Own | undefined) => a?.from === b?.from && a?.to === b?.to && a?.insert === b?.insert;

/** The user's suggestions of a state, as the file sees them. */
export const ownNow = (state: EditorState): Own[] => ownOf(state.doc, heldOf(state));

/** A change the user made: typed (in either mode), undone or redone, a suggestion accepted. */
const byUser = (tr: Transaction) => ["input", "delete", "move", "undo", "redo", "review"].some((e) => tr.isUserEvent(e));

/** A position of the file's text carried through a change of the editor's. */
function mapFile(tr: Transaction, pos: number, assoc: -1 | 1): number {
  const e = toEditor(heldOf(tr.startState), pos, assoc);
  return toFile(heldOf(tr.state), tr.changes.mapPos(e, assoc));
}

export const ownField = StateField.define<OwnState>({
  create: () => EMPTY,
  update(st, tr) {
    if (tr.docChanged) {
      // what the app has, carried through the change as the file's text changes
      const sent = new Map(
        [...st.sent].map(([k, o]) => {
          const from = mapFile(tr, o.from, 1);
          return [k, { ...o, from, to: Math.max(from, mapFile(tr, o.to, -1)) }];
        }),
      );
      st = { ...st, sent };
      if (!byUser(tr)) {
        const now = new Set(runs(heldOf(tr.state)).map((r) => r.key));
        const gone = runs(heldOf(tr.startState)).filter((r) => !now.has(r.key) && st.ids.has(r.key));
        if (gone.length) st = { ...st, lost: new Set([...st.lost, ...gone.map((r) => r.key)]) };
      }
    }
    for (const e of tr.effects) {
      if (e.is(reconciled)) st = e.value;
      else if (e.is(asking)) st = { ...st, busy: new Set(st.busy).add(e.value) };
      else if (e.is(answered)) {
        const a = e.value;
        const busy = new Set(st.busy);
        busy.delete(a.key);
        st = { ...st, busy };
        if ("failed" in a) continue;
        const old = st.ids.get(a.key);
        st = {
          ...st,
          ids: new Map(st.ids).set(a.key, a.id),
          sent: new Map(st.sent).set(a.key, a.sent),
          retired: old && old !== a.id ? new Set(st.retired).add(old) : st.retired,
        };
      } else if (e.is(forget)) {
        const { key, id } = e.value;
        const [ids, sent, busy] = [new Map(st.ids), new Map(st.sent), new Set(st.busy)];
        ids.delete(key);
        sent.delete(key);
        busy.delete(key);
        st = { ...st, ids, sent, busy, retired: new Set(st.retired).add(id) };
      } else if (e.is(hideItem)) {
        // accepted: the app writes the decision; nothing to send or withdraw
        const key = [...st.ids].find(([, id]) => id === e.value)?.[0];
        if (key === undefined) continue;
        const [ids, sent] = [new Map(st.ids), new Map(st.sent)];
        ids.delete(key);
        sent.delete(key);
        st = { ...st, ids, sent, retired: new Set(st.retired).add(e.value) };
      }
    }
    return st;
  },
});

// ---- typing in suggest mode

/** What a change of a transaction is, as typing: Backspace and Delete at the cursor, or text replaced. */
function editOf(tr: Transaction, fromA: number, toA: number, insert: string): Edit {
  const sel = tr.startState.selection.main;
  if (!insert && sel.empty && tr.isUserEvent("delete.backward") && toA === sel.head) return { type: "back", at: toA, size: toA - fromA };
  if (!insert && sel.empty && tr.isUserEvent("delete.forward") && fromA === sel.head) return { type: "forward", at: fromA, size: toA - fromA };
  return { type: "replace", from: fromA, to: toA, insert };
}

/** A spec applied to a state without the filters (planned already). */
const quiet = (state: EditorState, spec: TransactionSpec) => state.update({ ...spec, filter: false }).state;

/** The suggestions that leave the file's text as it is (what they insert is what they strike), taken out. */
function settled(state: EditorState): { changes: ChangeSet; effects: StateEffect<unknown> } | null {
  const held = heldOf(state);
  const changes: { from: number; to: number }[] = [];
  const unDel: { from: number; to: number }[] = [];
  for (const r of runs(held)) {
    const { ins, del } = spansOf(held, r);
    const text = (spans: typeof ins) => spans.map((s) => state.sliceDoc(s.from, s.to)).join("");
    if (!del.length || text(del) !== text(ins)) continue;
    changes.push(...ins.map((s) => ({ from: s.from, to: s.to })));
    unDel.push({ from: r.from, to: r.to });
  }
  if (!changes.length) return null;
  const set = ChangeSet.of(changes, state.doc.length);
  return { changes: set, effects: holdEffect.of({ unDel: unDel.map((r) => ({ from: set.mapPos(r.from, 1), to: set.mapPos(r.to, -1) })) }) };
}

/** In suggest mode, what the user types (input, delete, move: not the app's own changes, nor undo and redo) is
 *  planned (suggest.ts): one spec per change, each on the text the one before left. */
const typing = EditorState.transactionFilter.of((tr) => {
  if (!tr.docChanged || !suggesting(tr.startState)) return tr;
  if (!(tr.isUserEvent("input") || tr.isUserEvent("delete") || tr.isUserEvent("move"))) return tr;
  const edits: Edit[] = [];
  tr.changes.iterChanges((fromA, toA, _fromB, _toB, inserted) => edits.push(editOf(tr, fromA, toA, inserted.toString())));
  const userEvent = tr.annotation(Transaction.userEvent) ?? "input";
  const time = tr.annotation(Transaction.time) ?? Date.now();
  const specs: { changes: ChangeSet; effects: StateEffect<unknown> }[] = [];
  let state = tr.startState;
  // the edits are of the text before the transaction: each carried through the plans before it
  let done = ChangeSet.empty(state.doc.length);
  let cursor = state.selection.main.head;
  for (const edit of edits) {
    const map = (p: number, a: -1 | 1) => done.mapPos(p, a);
    const now: Edit =
      edit.type === "replace"
        ? { ...edit, from: map(edit.from, 1), to: Math.max(map(edit.from, 1), map(edit.to, -1)) }
        : { ...edit, at: map(edit.at, edit.type === "back" ? -1 : 1) };
    const plan = planEdit(state.doc.toString(), heldOf(state), now);
    const spec = { changes: ChangeSet.of(plan.changes, state.doc.length), effects: holdEffect.of(plan.hold) };
    specs.push(spec);
    state = quiet(state, spec);
    done = done.compose(spec.changes);
    cursor = plan.cursor;
  }
  const last = settled(state);
  if (last) {
    specs.push(last);
    cursor = last.changes.mapPos(cursor, 1);
  }
  return specs.map((s, i) => ({
    ...s,
    sequential: i > 0,
    userEvent,
    annotations: Transaction.time.of(time),
    ...(i === specs.length - 1 ? { selection: { anchor: cursor }, scrollIntoView: true } : {}),
  }));
});

// ---- the app's items

/** Whether the user's suggestion `key` is being changed: the app's items do not overwrite it. */
function dirty(st: OwnState, own: Own[], key: number): boolean {
  return st.busy.has(key) || (!st.lost.has(key) && !same(own.find((o) => o.key === key), st.sent.get(key)));
}

/** The suggestion `key` taken out of the text: its inserted text gone, its struck text the file's again. */
function takeOut(state: EditorState, key: number): TransactionSpec | null {
  const run = runs(heldOf(state)).find((r) => r.key === key);
  if (!run) return null;
  const { ins } = spansOf(heldOf(state), run);
  const set = ChangeSet.of(
    ins.map((s) => ({ from: s.from, to: s.to })),
    state.doc.length,
  );
  return { changes: set, effects: holdEffect.of({ unDel: [{ from: set.mapPos(run.from, 1), to: set.mapPos(run.to, -1) }] }) };
}

/** A suggestion of the file's text put into the editor's, under `key`: its text struck, what it inserts after it. */
function putIn(state: EditorState, own: Own, key: number): TransactionSpec {
  const held = heldOf(state);
  const from = toEditor(held, own.from, 1);
  const to = Math.max(from, toEditor(held, own.to, -1));
  const ins = own.insert ? [{ from: to, to: to + own.insert.length, key }] : [];
  return {
    changes: own.insert ? { from: to, insert: own.insert } : [],
    effects: holdEffect.of({ del: to > from ? [{ from, to, key }] : [], ins, next: key + 1 }),
  };
}

/** An item of the app on the file's text placed on the editor's: around the user's inserted text at its ends. */
function placed(held: Held, item: ReviewItem): ReviewItem {
  const { from, to } = item.at;
  if (from === to) {
    const at = toEditor(held, from, -1);
    return { ...item, at: { from: at, to: at } };
  }
  const start = toEditor(held, from, 1);
  return { ...item, at: { from: start, to: Math.max(start, toEditor(held, to, -1)) } };
}

/** The app's items (of the file's text) taken in: the user's open suggestions put into the text where they are not as
 *  the editor holds them (unless being changed); those decided, out of place or gone (having been seen) taken out;
 *  the others' placed on the editor's text. One spec after the transaction for each change of the text. */
const items = EditorState.transactionFilter.of((tr) => {
  const given = tr.effects.find((e) => e.is(setItems));
  if (!given) return tr;
  const me = tr.startState.facet(handlersFacet)?.me ?? "";
  const all = given.value as ReviewItem[];
  let state = tr.state;
  const st = state.field(ownField);
  const keyOf = new Map([...st.ids].map(([k, id]) => [id, k]));
  const ids = new Map(st.ids);
  const sent = new Map(st.sent);
  const seen = new Set(st.seen);
  const lost = new Set(st.lost);
  const specs: TransactionSpec[] = [];
  const apply = (spec: TransactionSpec | null) => {
    if (!spec) return;
    specs.push(spec);
    state = quiet(state, { ...spec, userEvent: "review.held" });
  };
  const drop = (k: number) => {
    if (!lost.has(k)) apply(takeOut(state, k));
    ids.delete(k);
    sent.delete(k);
    lost.delete(k);
  };
  const mine = (i: ReviewItem) => i.kind === "suggestion" && !!me && slugOf(i.id) === me;
  const byId = new Map(all.map((i) => [i.id, i]));
  for (const i of all) {
    if (!mine(i) || st.retired.has(i.id)) continue;
    seen.add(i.id);
    const live = i.state === "open" && (i.status.type === "exact" || i.status.type === "moved");
    const k = keyOf.get(i.id);
    if (k !== undefined && dirty(st, ownNow(state), k)) continue;
    if (!live) {
      if (k !== undefined) drop(k);
      continue;
    }
    const key = k ?? heldOf(state).next;
    const want: Own = { key, from: i.at.from, to: i.at.to, insert: i.replacement ?? i.record.insert ?? "" };
    if (!same(ownNow(state).find((o) => o.key === key), want)) {
      if (k !== undefined && !lost.has(k)) apply(takeOut(state, k));
      apply(putIn(state, want, key));
    }
    lost.delete(key);
    ids.set(key, i.id);
    sent.set(key, want);
  }
  for (const [k, id] of st.ids) if (!byId.has(id) && st.seen.has(id) && !dirty(st, ownNow(state), k)) drop(k);
  const others = all.filter((i) => !mine(i));
  const last: TransactionSpec = { effects: [reconciled.of({ ...st, ids, sent, seen, lost }), placeItems.of(others.map((i) => placed(heldOf(state), i)))] };
  return [tr, ...[...specs, last].map((s) => ({ ...s, sequential: true, userEvent: "review.held", annotations: Transaction.addToHistory.of(false) }))];
});

// ---- the app told

/** Each suggestion 400 ms after its last change. */
const DELAY = 400;

/** The keys of the suggestions whose app's copy differs from the editor's (not while asked); one gone that the app
 *  has, unless lost from the text by a change not the user's. */
function unsent(st: OwnState, own: Own[]): number[] {
  const keys = new Set([...own.map((o) => o.key), ...st.ids.keys()]);
  return [...keys].filter((k) => {
    if (st.busy.has(k)) return false;
    const want = own.find((o) => o.key === k);
    return want ? !same(want, st.sent.get(k)) : st.ids.has(k) && !st.lost.has(k);
  });
}

/** The suggestions sent to the app as they change: `suggest` (with the id once known; the answer gives the id), or
 *  `withdraw` for one typed away. One request at a time for each; what changes meanwhile goes after the answer. Apart
 *  from the view (`state` and `dispatch` are the editor's) to be tested. */
export class Sender {
  timers = new Map<number, ReturnType<typeof setTimeout>>();
  /** those the app failed to take, sent again only once changed */
  failed = new Set<number>();
  gone = false;
  readonly state: () => EditorState;
  readonly send: (spec: TransactionSpec) => void;
  constructor(state: () => EditorState, send: (spec: TransactionSpec) => void) {
    [this.state, this.send] = [state, send];
  }
  /** The editor's state changed from `before`. */
  update(before: EditorState) {
    const now = this.state();
    const b = now.field(ownField, false);
    if (!b || (before.field(ownField, false) === b && before.doc === now.doc && heldOf(before) === heldOf(now))) return;
    const [was, is] = [ownNow(before), ownNow(now)];
    for (const k of unsent(b, is)) {
      const changed = !same(was.find((o) => o.key === k), is.find((o) => o.key === k));
      if (changed) this.failed.delete(k);
      if (changed || (!this.timers.has(k) && !this.failed.has(k))) this.schedule(k);
    }
  }
  schedule(k: number) {
    clearTimeout(this.timers.get(k));
    this.timers.set(k, setTimeout(() => this.flush(k), DELAY));
  }
  dispatch(spec: TransactionSpec) {
    if (!this.gone) this.send(spec);
  }
  flush(k: number) {
    this.timers.delete(k);
    const state = this.state();
    const handlers = state.facet(handlersFacet);
    const st = state.field(ownField, false);
    if (!handlers || !st || st.busy.has(k)) return;
    const want = ownNow(state).find((o) => o.key === k);
    const id = st.ids.get(k);
    const fail = (e: unknown) => {
      console.error("review:", e);
      this.failed.add(k);
      this.dispatch({ effects: answered.of({ key: k, failed: true }) });
    };
    if (!want) {
      if (!id || st.lost.has(k)) return;
      this.dispatch({ effects: asking.of(k) });
      handlers.withdraw(id).then(() => this.dispatch({ effects: forget.of({ key: k, id }) }), fail);
      return;
    }
    if (same(want, st.sent.get(k))) return;
    this.dispatch({ effects: asking.of(k) });
    handlers
      .suggest({ ...(id ? { id } : {}), from: want.from, to: want.to, insert: want.insert })
      .then((newId) => this.dispatch({ effects: answered.of({ key: k, id: newId, sent: want }) }), fail);
  }
  /** What is typed goes out before the editor does (the answers come to no editor). */
  destroy() {
    this.gone = true;
    for (const k of [...this.timers.keys()]) {
      clearTimeout(this.timers.get(k));
      this.flush(k);
    }
  }
}

const sync = ViewPlugin.define((view) => {
  const sender = new Sender(() => view.state, (spec) => view.dispatch(spec));
  return {
    update: (u: ViewUpdate) => sender.update(u.startState),
    destroy: () => sender.destroy(),
  };
});

/** The app's items as last given (of the file's text): for the tooltip of the user's suggestions. */
const givenItems = StateField.define<ReviewItem[]>({
  create: () => [],
  update(given, tr) {
    for (const e of tr.effects) if (e.is(setItems)) given = e.value;
    return given;
  },
});

/** The user's suggestions as drawn: their marks in the text, and the app's item of each, where it has one. */
const shown = shownFacet.of((state) => {
  const st = state.field(ownField, false);
  if (!st) return [];
  const me = state.facet(handlersFacet)?.me ?? "";
  const held = heldOf(state);
  const items = new Map(state.field(givenItems).map((i) => [i.id, i]));
  const own = new Map(ownNow(state).map((o) => [o.key, o]));
  return runs(held).map((r): Shown => {
    const id = st.ids.get(r.key) ?? "";
    const item = items.get(id);
    return {
      id,
      kind: "suggestion",
      slug: me,
      from: r.from,
      to: r.to,
      insert: own.get(r.key)?.insert ?? "",
      dim: false,
      item: item ? { ...item, at: { from: r.from, to: r.to } } : null,
      held: spansOf(held, r),
    };
  });
});

/** The ids the editor draws from what it holds (and those done with): the overlay leaves the app's items of them out. */
const claimed = claimedFacet.of((state) => {
  const st = state.field(ownField, false);
  return new Set([...(st?.ids.values() ?? []), ...(st?.retired ?? [])]);
});

/** Suggest mode and the user's suggestions. */
export const suggestMode: Extension = [modeField, holding, ownField, givenItems, typing, items, sync, shown, claimed];
