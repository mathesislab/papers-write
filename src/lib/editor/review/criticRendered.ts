// The CriticMarkup marks in the blocks Live Preview draws (rendered.ts): the same tooltip as on the marks shown as
// typed, on what the preview's HTML draws of a mark, with the block left drawn; and a block's HTML once marks of it are
// accepted or rejected, to draw until the app gives it again. What is drawn says where its mark starts (`data-critic`,
// from the start of its block).

import { StateEffect, StateField, type EditorState, type Extension } from "@codemirror/state";
import { EditorView, ViewPlugin, showTooltip, type Tooltip } from "@codemirror/view";
import { criticUnder, redrawn, renderedBlocks, setRendered } from "../rendered.ts";
import type { Change, Mark } from "./critic.ts";

/** Where a mark's own part ends, before its note. */
export function mainEnd(m: Mark): number {
  const last = m.new ?? m.old;
  return last ? last.to + 3 : m.from;
}

/** What becomes of what is drawn at `at` (`data-critic`, from the start of the block at `from`), `marks` decided by
 *  `changes`: it goes, its text stays without the mark, or it is of another mark, that now starts at a new place. */
export function fate(at: number, cls: string, from: number, marks: readonly Mark[], changes: readonly Change[], accept: boolean): "gone" | "plain" | number {
  const pos = from + at;
  let moved = 0;
  for (let i = 0; i < marks.length; i++) {
    const [m, c] = [marks[i], changes[i]];
    if (m.from <= pos && pos < m.to) return cls === "critic-mark" || cls === (accept ? "critic-ins" : "critic-del") ? "plain" : "gone";
    if (m.to <= pos) moved += c.insert.length - (c.to - c.from);
  }
  return at + moved;
}

/** The effect that keeps the drawn blocks that `marks` are in drawn, once `changes` decide them; to dispatch with
 *  these. A mark over more than its block: that block is shown as typed until it is rendered again. */
export function keepDrawn(state: EditorState, marks: readonly Mark[], changes: readonly Change[], accept: boolean): StateEffect<unknown>[] {
  const again = new Map<number, string>();
  for (const b of renderedBlocks(state)) {
    const inside = marks.flatMap((m, i) => (m.from < b.to && m.to > b.from ? [i] : []));
    if (!inside.length || inside.some((i) => marks[i].from < b.from || marks[i].to > b.to)) continue;
    const page = document.createElement("template");
    page.innerHTML = b.html;
    for (const span of page.content.querySelectorAll("[data-critic]")) {
      const now = fate(Number(span.getAttribute("data-critic")), span.className, b.from, inside.map((i) => marks[i]), inside.map((i) => changes[i]), accept);
      if (now === "gone") span.remove();
      else if (now === "plain") span.replaceWith(...span.childNodes);
      else span.setAttribute("data-critic", String(now));
    }
    // nothing left of it: no block
    if (page.content.textContent?.trim() || page.content.querySelector("img, math, svg")) again.set(b.from, page.innerHTML);
  }
  return again.size ? [redrawn.of(again)] : [];
}

const show = StateEffect.define<Tooltip | null>();

const shown = StateField.define<Tooltip | null>({
  create: () => null,
  update(tip, tr) {
    for (const e of tr.effects) if (e.is(show)) return e.value;
    return tr.docChanged || tr.selection || tr.effects.some((e) => e.is(setRendered)) ? null : tip;
  },
  provide: (f) => showTooltip.from(f),
});

/** How long the mouse rests on a mark before its tooltip opens, and how long it may be off both before it closes: the
 *  time to go from one to the other (ms). */
const OPEN = 350;
const CLOSE = 250;

/** The tooltip (`tipOf`) of the mark of `marksOf` that the mouse rests on in a drawn block. */
export function renderedTooltip(marksOf: (state: EditorState) => Mark[], tipOf: (view: EditorView, marks: Mark[]) => HTMLElement): Extension {
  const plugin = ViewPlugin.fromClass(
    class {
      timer: ReturnType<typeof setTimeout> | undefined;
      /** what the timer is for: the mark to open the tooltip of, "close", or nothing */
      waiting: number | "close" | null = null;
      readonly view: EditorView;
      constructor(view: EditorView) {
        this.view = view;
      }
      wait(what: number | "close" | null, then?: () => void) {
        if (what === this.waiting) return;
        clearTimeout(this.timer);
        this.waiting = what;
        if (then)
          this.timer = setTimeout(() => {
            this.waiting = null;
            then();
          }, what === "close" ? CLOSE : OPEN);
      }
      off() {
        if (this.view.state.field(shown)) this.wait("close", () => this.view.dispatch({ effects: show.of(null) }));
        else this.wait(null);
      }
      move(e: MouseEvent) {
        const { view } = this;
        const open = view.state.field(shown);
        if (open && e.target instanceof Element && e.target.closest(".cm-review-tip")) return this.wait(null);
        const on = e.buttons ? null : criticUnder(view, e);
        const mark = on && marksOf(view.state).find((m) => m.from === on.at || mainEnd(m) === on.at);
        if (!on || !mark) return this.off();
        if (open?.pos === mark.from) return this.wait(null);
        // the line of the mark the mouse is on
        const line = Math.max(0, [...on.span.getClientRects()].findIndex((r) => e.clientY >= r.top && e.clientY <= r.bottom));
        this.wait(mark.from, () => {
          if (!on.span.isConnected) return;
          const tip: Tooltip = {
            pos: mark.from,
            above: true,
            create: () => ({ dom: tipOf(view, [mark]), getCoords: () => on.span.getClientRects()[line] ?? on.span.getBoundingClientRect() }),
          };
          view.dispatch({ effects: show.of(tip) });
        });
      }
      destroy() {
        clearTimeout(this.timer);
      }
    },
  );
  return [
    shown,
    plugin,
    // on the whole editor: the tooltip is beside its text
    ViewPlugin.define((view) => {
      const move = (e: MouseEvent) => view.plugin(plugin)?.move(e);
      const leave = () => view.plugin(plugin)?.off();
      view.dom.addEventListener("mousemove", move);
      view.dom.addEventListener("mouseleave", leave);
      return {
        destroy() {
          view.dom.removeEventListener("mousemove", move);
          view.dom.removeEventListener("mouseleave", leave);
        },
      };
    }),
  ];
}
