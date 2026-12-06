<script lang="ts">
  // The tabs of this page's set in its window (papers-tabs, crates/tabs), drawn by TabStrip: asked on `tabs-changed`
  // and when the window gets the focus; a tab chosen is `select_tab`, one closed `close_tab` (the app may ask first),
  // one dragged to another place `move_tab`.
  // An app's control on a tab (`extra`) as TabStrip's.

  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount, type Snippet } from "svelte";
  import TabStrip, { type TabItem } from "./TabStrip.svelte";
  import { REVEAL_FRONT } from "./reveal";
  import { Menu, MenuItem, PredefinedMenuItem } from "@tauri-apps/api/menu";
  import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
  import { REVEAL } from "../editor/platform";
  import { popupReleased } from "./contextMenu";

  type Tab = { label: string; title: string; path: string | null; edited: boolean; front: boolean; pin: "pinned" | "unpinned" | null };

  let { extra }: { extra?: Snippet<[TabItem]> } = $props();

  const me = getCurrentWebview().label;
  let tabs = $state.raw<TabItem[]>([]);
  /** the tab in front: this page's, or one chosen whose page is not drawn yet (this one shown meanwhile, dimmed: the
   *  class `switching` on the document, theme.css) */
  let front = $state(me);
  /** each tab's file (none: untitled), for its right-click menu */
  let paths = new Map<string, string | null>();

  /** A tab right-clicked: its file opened in the default app (a PDF in the system's viewer, a text in its editor) or
   *  shown in the file manager; the tab closed. */
  async function tabMenu(label: string) {
    const path = paths.get(label);
    const item = (text: string, action: () => void) => MenuItem.new({ text, action });
    const items = await Promise.all([
      ...(path
        ? [item("Open in Default App", () => void openPath(path)), item(REVEAL, () => void revealItemInDir(path)), PredefinedMenuItem.new({ item: "Separator" })]
        : []),
      item("Close Tab", () => void invoke("close_tab", { label })),
    ]);
    await popupReleased(await Menu.new({ items }));
  }

  async function refresh() {
    try {
      const got = await invoke<Tab[]>("tab_strip");
      tabs = got.map((t) => ({ id: t.label, title: t.title, tooltip: t.path, edited: t.edited, pin: t.pin }));
      paths = new Map(got.map((t) => [t.label, t.path]));
      front = got.find((t) => t.front)?.label ?? me;
    } catch {
      tabs = [];
      front = me;
    }
    document.documentElement.classList.toggle("switching", front !== me);
  }

  /** A tab dragged to another place: shown there at once, then the app told (which tells every page of the window). */
  function moved(label: string, to: number) {
    const from = tabs.findIndex((t) => t.id === label);
    if (from < 0) return;
    const now = [...tabs];
    now.splice(to, 0, ...now.splice(from, 1));
    tabs = now;
    invoke("move_tab", { label, to }).catch(refresh);
  }

  onMount(() => {
    refresh();
    window.addEventListener("focus", refresh);
    // the events sent to this page alone (not `listen` of @tauri-apps/api/event, which hears those of every page)
    const unlisten = [
      getCurrentWebview().listen("tabs-changed", refresh),
      // shown: in front, not dimmed (before the strip is asked again)
      getCurrentWebview().listen<boolean>("tab-shown", (e) => {
        if (e.payload) document.documentElement.classList.remove("switching");
      }),
    ];
    return () => {
      window.removeEventListener("focus", refresh);
      unlisten.forEach((u) => u.then((f) => f()));
    };
  });
</script>

<TabStrip
  {tabs}
  {front}
  {extra}
  onselect={(label) => (label === me ? window.dispatchEvent(new Event(REVEAL_FRONT)) : invoke("select_tab", { label }))}
  onclose={(label) => invoke("close_tab", { label })}
  onmove={moved}
  onpin={(label) => void invoke("toggle_pin", { label })}
  onmenu={tabMenu}
/>
