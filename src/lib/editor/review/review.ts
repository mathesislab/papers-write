// The review in the editor: what the app adds (`review(handlers)`) and what it calls. The suggestions and comments
// are drawn over the text (overlay.ts); the user's own are held in it (held.ts), so the editor's text is the file's
// with them in it, and the app is given and gives positions of the file's text (`fileText`, `toFile`, `toEditor`). In
// suggest mode typing makes the user's suggestions (own.ts, suggest.ts).

import { ChangeSet, EditorSelection, type EditorState, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { modeField, setMode } from "./mode.ts";
import { handlersFacet, hideItem, overlay, setItems, setView, shownAt, shownOf, viewField, type Shown } from "./overlay.ts";
export { COLOURS as REVIEW_COLOURS, reviewColour, setColours } from "./overlay.ts";
import { suggestMode } from "./own.ts";
import { fileTextOf, heldOf, holdEffect, toEditor as heldToEditor, toFile as heldToFile } from "./held.ts";
import type { ReviewHandlers, ReviewItem, ReviewMode, ReviewView } from "./types.ts";

/** The review of the editor: the items drawn over the text, and suggest mode. One instance per editor; it can sit in
 *  a Compartment. */
export function review(handlers: ReviewHandlers): Extension {
  return [handlersFacet.of(handlers), overlay, suggestMode];
}

/** Edit or suggest. Suggesting is only in All Markup: the view goes back to it. */
export function setReviewMode(view: EditorView, mode: ReviewMode) {
  view.dispatch({ effects: mode === "suggest" ? [setMode.of(mode), setView.of("markup")] : setMode.of(mode) });
}

/** All Markup, Accepted (as if all the suggestions were accepted) or Original (as if none were). The text is never
 *  changed, only what is drawn over it (and what of it is hidden). Not in suggest mode, which is All Markup only: the call is ignored there. */
export function setReviewView(view: EditorView, v: ReviewView) {
  if (v !== "markup" && reviewMode(view.state) === "suggest") return;
  view.dispatch({ effects: setView.of(v) });
}

/** The view: All Markup without the review. */
export const reviewView = (state: EditorState): ReviewView => state.field(viewField, false) ?? "markup";

/** The mode: edit without the review. */
export const reviewMode = (state: EditorState): ReviewMode => state.field(modeField, false) ?? "edit";

/** The file's text: the editor's without the user's inserted text. */
export const fileText = (state: EditorState) => fileTextOf(state);
/** The file's position of the editor's. */
export const toFile = (state: EditorState, pos: number) => heldToFile(heldOf(state), pos);
/** The editor's position of the file's: before the user's inserted text there (`side` < 0), or after it. */
export const toEditor = (state: EditorState, pos: number, side = -1) => heldToEditor(heldOf(state), pos, side);

/** The items of the review, as the app has them on the file's current text: they replace those shown. */
export function setReview(view: EditorView, items: ReviewItem[]) {
  view.dispatch({ effects: setItems.of(items) });
}

/** A drawn item as a `ReviewItem`: the app's, where it is now and as it is typed; one of the user's suggestions the
 *  app has not answered yet as made here (`id` empty, `author` the user's slug). */
function itemOf(s: Shown, time = new Date().toISOString()): ReviewItem {
  const replacement = s.kind === "suggestion" ? s.insert : undefined;
  if (s.item) return { ...s.item, at: { from: s.from, to: s.to }, ...(replacement != null ? { replacement } : {}) };
  return {
    id: s.id,
    kind: s.kind,
    author: s.slug,
    record: { id: s.id, kind: s.kind, time, insert: replacement ?? undefined },
    thread: [],
    state: "open",
    at: { from: s.from, to: s.to },
    status: { type: "exact" },
    replacement,
  };
}

/** The items shown whose range holds `pos` (its ends included). */
export function itemsAt(state: EditorState, pos: number): ReviewItem[] {
  return shownAt(state, pos).map((s) => itemOf(s));
}

/** The item `id` scrolled to and its range selected; false if it is not shown. */
export function scrollToItem(view: EditorView, id: string): boolean {
  const s = shownOf(view.state).find((s) => s.id === id);
  if (!s) return false;
  view.dispatch({
    selection: EditorSelection.single(s.from, s.to),
    effects: EditorView.scrollIntoView(s.from, { y: "center" }),
  });
  return true;
}

/** The suggestion `item` accepted: its text put in place of what it replaces, as an edit of the text (in either mode;
 *  undone as any edit), where it is now in the editor if it is shown. It is not shown again until the app gives the
 *  items again (which it does once it has written the decision). False if it is no suggestion or out of the text. */
export function accept(view: EditorView, item: ReviewItem): boolean {
  if (item.kind !== "suggestion") return false;
  const s = shownOf(view.state).find((s) => s.id === item.id);
  if (s?.held) {
    // one of the user's own, held in the text: its struck text goes, its inserted text is the file's
    const changes = ChangeSet.of(s.held.del.map((r) => ({ from: r.from, to: r.to })), view.state.doc.length);
    const unIns = s.held.ins.map((r) => ({ from: changes.mapPos(r.from, 1), to: changes.mapPos(r.to, -1) }));
    view.dispatch({ changes, effects: [holdEffect.of({ unIns }), hideItem.of(item.id)], userEvent: "review.accept" });
    return true;
  }
  const from = s?.from ?? item.at.from;
  const to = s?.to ?? item.at.to;
  const insert = s?.insert ?? item.replacement ?? item.record.insert ?? "";
  if (from > to || to > view.state.doc.length) return false;
  view.dispatch({ changes: { from, to, insert }, effects: hideItem.of(item.id), userEvent: "review.accept" });
  return true;
}
