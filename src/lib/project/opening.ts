// Where a file of each kind opens when chosen in the tree: in a tab of the app, or in the system's default app. The
// one place that says so: the tree's click and its mark of a file that opens in another app both ask here.

import type { Kind } from "./types";

/** The kinds a tab shows; the others open in the default app. */
const IN_A_TAB: ReadonlySet<Kind> = new Set<Kind>(["markdown", "latex", "text", "bib", "pdf"]);

/** Whether a file of this kind opens in a tab of the app (else in the default app). */
export const opensInTab = (kind: Kind): boolean => IN_A_TAB.has(kind);
