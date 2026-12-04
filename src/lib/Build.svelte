<script lang="ts">
  import { showMenu } from "papers-write/project";
  // The builds of a document, over its editor: Build (⇧⌘B), Build and Show (⌥⇧⌘B) and Marked-up PDF… of the Build
  // menu come to `run`. The document is written first (`flush`), then the backend runs texmark or Quarto (and for the marked-up
  // PDF latexdiff and latexmk; for a .tex document latexmk, and latexdiff) and tells only the status: `build-status`, shown in the foot of the window, where it stays: a split button
  // (Build, Building…, Built 14:02, Build failed) whose click builds and shows the PDF, its ▾ the builds to choose
  // from (Build, Build and Show, Marked-up PDF…, Show PDF), and a button for the errors when there are some. A failure, or LaTeX errors in a PDF that was made, are listed in a sheet with the log's
  // path. The marked-up PDF asks first which earlier version: the tags and the last commits of the file in git, or
  // another file. The error of a .tex document at one of its own lines (`here`), or of a Markdown build at the line it
  // was matched to (`md_line`), is a button: it takes the cursor to the line (`ongoto`).

  import { invoke } from "@tauri-apps/api/core";
  import { REVEAL, keys } from "papers-write/editor";
  import { LogicalPosition } from "@tauri-apps/api/dpi";
  import { CheckMenuItem, Menu, MenuItem, PredefinedMenuItem } from "@tauri-apps/api/menu";
  import { onMount } from "svelte";
  import { listen } from "$lib/events";
  import { overPage } from "$lib/overlay.svelte";

  type LatexError = { message: string; line: number | null; file: string | null; here: boolean; context: string | null; md_line: number | null };
  type Status = {
    what: "build" | "diff";
    /** "external": a profile built elsewhere, only followed */
    /** "kept": not built, the watch in the background keeps its PDF */
    state: "building" | "done" | "failed" | "external" | "kept";
    seconds: number | null;
    pdf: string | null;
    /** the output made when it is no PDF (HTML, slides, PowerPoint) */
    output: string | null;
    log: string | null;
    errors: LatexError[];
    message: string | null;
  };
  type Revision = { rev: string; label: string; kind: "tag" | "commit"; detail: string };

  let {
    flush,
    can = true,
    shown = true,
    onfocus,
    ongoto,
  }: {
    flush: () => unknown;
    /** a document that builds (Markdown, LaTeX): the mark shows before a build */
    can?: boolean;
    /** View ▸ Show Build: the button shown at all (off: hidden, what is building too) */
    shown?: boolean;
    onfocus?: () => void;
    ongoto?: (line: number) => void;
  } = $props();

  let status = $state<Status | null>(null);
  /** the sheet of errors is shown */
  let sheet = $state(false);
  /** the choice of an earlier version: the versions in git, or the error that kept them from being listed */
  let choosing = $state<{ revisions: Revision[]; error?: string } | null>(null);
  /** what went wrong before a build could start (the document is not saved) */
  let refused = $state("");
  /** when the last build ended */
  let ended = $state<Date | null>(null);

  /** the build profiles of the document's project (`.papers-write/build/*.toml`) and the one active */
  type Profile = { name: string; command: string; pdf: string | null; run: "build" | "watch" | "external" };
  /** what runs in the background of the project: "watching" (started here), "elsewhere" (the same command started in
   *  a terminal, followed), "ended" (its command exited), "paused" (chosen, not started), "busy" (building now) */
  type Background = { name: string; file: string | null; state: "busy" | "watching" | "failed" | "elsewhere" | "ended" | "paused"; log: string | null };
  type Profiles = { profiles: Profile[]; active: string | null; background: Background | null; kept: string | null; on_save: boolean; wrong: string[]; folder: string | null; default: string };
  let profiles = $state<Profiles | null>(null);
  const loadProfiles = async () => (profiles = await invoke<Profiles>("build_profiles").catch(() => null));
  /** the active profile's name, said after what the button says */
  const named = $derived((profiles?.active ? ` · ${profiles.active}` : "") + (profiles?.on_save ? " · on save" : ""));
  /** the background, said after it */
  const BACKGROUND = { busy: "building", watching: "watching", failed: "its last build failed", elsewhere: "watching (terminal)", ended: "ended", paused: "paused" };
  /** the background's button: ▶ starts what is paused (or ended), ❚❚ pauses what runs (still chosen) */
  const behind = $derived(profiles?.background ?? null);
  const running = $derived(behind?.state === "busy" || behind?.state === "watching" || behind?.state === "failed");
  // while something runs in the background, its state looked at every second or two (building, watching, ended)
  $effect(() => {
    if (!running && behind?.state !== "elsewhere") return;
    const timer = setInterval(() => void loadProfiles(), 1500);
    return () => clearInterval(timer);
  });
  async function playPause() {
    if (!behind || behind.state === "elsewhere") return;
    // its last build failed: its log in a tab (the menu's Keep Building (watch) pauses it)
    if (behind.state === "failed" && behind.log) return void request("open_document", { path: behind.log });
    profiles = (await request<Profiles>("background_play", { play: !running })) ?? profiles;
  }
  const commandOf = (name: string) => profiles?.profiles.find((p) => p.name === name)?.command ?? name;

  const errors = $derived(status?.errors.length ?? 0);
  const label = $derived(
    status?.state === "external"
      ? `Built elsewhere${named}`
      : status?.state === "kept"
        ? `Kept by the watch${named}`
        : labelOf() + (status?.state === "building" ? "" : named),
  );
  function labelOf(): string {
    return !status
      ? "Build"
      : status.state === "building"
        ? status.what === "diff"
          ? "Making the marked-up PDF…"
          : "Building…"
        : status.state === "done"
          ? `${status.what === "diff" ? "Marked-up PDF" : "Built"} ${ended?.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) ?? ""}`
          : `${status.what === "diff" ? "Marked-up PDF" : "Build"} failed`;
  }
  const title = $derived(
    keys(
      (status?.state === "external"
        ? `${status.message ?? ""}. Show the PDF (⌥⇧⌘B)`
        : status?.state === "done"
          ? `Made in ${status.seconds?.toFixed(1)} s. Build and Show (⌥⇧⌘B)`
          : "Build and Show (⌥⇧⌘B)") +
        `\nBuild (⇧⌘B) runs: ${profiles?.active ? commandOf(profiles.active) : "this document"}` +
        (profiles?.background ? `\nIn the background: ${commandOf(profiles.background.name)} (${BACKGROUND[profiles.background.state]})` : ""),
    ),
  );

  /** A format's name in the menu: `revealjs` as "HTML (reveal.js)", an extension's (`talk-revealjs`) with its name. */
  function formatName(format: string): string {
    const NAMES: Record<string, string> = {
      pdf: "PDF",
      html: "HTML",
      revealjs: "HTML (reveal.js)",
      beamer: "PDF (Beamer)",
      typst: "PDF (Typst)",
      pptx: "PowerPoint",
      docx: "Word",
      odt: "OpenDocument",
      epub: "EPUB",
      latex: "LaTeX",
      gfm: "Markdown",
    };
    const dash = format.lastIndexOf("-");
    const base = format.slice(dash + 1);
    const name = NAMES[base] ?? base;
    return dash < 0 ? name : `${name}, ${format.slice(0, dash)}`;
  }

  type Outputs = { outputs: string[]; chosen: string };

  /** The ▾ beside the button: the builds to choose from, the output Build makes, and what was made last. */
  async function menu(e: MouseEvent) {
    const at = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const pdf = status?.state === "done" ? status.pdf : null;
    const output = status?.state === "done" ? status.output : null;
    const outputs = await invoke<Outputs>("build_outputs").catch(() => null);
    const choose = async (to: string) => void (await request("set_build_output", { to }));
    const items = await Promise.all([
      MenuItem.new({ text: "Build", accelerator: "Shift+CmdOrCtrl+B", action: () => void run("build") }),
      MenuItem.new({ text: "Build and Show", accelerator: "Alt+Shift+CmdOrCtrl+B", action: () => void run("build-show") }),
      ...(outputs && outputs.outputs.length > 1
        ? [
            PredefinedMenuItem.new({ item: "Separator" }),
            MenuItem.new({ text: "Output", enabled: false }),
            ...outputs.outputs.map((to) => CheckMenuItem.new({ text: formatName(to), checked: to === outputs.chosen, action: () => void choose(to) })),
          ]
        : []),
      PredefinedMenuItem.new({ item: "Separator" }),
      MenuItem.new({ text: "Marked-up PDF…", action: () => void run("marked-up") }),
      ...(pdf ? [MenuItem.new({ text: "Show PDF", action: () => void request("open_document", { path: pdf }) })] : []),
      ...(output
        ? [MenuItem.new({ text: output.endsWith(".html") ? "Open in Browser" : "Show Output", action: () => void request("open_output", { path: output }) })]
        : []),
      ...(await profileItems()),
    ]);
    await showMenu(await Menu.new({ items }), new LogicalPosition(at.left, at.top));
  }

  /** The build profiles in the ▾: none (the document in front, by texmark, Quarto or latexmk) or one of the project's,
   *  the active one ticked; and the folder of the profiles. */
  async function profileItems() {
    await loadProfiles();
    if (!profiles?.folder) return [];
    const choose = async (name: string | null) => {
      profiles = (await request<Profiles>("set_build_profile", { name })) ?? profiles;
      status = null;
    };
    const behind = async (name: string | null) => (profiles = (await request<Profiles>("set_background", { name })) ?? profiles);
    const RUNS = { build: "", watch: " (kept running)", external: " (built elsewhere)" };
    const now = profiles.profiles.filter((p) => p.run === "build" || p.run === "external");
    const background = profiles.profiles.filter((p) => p.run === "watch");
    // a Build With profile making the PDF the running watch keeps: not built while it runs
    const keptBy = (p: Profile) => (p.run === "build" && profiles?.kept && p.pdf === profiles.kept ? " (kept by the watch)" : "");
    const onSave = async (on: boolean) => (profiles = (await request<Profiles>("set_build_on_save", { on })) ?? profiles);
    const on = profiles.background?.name;
    return [
      PredefinedMenuItem.new({ item: "Separator" }),
      MenuItem.new({ text: "Build With", enabled: false }),
      CheckMenuItem.new({ text: profiles.default, checked: !profiles.active, action: () => void choose(null) }),
      ...now.map((p) => CheckMenuItem.new({ text: `${p.name}${RUNS[p.run]}${keptBy(p)}`, checked: profiles?.active === p.name, action: () => void choose(p.name) })),
      PredefinedMenuItem.new({ item: "Separator" }),
      CheckMenuItem.new({ text: "Also Build on Save", checked: profiles.on_save, action: () => void onSave(!profiles?.on_save) }),
      ...(background.length
        ? [
            PredefinedMenuItem.new({ item: "Separator" }),
            MenuItem.new({ text: "Keep Building (watch)", enabled: false }),
            CheckMenuItem.new({ text: "Off", checked: !on, action: () => void behind(null) }),
            ...background.map((p) => CheckMenuItem.new({ text: `${p.name}${RUNS[p.run]}`, checked: on === p.name, action: () => void behind(p.name) })),
          ]
        : []),
      PredefinedMenuItem.new({ item: "Separator" }),
      ...(profiles.wrong.length ? [MenuItem.new({ text: `${profiles.wrong.length} profile file${profiles.wrong.length === 1 ? "" : "s"} not read`, enabled: false })] : []),
      MenuItem.new({ text: "Build Profiles…", action: () => void request("reveal_profiles") }),
    ];
  }

  /** The status, and the sheet for what failed. */
  function told(next: Status) {
    status = next;
    refused = "";
    sheet = next.state === "failed";
    if (next.state !== "building") {
      ended = new Date();
      void loadProfiles();
    }
  }

  async function request<T>(command: string, args: Record<string, unknown> = {}): Promise<T | undefined> {
    try {
      refused = "";
      return await invoke<T>(command, args);
    } catch (e) {
      refused = String(e);
    }
  }

  /** The menu's commands: "build", "build-show", "marked-up". */
  export async function run(what: string) {
    if (what !== "build" && what !== "build-show" && what !== "marked-up") return;
    await flush();
    if (what === "marked-up") {
      try {
        choosing = { revisions: await invoke<Revision[]>("revisions") };
      } catch (e) {
        refused = String(e);
      }
    } else {
      await request("build", { show: what === "build-show" });
    }
  }

  async function chooseVersion(earlier: { kind: "git"; rev: string; label: string } | { kind: "file"; path: string }) {
    choosing = null;
    await request("marked_up", { earlier });
    onfocus?.();
  }

  async function chooseFile() {
    const path = await request<string | null>("earlier_file");
    if (path) await chooseVersion({ kind: "file", path });
  }

  function close() {
    sheet = false;
    choosing = null;
    onfocus?.();
  }

  const nameOf = (file: string) => file.split("/").pop() ?? file;
  /** The keys to a sheet as it opens, so Esc reaches it. */
  const grab = (node: HTMLElement) => node.focus();

  onMount(() => {
    loadProfiles();
    const unlisten = listen<Status>("build-status", (e) => told(e.payload));
    // chosen in Build ▸ Build With or Keep Building (watch) (outside macOS)
    const unlistenChosen = listen("profiles-changed", () => void loadProfiles());
    // the background of the project as the tab comes in front (chosen from another of its tabs, or its command ended)
    const shown = () => document.visibilityState === "visible" && void loadProfiles();
    document.addEventListener("visibilitychange", shown);
    window.addEventListener("focus", shown);
    return () => {
      void unlisten.then((f) => f());
      void unlistenChosen.then((f) => f());
      document.removeEventListener("visibilitychange", shown);
      window.removeEventListener("focus", shown);
    };
  });
</script>

{#if refused}
  <button class="mark error" onclick={() => (refused = "")} title="{refused} (a click dismisses it)">{refused}</button>
{:else if shown && (status || can || !!profiles?.profiles.length)}
  <!-- a click builds and shows the PDF; the ▾ is the other builds; what went wrong is a button of its own -->
  <div class="split" class:error={status?.state === "failed"}>
    <button class="mark" onclick={() => status?.state !== "building" && run("build-show")} {title}>
      {#if status?.state === "building"}<span class="spin" aria-hidden="true"></span>{:else}
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round">
          <path d="M4 1.75h5.5L12.5 4.75v9.5h-8.5z" /><path d="M9.25 1.75v3.25h3.25" />
        </svg>
      {/if}{label}
    </button>
    <button class="more" onclick={menu} title="Build, Build and Show, Marked-up PDF…" aria-label="Builds">
      <svg viewBox="0 0 10 10" width="8" height="8" aria-hidden="true"><path d="M2 3.5l3 3 3-3" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" /></svg>
    </button>
  </div>
  {#if behind}
    <button
      class="behind {behind.state}"
      onclick={playPause}
      title="{commandOf(behind.name)}: {BACKGROUND[behind.state]}. {behind.state === 'elsewhere' ? 'Started in a terminal: stopped there' : behind.state === 'failed' ? 'A click shows its log' : running ? 'A click pauses it (still chosen)' : 'A click starts it'}"
    >
      {running || behind.state === "elsewhere" ? "●" : "▶"} {behind.name}{behind.file ? `: ${behind.file}` : ""}{behind.state === "elsewhere" ? " (terminal)" : behind.state === "ended" ? " (ended)" : behind.state === "failed" ? " (failed)" : ""}
    </button>
  {/if}
  {#if status && status.state !== "building" && (status.state === "failed" || errors)}
    <button class="errors" onclick={() => (sheet = true)} title="Show the errors">
      {status.state === "failed" ? "Show why" : `${errors} LaTeX error${errors === 1 ? "" : "s"}`}
    </button>
  {/if}
{/if}

{#if sheet && status && status.state !== "building"}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="sheet" role="dialog" {@attach overPage} aria-label="Build errors" tabindex="-1" onkeydown={(e) => e.key === "Escape" && close()} use:grab>
    <header>
      <b>{status.state === "failed" ? (status.what === "diff" ? "Marked-up PDF failed" : "Build failed") : "LaTeX errors"}</b>
      <button onclick={close}>Close</button>
    </header>
    {#if status.message}<pre>{status.message}</pre>{/if}
    {#if status.errors.length}
      <ul>
        {#each status.errors.slice(0, 10) as error, i (i)}
          <li>
            <span class="message">{error.message}</span>
            {#if error.md_line !== null}
              <button class="goto" onclick={() => (close(), ongoto?.(error.md_line!))} title="Go to the line">line {error.md_line}{error.context ? `: ${error.context}` : ""}</button>
            {:else if error.here && error.line !== null}
              <button class="goto" onclick={() => (close(), ongoto?.(error.line!))} title="Go to the line">line {error.line}{error.context ? `: ${error.context}` : ""}</button>
            {:else if error.line !== null}<span class="where">{error.file ? `${nameOf(error.file)} line` : "tex line"} {error.line}{error.context ? `: ${error.context}` : ""}</span>{/if}
          </li>
        {/each}
      </ul>
      {#if status.errors.length > 10}<p class="where">and {status.errors.length - 10} more, in the log</p>{/if}
    {/if}
    {#if status.log}
      {@const log = status.log}
      <p class="where" title={log}>Log: <code>{log}</code></p>
      <div class="buttons">
        <button onclick={() => request("reveal", { path: log })}>{REVEAL}</button>
        <button onclick={() => request("open_document", { path: log })}>Open Log</button>
      </div>
    {/if}
  </div>
{/if}

{#if choosing}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div class="sheet" role="dialog" {@attach overPage} aria-label="Marked-up PDF" tabindex="-1" onkeydown={(e) => e.key === "Escape" && close()} use:grab>
    <header>
      <b>Marked-up PDF against…</b>
      <button onclick={close}>Cancel</button>
    </header>
    {#if choosing.revisions.length}
      <ul class="versions">
        {#each choosing.revisions as v (v.kind + v.rev)}
          <li>
            <button onclick={() => chooseVersion({ kind: "git", rev: v.rev, label: v.label })}>
              <span class="kind">{v.kind === "tag" ? "tag" : "commit"}</span>
              <b>{v.label}</b>
              <span class="where">{v.detail}</span>
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="where">The document is not in a git repository with earlier versions (tags, or commits that touched it).</p>
    {/if}
    <div class="buttons"><button onclick={chooseFile}>Another file…</button></div>
  </div>
{/if}

<style>
  /* what runs in the background: ● running (a click pauses it), ▶ paused or ended (a click starts it) */
  .behind {
    font: inherit;
    font-size: 11.5px;
    margin-left: 6px;
    padding: 1px 8px;
    border-radius: 5px;
    border: 1px solid var(--border, #888);
    background: transparent;
    color: var(--muted, #888);
    white-space: nowrap;
    cursor: pointer;
  }
  .behind.watching,
  .behind.elsewhere {
    color: #2f9e57;
    border-color: #2f9e57;
  }
  .behind.failed {
    color: var(--error, #c4321f);
    border-color: var(--error, #c4321f);
  }
  .behind.busy {
    color: #d08a0a;
    border-color: #d08a0a;
    animation: pulse 1.2s ease-in-out infinite;
  }
  @keyframes pulse {
    50% {
      opacity: 0.55;
    }
  }
  .behind.paused,
  .behind.ended {
    color: var(--accent, #2f6fde);
    border-color: var(--accent, #2f6fde);
  }
  .goto {
    display: block;
    font: inherit;
    font-size: 12px;
    color: var(--accent);
    background: none;
    border: none;
    padding: 0;
    text-align: left;
    cursor: pointer;
  }
  .split {
    display: inline-flex;
    flex: none;
    align-items: stretch;
    border: 1px solid var(--line);
    border-radius: 6px;
    overflow: hidden;
  }
  .mark,
  .more,
  .errors {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font: inherit;
    font-size: 11.5px;
    color: var(--muted);
    background: none;
    border: none;
    padding: 1px 7px;
    white-space: nowrap;
  }
  .more {
    padding: 1px 5px;
    border-left: 1px solid var(--line);
  }
  .mark:hover,
  .more:hover,
  .errors:hover {
    color: var(--fg);
    background: var(--chip);
  }
  .split.error .mark,
  .errors {
    color: var(--error);
  }
  .errors {
    flex: none;
    border-radius: 5px;
  }
  .mark.error {
    color: var(--error);
    border-radius: 5px;
  }
  .spin {
    display: inline-block;
    width: 9px;
    height: 9px;
    border: 1.5px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: turn 0.8s linear infinite;
  }
  @keyframes turn {
    to {
      transform: rotate(360deg);
    }
  }
  .sheet {
    position: absolute;
    z-index: 6;
    top: 12px;
    right: 14px;
    width: min(460px, calc(100% - 28px));
    max-height: calc(100% - 60px);
    overflow: auto;
    box-sizing: border-box;
    padding: 10px 14px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.18);
    font-size: 12.5px;
    outline: none;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  ul {
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }
  li {
    padding: 3px 0;
  }
  li .message {
    display: block;
  }
  .where {
    display: block;
    color: var(--muted);
    font-size: 11.5px;
    overflow-wrap: anywhere;
  }
  p.where {
    margin: 8px 0 0;
  }
  pre {
    margin: 8px 0 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 11.5px;
    color: var(--error);
  }
  .buttons {
    margin-top: 10px;
    display: flex;
    gap: 6px;
  }
  .sheet button {
    font: inherit;
    color: var(--fg);
    background: none;
    border: 1px solid var(--border);
    border-radius: 5px;
    padding: 1px 6px;
  }
  .sheet button:hover {
    background: var(--chip);
  }
  .versions button {
    display: block;
    width: 100%;
    text-align: left;
    border-color: transparent;
    padding: 3px 6px;
  }
  .kind {
    display: inline-block;
    min-width: 46px;
    color: var(--muted);
    font-size: 11px;
  }
  code {
    font-size: 11px;
  }
</style>
