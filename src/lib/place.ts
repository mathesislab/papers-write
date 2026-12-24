// Where a text is read, per file: the selection, and the place at the top of the view. Kept in the pages' storage as
// the cursor or the view moves, by every editor of the file (its tab, the notes beside a text or a PDF), so that the
// file opens there again, after a restart too, and its other editors go there as it moves (`storage`: an editor
// without the keys follows the one that has them).

import { EditorView, ViewPlugin } from "@codemirror/view";

export type Place = { anchor: number; head: number; top: number };

export const placeKey = (file: string) => `text-place:${file}`;

export function readPlace(file: string): Place | null {
  try {
    return JSON.parse(localStorage.getItem(placeKey(file)) ?? "null");
  } catch {
    return null;
  }
}

/** The place of `view` kept for `file`. */
export function writePlace(file: string, view: EditorView) {
  const { anchor, head } = view.state.selection.main;
  const top = view.lineBlockAtHeight(view.scrollDOM.scrollTop).from;
  try {
    localStorage.setItem(placeKey(file), JSON.stringify({ anchor, head, top } satisfies Place));
  } catch {}
}

/** `view` at `place`: its selection, and its top line (a top below 0: at the end). */
export function applyPlace(view: EditorView, place: Place) {
  const end = view.state.doc.length;
  const at = (n: number) => Math.max(0, Math.min(n, end));
  view.dispatch({
    selection: { anchor: at(place.anchor), head: at(place.head) },
    effects: place.top < 0 ? EditorView.scrollIntoView(end, { y: "end" }) : EditorView.scrollIntoView(at(place.top), { y: "start" }),
  });
}

/** How long after the user's last act in an editor (a key, a click, the wheel) its moves are the user's (ms): the
 *  wheel goes on scrolling a moment, a key moves the cursor a moment later. */
const ACTED = 1500;

/** The place of a file kept and followed by an editor of it (its tab, the notes in a pane): an extension that keeps
 *  the place as the user moves it there, `restore` once the text is read, `stop` at the end. The editor the user acts
 *  in says where the file is read; the others follow (the keys do not tell: a page behind another still has them).
 *  `file` and `view` are asked each time (the pane's file changes); nothing is kept before `restore`. */
export function placeKept(file: () => string | null, view: () => EditorView | undefined) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let acted = 0;
  let restored = false;
  const mine = () => performance.now() - acted < ACTED;
  const apply = () => {
    const [f, v] = [file(), view()];
    const place = f && readPlace(f);
    if (v && place) applyPlace(v, place);
  };
  const keep = () => {
    if (!restored || !mine()) return;
    clearTimeout(timer);
    timer = setTimeout(() => {
      const [f, v] = [file(), view()];
      if (f && v) writePlace(f, v);
    }, 200);
  };
  const stored = (e: StorageEvent) => {
    const f = file();
    if (f && restored && e.key === placeKey(f) && !mine()) apply();
  };
  window.addEventListener("storage", stored);
  const act = () => void (acted = performance.now());
  return {
    extension: [
      ViewPlugin.define((v) => {
        const acts = ["keydown", "pointerdown", "wheel", "touchmove"] as const;
        acts.forEach((a) => v.dom.addEventListener(a, act, { passive: true, capture: true }));
        v.scrollDOM.addEventListener("scroll", keep, { passive: true });
        return {
          destroy() {
            acts.forEach((a) => v.dom.removeEventListener(a, act, { capture: true }));
            v.scrollDOM.removeEventListener("scroll", keep);
          },
        };
      }),
      EditorView.updateListener.of((u) => void (u.selectionSet && keep())),
    ],
    /** the place kept shown (once the text is read); kept from then on as it moves */
    restore: () => {
      restored = true;
      apply();
    },
    /** kept from now on, without going to the place kept (the text was opened at a place of its own) */
    start: () => void (restored = true),
    stop: () => {
      clearTimeout(timer);
      window.removeEventListener("storage", stored);
    },
  };
}
