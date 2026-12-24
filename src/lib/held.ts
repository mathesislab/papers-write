// The page's thread watched, as the app's is (watchdog.rs): the typing, the editor and the preview's frame all run on
// it, so a step that holds it is felt as letters arriving late. A step timed here (`timed`), or a gap between two
// ticks of a timer, longer than a letter can wait is written in the app's log (`~/.cache/papers-write.log` from the
// desktop), with what the page was doing: slow typing is then found there, not guessed.

import { invoke } from "@tauri-apps/api/core";

/** A step this long is said (ms). */
const STEP = 40;
/** The timer's tick, and how late one may be before the gap is said (ms). */
const [TICK, GAP] = [50, 150];

/** the steps timed since the last tick, for a gap to name them */
let lately: string[] = [];

const say = (what: string, ms: number) => void invoke("page_held", { what, ms: Math.round(ms) }).catch(() => {});

/** `step` run, and said in the log when it took long. */
export function timed<T>(what: string, step: () => T): T {
  const from = performance.now();
  try {
    return step();
  } finally {
    const ms = performance.now() - from;
    if (ms >= 1) lately.push(`${what} ${Math.round(ms)}`);
    if (ms >= STEP) say(what, ms);
  }
}

/** How long something awaited took, said when long (its wait is not the thread held: for the log to tell both). */
export async function waited<T>(what: string, made: Promise<T>, detail: (t: T) => string = () => ""): Promise<T> {
  const from = performance.now();
  const t = await made;
  const ms = performance.now() - from;
  if (ms >= 200) say(`waited: ${what} ${detail(t)}`, ms);
  return t;
}

/** The thread watched while the page is shown; returns what stops it. */
export function watchHeld(): () => void {
  let last = performance.now();
  const timer = setInterval(() => {
    const now = performance.now();
    const late = now - last - TICK;
    // a page not shown has its timers slowed: not a gap
    if (late >= GAP && document.visibilityState === "visible") say(`held (${lately.join(", ") || "nothing timed"})`, late);
    last = now;
    lately = [];
  }, TICK);
  return () => clearInterval(timer);
}
