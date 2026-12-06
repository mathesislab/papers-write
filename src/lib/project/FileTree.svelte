<script lang="ts" module>
  /** A pill on a file's row (papers-review: the review file). */
  export type Badge = { label: string; title: string };
  /** An item of the app's own in a file's menu, above the usual ones. */
  export type Extra = { text: string; action: () => void };
</script>

<script lang="ts">
  // The files of a project as a tree (folders first; write_core::files), then the files linked from elsewhere (each
  // with the folder it is in), shared by papers-write's sidebar and papers-review's Files. A click opens a file
  // (`onopen`); folders open and close. Right-clicked, the project's folder and its folders make a Markdown file (named
  // in a row of their own) or take files in, when the app does those; a file or folder can be shown in the Finder,
  // opened in the default app, removed from the project (a link) or moved to the Trash. The app adds its own: a pill
  // on a row (`badge`), items atop a file's menu (`extra`).
  //
  // The keys, with the tree in front (a click on a row leaves it there): Up and Down go from row to row, Right and Left
  // open and close a folder, Enter opens the file (or folder), and the file manager's keys move it to the Trash
  // (`trashKey`: ⌘⌫ at once on macOS, as the Finder; Delete asked first, ⇧Delete at once, elsewhere). A file
  // opened from the tree shows in a tab of its own, another page: that page's tree takes the keys back, on the file
  // (`FOCUS`, which the pages of an app share).

  import { popupReleased } from "./contextMenu";
  import { Menu, MenuItem, PredefinedMenuItem } from "@tauri-apps/api/menu";
  import { REVEAL, trashKey } from "../editor/platform";
  import { LogicalPosition } from "@tauri-apps/api/dpi";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount, tick, untrack } from "svelte";
  import type { Node } from "./types";
  import { FILE_ICONS, fileIcon, fileKind } from "./fileIcons";
  import { REVEAL_FRONT } from "./reveal";

  let {
    root,
    files,
    linked = [],
    front = null,
    open = $bindable([]),
    badge,
    opensOutside,
    onhead,
    onoutline,
    onsettings,
    extra,
    onopen,
    onnew,
    onadd,
    onreveal,
    ondefault,
    onunlink,
    ontrash,
    colour = null,
  }: {
    /** the path of the project folder */
    root: string;
    /** the project's colour (CSS), that of the head of the tree; none: the accent */
    colour?: string | null;
    files: Node[];
    linked?: Node[];
    /** the file in front */
    front?: string | null;
    /** the folders open (none at first) */
    open?: string[];
    badge?: (node: Node) => Badge | null;
    /** whether a file opens in another app (the default one), not in a tab: marked at the end of its row */
    opensOutside?: (node: Node) => boolean;
    /** the head (the project's folder) clicked, under which the app shows what it will (papers-write: the projects
     *  to switch to); none: the head is not a button */
    onhead?: (head: HTMLElement) => void;
    /** a file's outline asked for (its row's outline button: the Markdown and LaTeX files); none: no button */
    onoutline?: (node: Node) => void;
    /** the project's settings asked for (a gear in place of the head's folder icon); none: the folder icon */
    onsettings?: () => void;
    extra?: (node: Node) => Extra[];
    onopen: (node: Node) => void;
    /** a Markdown file of this name to make in a folder of the project */
    onnew?: (folder: string, name: string) => void;
    /** files, or folders, to add to a folder of the project */
    onadd?: (folder: string, directory: boolean) => void;
    /** a path to show in the file manager (the Finder on macOS) */
    onreveal: (path: string) => void;
    /** a file to open in the default app */
    ondefault: (path: string) => void;
    /** a linked file or folder to take out of the project (the file stays where it is) */
    onunlink?: (node: Node) => void;
    /** a file or folder of the project to move to the Trash; `now`: without asking first (⇧Delete) */
    ontrash?: (node: Node, now?: boolean) => void;
  } = $props();

  /** The file opened from the tree and when, for the page that shows it to give its tree the keys (localStorage:
   *  the pages share it). */
  const FOCUS = "file-tree-focus";

  /** the row the keys are on (a path), and the tree's element */
  let selected = $state<string | null>(null);
  let element = $state<HTMLElement>();

  /** Every node, by its path. */
  const byPath = $derived.by(() => {
    const map = new Map<string, Node>();
    const add = (nodes: Node[]) => {
      for (const n of nodes) {
        map.set(n.path, n);
        if (n.children) add(n.children);
      }
    };
    add(files);
    add(linked);
    return map;
  });

  /** The rows shown, in order (the closed folders' files are not). */
  const rows = () => [...(element?.querySelectorAll<HTMLElement>("button.item[data-path]") ?? [])];

  /** The tree given the keys on the row of `path` (the file in front if none). */
  export function focusTree(path = front) {
    selected = path ?? selected;
    const row = rows().find((r) => r.dataset.path === selected) ?? rows()[0];
    if (row) {
      selected = row.dataset.path ?? null;
      row.focus({ preventScroll: true });
      row.scrollIntoView({ block: "nearest" });
    } else element?.focus();
  }

  /** A file opened from the tree: noted for the page that will show it, then opened. */
  function openFromTree(node: Node) {
    selected = node.path;
    try {
      localStorage.setItem(FOCUS, JSON.stringify({ path: node.path, at: Date.now() }));
    } catch {}
    onopen(node);
  }

  /** The keys of the tree. */
  function keys(e: KeyboardEvent) {
    if (naming) return;
    const trash = trashKey(e);
    if (!trash && (e.altKey || e.ctrlKey || e.metaKey)) return;
    const list = rows();
    const at = list.findIndex((r) => r.dataset.path === selected);
    const node = selected ? byPath.get(selected) : undefined;
    const go = (i: number) => {
      const row = list[Math.max(0, Math.min(list.length - 1, i))];
      if (!row) return;
      selected = row.dataset.path ?? null;
      row.focus({ preventScroll: true });
      row.scrollIntoView({ block: "nearest" });
    };
    if (e.key === "ArrowDown") go(at + 1);
    else if (e.key === "ArrowUp") go(at < 0 ? 0 : at - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(list.length - 1);
    else if (e.key === "ArrowRight" && node?.kind === "folder" && !opened.has(node.path) && node.children?.length) toggle(node);
    else if (e.key === "ArrowLeft" && node?.kind === "folder" && opened.has(node.path)) toggle(node);
    else if (e.key === "Enter" && node) node.kind === "folder" ? node.children?.length && toggle(node) : !node.missing && openFromTree(node);
    else if (trash && node && ontrash && !isLinked(node.path)) {
      // the next row takes the keys, the one moved to the Trash going
      const next = list[at + 1] ?? list[at - 1];
      ontrash(node, trash === "now");
      if (next) selected = next.dataset.path ?? null;
    }
    else return;
    e.preventDefault();
  }

  /** Whether a path is of the linked files (not the project's: not moved to the Trash from here). */
  const isLinked = (path: string) => linked.some((n) => path === n.path || path.startsWith(n.path + "/"));

  // the page shows a file opened from the tree (here, or in another page's tree): its tree takes the keys back,
  // after the editor, which takes them as its text is read
  onMount(() => {
    const claim = () => {
      try {
        const asked = JSON.parse(localStorage.getItem(FOCUS) ?? "null") as { path: string; at: number } | null;
        if (!asked || asked.path !== front || Date.now() - asked.at > 4000) return;
        for (const wait of [0, 150, 500]) setTimeout(() => focusTree(asked.path), wait);
      } catch {}
    };
    claim();
    const unlisten = getCurrentWebview().listen<boolean>("tab-shown", (e) => {
      if (!e.payload) return;
      reveal(true);
      claim();
    });
    window.addEventListener("focus", claim);
    // this page's tab clicked while in front: the file shown again
    const again = () => reveal(true);
    window.addEventListener(REVEAL_FRONT, again);
    return () => {
      unlisten.then((f) => f());
      window.removeEventListener("focus", claim);
      window.removeEventListener(REVEAL_FRONT, again);
    };
  });

  const item = (text: string, action: () => void) => MenuItem.new({ text, action });
  const separator = () => PredefinedMenuItem.new({ item: "Separator" });

  /** The tools of a folder of the project: a Markdown file made in it, files and folders added to it. */
  const folderItems = (folder: string) => [
    ...(onnew ? [item("New Markdown File…", () => start(folder))] : []),
    ...(onadd ? [item("Add Files…", () => onadd(folder, false)), item("Add Folder…", () => onadd(folder, true))] : []),
  ];

  /** A right-click on the project's folder. */
  async function folderMenu(e: MouseEvent) {
    e.preventDefault();
    const tools = folderItems(root);
    const items = await Promise.all([...tools, ...(tools.length ? [separator()] : []), item(REVEAL, () => onreveal(root))]);
    await popupReleased(await Menu.new({ items }), new LogicalPosition(e.clientX, e.clientY));
  }

  /** the name of the project folder */
  const folder = $derived(root.slice(root.lastIndexOf("/") + 1));

  /** A right-click on a file or folder; `outside`: of the linked ones, `top`: at the top of its list. */
  async function menu(e: MouseEvent, node: Node, outside: boolean, top: boolean) {
    e.preventDefault();
    selected = node.path;
    const items = [];
    if (node.kind === "folder" && !outside) {
      const tools = folderItems(node.path);
      if (tools.length) items.push(...tools, separator());
    }
    const own = node.kind === "folder" ? [] : (extra?.(node) ?? []);
    if (own.length) items.push(...own.map((x) => item(x.text, x.action)));
    if (node.kind !== "folder" && !node.missing) items.push(item("Open in Default App", () => ondefault(node.path)));
    if (!node.missing) items.push(item(REVEAL, () => onreveal(node.path)));
    if (outside && top && onunlink) items.push(separator(), item("Remove Link", () => onunlink(node)));
    if (!outside && ontrash) items.push(separator(), item("Move to Trash…", () => ontrash(node)));
    // at the pointer (without a place, it opens elsewhere in the window)
    await popupReleased(await Menu.new({ items: await Promise.all(items) }), new LogicalPosition(e.clientX, e.clientY));
  }

  /** the folder a Markdown file is being named in, and the name typed so far */
  let naming = $state<{ folder: string; name: string } | null>(null);

  /** Name a new file in a folder: the folder opens, a row with the name, its name but not its ending selected. */
  function start(folder: string) {
    if (!opened.has(folder)) open = [...open, folder];
    naming = { folder, name: "untitled.md" };
  }

  /** The name is made: Enter; the file is of Markdown, so `.md` is added when it has no Markdown extension
   *  (`.qmd` is Quarto's). */
  function commit() {
    if (!naming) return;
    const { folder, name } = naming;
    naming = null;
    const file = name.trim();
    if (file) onnew?.(folder, /\.(md|markdown|qmd)$/i.test(file) ? file : `${file}.md`);
  }

  function focusName(input: HTMLInputElement) {
    input.focus();
    input.setSelectionRange(0, input.value.lastIndexOf("."));
  }

  const opened = $derived(new Set(open));

  function toggle(folder: Node) {
    open = opened.has(folder.path) ? open.filter((p) => p !== folder.path) : [...open, folder.path];
  }

  /** the file in front last shown in the tree: shown again only when another, or when its tab comes to the front */
  let revealed: string | null = null;

  /** The file in front shown in the tree: the folders it is in opened, its row scrolled to (not given the keys). Once
   *  per file, so that a folder closed by hand stays closed; `again`, as its tab comes to the front. */
  function reveal(again = false) {
    const sep = root.includes("/") ? "/" : "\\";
    if (!front || !front.startsWith(root + sep) || !files.length || (!again && revealed === front)) return;
    revealed = front;
    const parts = front.slice(root.length + 1).split(sep).slice(0, -1);
    const folders = parts.map((_, i) => root + sep + parts.slice(0, i + 1).join(sep));
    const closed = folders.filter((f) => !opened.has(f));
    if (closed.length) open = [...open, ...closed];
    const shown = front;
    void tick().then(() => rows().find((r) => r.dataset.path === shown)?.scrollIntoView({ block: "nearest" }));
  }

  $effect(() => {
    void [front, files];
    untrack(() => reveal());
  });

  /** The rows stuck at the top (the head, open folders whose files scroll under them) marked, the lowest with a
   *  shadow: rows are hidden above it. Asked as the tree scrolls and as it changes. */
  function markStuck() {
    if (!element) return;
    const sticky = [...element.querySelectorAll<HTMLElement>(".root, .folder-row.open")];
    let last: HTMLElement | null = null;
    for (const row of sticky) {
      // stuck: what holds it (the tree for the head, the folder's box) has gone further up than the row
      const holder = row.classList.contains("root") ? element : row.parentElement;
      const stuck = !!holder && holder.getBoundingClientRect().top < row.getBoundingClientRect().top - 0.5 - (row.classList.contains("root") ? 6 : 0);
      row.classList.toggle("stuck", stuck);
      row.classList.remove("last-stuck");
      if (stuck && (!last || row.getBoundingClientRect().bottom >= last.getBoundingClientRect().bottom)) last = row;
    }
    last?.classList.add("last-stuck");
  }

  $effect(() => {
    if (!element) return;
    // the box that scrolls: the nearest one above the tree that does
    let scroller: HTMLElement | null = element.parentElement;
    while (scroller && !/(auto|scroll)/.test(getComputedStyle(scroller).overflowY)) scroller = scroller.parentElement;
    if (!scroller) return;
    const box = scroller;
    box.addEventListener("scroll", markStuck, { passive: true });
    return () => box.removeEventListener("scroll", markStuck);
  });
  $effect(() => {
    void [open, files];
    void tick().then(markStuck);
  });

  /** The folder holding a path, with the home folder as ~ (empty for a path at the root). */
  function parent(path: string): string {
    const dir = path.slice(0, path.lastIndexOf("/"));
    return dir.replace(/^\/Users\/[^/]+/, "~");
  }

</script>

{#snippet chevron(open: boolean)}
  <svg class="chevron" class:open viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
    <path d="M4 2.25 7.75 6 4 9.75" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
  </svg>
{/snippet}

<!-- a file's icon: its kind's glyph (fileIcons.ts), in thin lines, a little smaller than a folder's filled icon -->
{#snippet iconOf(name: string)}
  <svg class="glyph file-glyph" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    {@html FILE_ICONS[fileIcon(name)]}
  </svg>
{/snippet}

{#snippet folderIcon()}
  <svg class="glyph" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
    <path
      d="M1.75 4.5A1.25 1.25 0 0 1 3 3.25h2.9c.33 0 .64.14.86.38l.78.87h4.46A1.25 1.25 0 0 1 13.25 5.75v5.5A1.25 1.25 0 0 1 12 12.5H3a1.25 1.25 0 0 1-1.25-1.25z"
      fill="currentColor"
      opacity="0.85"
    />
  </svg>
{/snippet}

{#snippet linkIcon()}
  <svg class="glyph link" viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
    <path
      d="M6.75 9.25a2.5 2.5 0 0 0 3.54 0l2.2-2.2a2.5 2.5 0 0 0-3.54-3.54l-.6.6M9.25 6.75a2.5 2.5 0 0 0-3.54 0l-2.2 2.2a2.5 2.5 0 0 0 3.54 3.54l.6-.6"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
    />
  </svg>
{/snippet}

<!-- The row where a new file is named, in the folder it is made in: Enter makes it, Esc (or leaving the field) does not. -->
{#snippet nameRow()}
  {#if naming}
    <div class="item naming">
      <span class="icon">{@render iconOf("new.md")}</span>
      <input
        bind:value={naming.name}
        use:focusName
        autocomplete="off"
        autocorrect="off"
        spellcheck="false"
        onkeydown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") naming = null;
        }}
        onblur={() => (naming = null)}
      />
    </div>
  {/if}
{/snippet}

<!-- The nodes at one level; a level in a folder sits in a box that draws the guide line under its folder. A linked
     node at the top is marked with a link glyph and the folder it comes from. -->
{#snippet tree(nodes: Node[], depth: number, outside: boolean)}
  {#each nodes as node (node.path)}
    {@const from = outside && depth === 0 ? parent(node.path) : ""}
    {#if node.kind === "folder"}
      {@const empty = !node.children?.length}
      {@const unfolded = (!empty && opened.has(node.path)) || naming?.folder === node.path}
      <!-- an open folder's row stays at the top while its files scroll under it (under the head and the folders it is
           in), so that it can be closed at once -->
      <div class="folder" style:--level={depth}>
      <button
        class="item folder-row"
        class:open={unfolded}
        class:empty
        class:selected={selected === node.path}
        data-path={node.path}
        onclick={() => ((selected = node.path), !empty && toggle(node))}
        oncontextmenu={(e) => menu(e, node, outside, depth === 0)}
        title={node.path}
      >
        <span class="icon">{@render folderIcon()}</span>
        {#if from}{@render linkIcon()}{/if}
        <span class="name">{node.name}</span>
        {#if from}<span class="from">{from}</span>{/if}
        <!-- the folder's arrow at the end of its row: the icons of files and folders line up at each level -->
        <span class="disclosure">{#if !empty}{@render chevron(unfolded)}{/if}</span>
      </button>
      {#if unfolded}
        <div class="children" style:--depth={depth + 1}>
          {#if naming?.folder === node.path}{@render nameRow()}{/if}
          {#if node.children}{@render tree(node.children, depth + 1, outside)}{/if}
        </div>
      {/if}
      </div>
    {:else}
      <button
        class="item"
        class:quiet={fileKind(node.name)[1] === "quiet"}
        class:front={node.path === front}
        class:missing={node.missing}
        class:selected={selected === node.path}
        data-path={node.path}
        onclick={() => !node.missing && openFromTree(node)}
        oncontextmenu={(e) => menu(e, node, outside, depth === 0)}
        aria-disabled={node.missing}
        title={node.missing ? `${node.path}: not found` : node.path}
      >
        <span class="icon">{@render iconOf(node.name)}</span>
        {#if from}{@render linkIcon()}{/if}
        <span class="name">{node.name}</span>
        {#if from}<span class="from">{from}</span>{/if}
        {#if badge?.(node)}{@const mark = badge(node)!}<span class="badge" title={mark.title}>{mark.label}</span>{/if}
        {#if onoutline && (node.kind === "markdown" || node.kind === "latex") && !node.missing}
          <!-- in to the file's outline: always on the file in front, on the others under the pointer -->
          <span
            class="to-outline"
            role="button"
            tabindex="-1"
            title="Outline of {node.name}"
            aria-label="Outline"
            onclick={(e) => (e.stopPropagation(), onoutline(node))}
            onkeydown={(e) => e.key === "Enter" && (e.stopPropagation(), onoutline(node))}
          >
            <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"><path d="M2.5 4h11M5 8h8.5M7.5 12h6" /></svg>
          </span>
        {/if}
        {#if opensOutside?.(node)}
          <svg class="outside" viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-label="Opens in another app">
            <title>Opens in another app</title>
            <path d="M15 3h6v6" /> <path d="M10 14 21 3" /> <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />
          </svg>
        {/if}
      </button>
    {/if}
  {/each}
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="tree" bind:this={element} tabindex="-1" onkeydown={keys} role="tree">
  <!-- the project's folder: the head of its tree, in the project's colour, a line under it -->
  {#if onhead}
    <!-- the head: the project's settings (a gear in place of its folder icon), and its name, which lists the projects
         to switch to -->
    <div class="root head" style:--head={colour ?? "var(--accent)"} oncontextmenu={folderMenu} role="presentation">
      {#if onsettings}
        <button class="settings" onclick={onsettings} title="Project Settings…: its settings, and what was found in its folder" aria-label="Project Settings">
          <svg class="glyph" viewBox="0 0 24 24" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915" />
            <circle cx="12" cy="12" r="3" />
          </svg>
        </button>
      {:else}
        {@render folderIcon()}
      {/if}
      <button class="switch" title="Switch project ({root})" onclick={(e) => onhead(e.currentTarget.parentElement as HTMLElement)}>
        <span class="name">{folder}</span>
        <svg class="more" viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
          <path d="M2.75 4.5 6 7.75 9.25 4.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
    </div>
  {:else}
    <div class="root" style:--head={colour ?? "var(--accent)"} title={root} oncontextmenu={folderMenu} role="presentation">
      {@render folderIcon()}
      <span class="name">{folder}</span>
    </div>
  {/if}
  <div class="level" style:--depth={0}>
    {#if naming?.folder === root}{@render nameRow()}{/if}
    {@render tree(files, 0, false)}
  </div>
  {#if linked.length}
    <h4>Linked</h4>
    <div class="level" style:--depth={0}>
      {@render tree(linked, 0, true)}
    </div>
  {/if}
</div>

<style>
  .tree {
    /* a row's height, and the head's: where the open folders stick while their files scroll */
    --row: 24px;
    --head-height: 32px;
    padding: 0 6px 10px;
  }
  /* the project's folder, the head of its tree: tinted, a line under it */
  .root {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 6px 0 4px;
    padding: 5px 8px;
    font-weight: 600;
    white-space: nowrap;
    border-radius: 5px 5px 0 0;
    background: color-mix(in srgb, var(--head) 22%, var(--sidebar, var(--bg)));
    border-bottom: 2px solid var(--head);
    /* the head stays at the top while the files scroll */
    position: sticky;
    top: 0;
    z-index: 6;
    height: var(--head-height);
    box-sizing: border-box;
  }
  /* the head as a button: the projects to switch to under it */
  .root.head {
    padding: 0 4px 0 2px;
    gap: 2px;
  }
  .head button {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 6px;
    font: inherit;
    font-weight: 600;
    color: inherit;
    text-align: left;
    background: none;
    border: none;
    border-radius: 5px;
    cursor: pointer;
  }
  /* drawn on the head's own colour, never see-through: the head is stuck over the files */
  .head button:hover {
    background: color-mix(in srgb, var(--head) 22%, color-mix(in srgb, var(--fg) 8%, transparent));
  }
  .head .settings {
    flex: none;
    padding: 0 5px;
  }
  .head .switch {
    flex: 1;
    min-width: 0;
  }
  .root.head .name {
    flex: 0 1 auto;
  }
  .more {
    flex: none;
    color: var(--muted);
  }
  .head .switch:hover .more {
    color: var(--fg);
  }
  .root .glyph {
    color: var(--head);
    opacity: 1;
  }
  h4 {
    margin: 12px 8px 3px;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: var(--row);
    box-sizing: border-box;
    /* scrolled to (the file in front, the keys' row): below the head and the open folders stuck above it */
    scroll-margin-top: calc(var(--head-height) + var(--depth) * var(--row));
    font: inherit;
    color: inherit;
    text-align: left;
    background: none;
    border: none;
    border-radius: 5px;
    padding: 3px 8px 3px calc(8px + var(--depth) * 14px);
    white-space: nowrap;
  }
  .item:hover:not(.missing, .naming) {
    background: var(--chip);
  }
  /* an open folder's row, stuck under the head and the folders it is in while its files scroll: drawn on the
     sidebar's colour; the lowest one stuck has a shadow, as the rows above it are hidden */
  .folder-row.open {
    position: sticky;
    top: calc(var(--head-height) + var(--level) * var(--row));
    z-index: calc(5 - var(--level));
    background: var(--sidebar, var(--bg));
  }
  .folder-row.open:hover {
    background: linear-gradient(var(--chip), var(--chip)) var(--sidebar, var(--bg));
  }
  .folder-row:global(.stuck) {
    border-radius: 0;
  }
  .folder-row:global(.last-stuck),
  .root:global(.last-stuck) {
    box-shadow: 0 4px 5px -3px rgba(0, 0, 0, 0.35);
  }
  /* the row the keys are on */
  .item.selected {
    outline: 1px solid color-mix(in srgb, var(--accent) 60%, transparent);
    outline-offset: -1px;
  }
  .tree:focus {
    outline: none;
  }
  .item.front {
    background: var(--selection);
  }
  .item.missing {
    opacity: 0.5;
  }
  .naming input {
    flex: 1;
    min-width: 0;
    padding: 1px 5px;
    border: 1px solid var(--accent);
    border-radius: 4px;
    background: var(--bg);
    color: var(--fg);
    font: inherit;
    outline: none;
    -webkit-user-select: text;
    user-select: text;
  }
  /* a folder's or a file's icon, the same size: the names line up */
  .icon {
    flex: none;
    width: 16px;
    display: flex;
    justify-content: center;
  }
  /* a folder's contents: a guide line under the folder's icon spans them */
  .children {
    position: relative;
  }
  .children::before {
    content: "";
    position: absolute;
    top: 0;
    bottom: 2px;
    left: calc(8px + 8px + (var(--depth) - 1) * 14px - 0.5px);
    border-left: 1px solid var(--line);
    pointer-events: none;
  }
  .disclosure {
    margin-left: auto;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    flex: none;
    border-radius: 4px;
    color: var(--muted);
  }
  .item:hover:not(.missing) .disclosure:not(:empty) {
    background: color-mix(in srgb, var(--fg) 12%, transparent);
    color: var(--fg);
  }
  .chevron {
    transition: transform 0.12s ease;
  }
  .chevron.open {
    transform: rotate(90deg);
  }
  .glyph {
    flex: none;
    color: var(--muted);
  }
  /* files: their glyph's lines closer to the text's colour than the folders' grey; the files one neither edits nor
     looks at (fileIcons.ts: configuration, logs, built files…) muted, name and glyph */
  .file-glyph {
    color: color-mix(in srgb, var(--fg) 62%, transparent);
  }
  .item.quiet .name {
    color: var(--muted);
  }
  .item.quiet .file-glyph {
    color: var(--muted);
    opacity: 0.7;
  }
  .item.empty .name {
    color: var(--muted);
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* the folder a linked node is in, dimmed and cut short first */
  .from {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--muted);
    opacity: 0.75;
    font-size: 11px;
  }
  /* the app's pill on a file's row (papers-review: the review) */
  /* a file that opens in another app: Lucide's external-link, small and muted, at the end of its row */
  /* the way in to a file's outline, at the end of its row */
  .to-outline {
    flex: none;
    margin-left: auto;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 20px;
    height: 18px;
    border-radius: 4px;
    color: var(--muted);
    visibility: hidden;
  }
  .badge + .to-outline {
    margin-left: 4px;
  }
  .item.front .to-outline,
  .item:hover .to-outline {
    visibility: visible;
  }
  .to-outline:hover {
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 12%, transparent);
  }
  .outside {
    flex: none;
    margin-left: auto;
    color: var(--muted);
    opacity: 0.7;
  }
  .badge + .outside {
    margin-left: 4px;
  }
  .badge {
    flex: none;
    margin-left: auto;
    padding: 1px 6px;
    border-radius: 8px;
    background: var(--selection);
    color: var(--accent);
    font-size: 10px;
    font-weight: 600;
    line-height: 1.4;
  }
</style>
