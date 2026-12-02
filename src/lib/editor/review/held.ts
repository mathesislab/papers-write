// The user's own suggestions held in the editor's text, as Word holds tracked changes: what they insert is text of
// the editor (marked inserted), what they delete stays in it (marked struck). The editor's text is then the file's
// text with the user's insertions in it; the file's is the editor's without them (`fileText`), and positions go from
// one to the other (`toFile`, `toEditor`). Everything the app is told or gives is of the file's text.
//
// A suggestion of the user's is a run of marked text (`runs`): inserted and struck spans that touch are one, under
// the least key among them. Its file form (`ownOf`): the file's text it replaces (its struck characters, which are the
// file's [from, to)) and what it puts there (its inserted characters, in order).
//
// The marks are carried through every change of the text (text typed at either end of a span stays out of it, inside
// it in), and through undo and redo: what a change deletes of marked text is marked again when it is undone, and the
// marks set or taken away are set back (`invertedEffects`).

import { invertedEffects } from "@codemirror/commands";
import { StateEffect, StateField, type ChangeDesc, type EditorState, type Text, type Transaction } from "@codemirror/state";
import { difference } from "../difference.ts";

/** A marked span of the editor's text, of the suggestion `key`. */
export type Span = { from: number; to: number; key: number };
/** A range of the editor's text. */
export type Range = { from: number; to: number };

/** The marks: the user's inserted text, the file's text they strike, and the next key to give. */
export type Held = { ins: readonly Span[]; del: readonly Span[]; next: number };

/** A suggestion of the user's as the editor holds it: [from, to) of the editor's text. */
export type Run = { key: number; from: number; to: number };

/** A suggestion of the user's as the file sees it: [from, to) of the file's text, replaced by `insert`. */
export type Own = { key: number; from: number; to: number; insert: string };

/** Marks set and taken away, in that order: taken away first (`unIns`, `unDel`: whatever of a span is in a range),
 *  then set; `next` the next key, once keys are given. Positions are of the text after the transaction. */
export type Hold = { ins?: Span[]; del?: Span[]; unIns?: Range[]; unDel?: Range[]; next?: number };

export const EMPTY: Held = { ins: [], del: [], next: 1 };

/** A span carried through a change: text typed at its ends stays out, inside it in; one whose text is gone goes. */
function mapSpans<T extends Range>(spans: readonly T[], changes: ChangeDesc): T[] {
  const out: T[] = [];
  for (const s of spans) {
    const from = changes.mapPos(s.from, 1);
    const to = changes.mapPos(s.to, -1);
    if (to > from) out.push({ ...s, from, to });
  }
  return out;
}

/** What of `spans` is outside `cut`. */
function without(spans: readonly Span[], cut: readonly Range[]): Span[] {
  let out = [...spans];
  for (const c of cut) {
    if (c.to <= c.from) continue;
    out = out.flatMap((s) => {
      if (s.to <= c.from || s.from >= c.to) return [s];
      const parts: Span[] = [];
      if (s.from < c.from) parts.push({ ...s, to: c.from });
      if (s.to > c.to) parts.push({ ...s, from: c.to });
      return parts;
    });
  }
  return out;
}

/** Spans in order, those that overlap or touch made one (under the least key). */
function merged(spans: readonly Span[]): Span[] {
  const sorted = spans.filter((s) => s.to > s.from).sort((a, b) => a.from - b.from || a.to - b.to);
  const out: Span[] = [];
  for (const s of sorted) {
    const last = out[out.length - 1];
    if (last && s.from <= last.to) out[out.length - 1] = { from: last.from, to: Math.max(last.to, s.to), key: Math.min(last.key, s.key) };
    else out.push({ ...s });
  }
  return out;
}

/** The marks after `hold`. */
export function applyHold(held: Held, hold: Hold): Held {
  const ins = merged([...without(held.ins, hold.unIns ?? []), ...(hold.ins ?? [])]);
  // a struck span is never over inserted text
  const del = merged(without([...without(held.del, hold.unDel ?? []), ...(hold.del ?? [])], ins));
  return { ins, del, next: Math.max(held.next, hold.next ?? 0) };
}

const mapHold = (h: Hold, changes: ChangeDesc): Hold => ({
  ins: h.ins && mapSpans(h.ins, changes),
  del: h.del && mapSpans(h.del, changes),
  unIns: h.unIns && mapSpans(h.unIns, changes),
  unDel: h.unDel && mapSpans(h.unDel, changes),
  next: h.next,
});

/** Marks set or taken away. */
export const holdEffect = StateEffect.define<Hold>({ map: mapHold });

export const heldField = StateField.define<Held>({
  create: () => EMPTY,
  update(held, tr) {
    if (tr.docChanged) held = { ...held, ins: mapSpans(held.ins, tr.changes), del: mapSpans(held.del, tr.changes) };
    for (const e of tr.effects) if (e.is(holdEffect)) held = applyHold(held, e.value);
    return held;
  },
});

/** The marks of a state (none without the field). */
export const heldOf = (state: EditorState): Held => state.field(heldField, false) ?? EMPTY;

/** The spans of `spans` within [from, to), cut to it. */
function within(spans: readonly Span[], from: number, to: number): Span[] {
  return spans.filter((s) => s.to > from && s.from < to).map((s) => ({ ...s, from: Math.max(s.from, from), to: Math.min(s.to, to) }));
}

/** What undoing `tr` sets back: in every range it touched (the text it deleted, put back by the undo; the marks it
 *  set or took away), the marks as they were before it, in the positions of the text before it. */
function inverse(tr: Transaction): StateEffect<Hold>[] {
  const before = heldOf(tr.startState);
  const touched: Range[] = [];
  tr.changes.iterChangedRanges((fromA, toA) => {
    if (toA > fromA) touched.push({ from: fromA, to: toA });
  });
  const back = tr.changes.invertedDesc;
  for (const e of tr.effects) {
    if (!e.is(holdEffect)) continue;
    const h = mapHold(e.value, back);
    touched.push(...(h.ins ?? []), ...(h.del ?? []), ...(h.unIns ?? []), ...(h.unDel ?? []));
  }
  const marked = (spans: readonly Span[]) => touched.flatMap((r) => within(spans, r.from, r.to));
  const hold: Hold = { unIns: touched, unDel: touched, ins: marked(before.ins), del: marked(before.del) };
  const any = hold.ins!.length || hold.del!.length || tr.effects.some((e) => e.is(holdEffect));
  return any ? [holdEffect.of(hold)] : [];
}

/** The marks, and their undoing. */
export const holding = [heldField, invertedEffects.of(inverse)];

// ---- the file's text and the editor's

/** The runs of marked text: the user's suggestions in the editor, in order. */
export function runs(held: Held): Run[] {
  const all = merged([...held.ins, ...held.del].map((s) => ({ ...s })));
  // `merged` keeps the least key of the spans it joins
  return all.map(({ key, from, to }) => ({ key, from, to }));
}

/** The file's position of the editor's `pos`: inside inserted text, where that text sits in the file. */
export function toFile(held: Held, pos: number): number {
  let off = 0;
  for (const s of held.ins) {
    if (s.from >= pos) break;
    off += Math.min(s.to, pos) - s.from;
  }
  return pos - off;
}

/** The editor's position of the file's `pos`: where inserted text sits at it, before it (`side` < 0) or after it. */
export function toEditor(held: Held, pos: number, side = -1): number {
  let off = 0;
  for (const s of held.ins) {
    const at = s.from - off;
    if (at > pos || (at === pos && side < 0)) break;
    off += s.to - s.from;
  }
  return pos + off;
}

/** The file's text: the editor's without the inserted text. */
export function fileText(doc: Text, held: Held): string {
  if (!held.ins.length) return doc.toString();
  let out = "";
  let at = 0;
  for (const s of held.ins) {
    out += doc.sliceString(at, s.from);
    at = s.to;
  }
  return out + doc.sliceString(at);
}

/** The file's text of a state. */
export const fileTextOf = (state: EditorState) => fileText(state.doc, heldOf(state));

/** The change of the editor's text that makes the file's `text` (none: it is that already): the least change of the
 *  file's text, around the user's inserted text at its ends (what is inside it goes). */
export function fileChange(state: EditorState, text: string): { from: number; to: number; insert: string } | null {
  const held = heldOf(state);
  const change = difference(fileText(state.doc, held), text);
  if (change.from === change.to && !change.insert) return null;
  const from = toEditor(held, change.from, change.from === change.to ? -1 : 1);
  return { from, to: Math.max(from, toEditor(held, change.to, -1)), insert: change.insert };
}

/** The inserted text of [from, to), in order. */
export function insertedIn(doc: Text, held: Held, from: number, to: number): string {
  return within(held.ins, from, to)
    .map((s) => doc.sliceString(s.from, s.to))
    .join("");
}

/** The struck text of [from, to), in order: what of the file a run replaces. */
export function struckIn(doc: Text, held: Held, from: number, to: number): string {
  return within(held.del, from, to)
    .map((s) => doc.sliceString(s.from, s.to))
    .join("");
}

/** The inserted and struck spans of a run. */
export const spansOf = (held: Held, run: Range) => ({ ins: within(held.ins, run.from, run.to), del: within(held.del, run.from, run.to) });

/** The user's suggestions as the file sees them. */
export function ownOf(doc: Text, held: Held): Own[] {
  return runs(held).map((r) => ({ key: r.key, from: toFile(held, r.from), to: toFile(held, r.to), insert: insertedIn(doc, held, r.from, r.to) }));
}
