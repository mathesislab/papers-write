// What went wrong inside the app (a panic, papers-guard), for the page in view to say: each as it happens, and those
// of the start, before any page listened, taken by the first page in view (untold_errors). Both apps' pages.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "./events";

/** `say` given each internal error while the page is in view; the listening stopped by what is returned. */
export function internalErrors(say: (what: string) => void): () => void {
  const inView = () => document.visibilityState === "visible";
  // taken only by a page whose window is shown: WebKit says a hidden window's page is in view too
  const untold = async () => {
    if (!inView() || !(await getCurrentWindow().isVisible().catch(() => false))) return;
    void invoke<string[]>("untold_errors").then((all) => all.forEach(say), () => {});
  };
  const unlisten = listen<string>("internal-error", (e) => {
    if (inView()) say(e.payload);
  });
  // listening first: a panic after the untold are taken is told to this page
  void unlisten.then(untold);
  document.addEventListener("visibilitychange", untold);
  window.addEventListener("focus", untold);
  return () => {
    document.removeEventListener("visibilitychange", untold);
    window.removeEventListener("focus", untold);
    void unlisten.then((f) => f());
  };
}
