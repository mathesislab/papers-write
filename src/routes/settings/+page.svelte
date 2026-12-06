<script lang="ts">
  // The Settings window (⌘,), set out as Papers Review's: a bar of tabs (⌘1…⌘4), the tab shown, which scrolls, and
  // the line at its foot. Editor: the font and size, what Tab puts in, the readable line length, line numbers, spelling,
  // saving as the text is typed, the preview following the cursor, the symbols typed (the defaults each turned off if
  // not wanted, and the user's own).
  // Review: the user's name, e-mail and colour (empty: from the git configuration, as before). Build: where texmark,
  // Quarto, latexmk and pandoc are (empty: found as usual, which the hint says). Window: the projects in one window or each in its own, the menu bar icon,
  // the appearance (light, dark or the system's).
  // Every change is kept at once (settings.json of the app's data folder); the windows are told as it changes.

  import { invoke } from "@tauri-apps/api/core";
  import { keys as keyNames } from "papers-write/editor";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { listen } from "$lib/events";
  import { Updates } from "$lib/updates.svelte";
  import "$lib/theme.css";
  import "$lib/settings.css";
  import { DEFAULTS, REVIEW_COLOURS } from "papers-write/editor";
  import type { EditorFont, Indent } from "papers-write/editor";
  import { watchSettings, type Settings } from "$lib/settings";

  const TABS = [
    { id: "editor", name: "Editor" },
    { id: "review", name: "Review" },
    { id: "build", name: "Build" },
    { id: "read-aloud", name: "Read Aloud" },
    { id: "window", name: "Window" },
    { id: "updates", name: "Updates" },
  ] as const;
  type Tab = (typeof TABS)[number]["id"];

  const FONTS: [EditorFont, string][] = [
    ["system", "System"],
    ["serif", "Serif"],
    ["mono", "Monospace"],
  ];
  const INDENTS: [Indent, string][] = [
    ["two", "2 spaces"],
    ["four", "4 spaces"],
    ["tab", "A tab"],
  ];
  type Tool = "texmark" | "quarto" | "latexmk" | "pandoc";
  const TOOLS: { name: Tool; field: "texmark_path" | "quarto_path" | "latexmk_path" | "pandoc_path"; hint: string }[] = [
    { name: "texmark", field: "texmark_path", hint: "Markdown to LaTeX and PDF (Build)" },
    { name: "quarto", field: "quarto_path", hint: "Markdown to PDF where the project says so, and .qmd (Build)" },
    { name: "latexmk", field: "latexmk_path", hint: "LaTeX documents and the marked-up PDF" },
    { name: "pandoc", field: "pandoc_path", hint: "The preview and the Word exchange" },
  ];

  let settings = $state<Settings | null>(null);
  /** the speech tools found, for Read Aloud */
  let speakers = $state<{ name: string; command: string }[]>([]);
  void invoke<{ name: string; command: string }[]>("speakers_found").then((s) => (speakers = s)).catch(() => {});
  let tab = $state<Tab>("editor");
  /** where each tool is found as usual: the path, or null; undefined until asked */
  let found = $state<Record<Tool, string | null> | undefined>();
  /** the sequence and the replacement of a pair being added */
  let keys = $state("");
  let insert = $state("");
  const addable = $derived(keys.length >= 2 && insert !== "");

  function save() {
    if (settings) invoke("set_settings", { settings: $state.snapshot(settings) });
  }

  async function choose(tool: (typeof TOOLS)[number]) {
    if (!settings) return;
    const file = await invoke<string | null>("choose_tool", { name: tool.name });
    if (!file) return;
    settings[tool.field] = file;
    save();
  }

  /** The pairs of the user, but for those of `sequence`. */
  const without = (sequence: string) => (settings?.symbols ?? []).filter(([k]) => k !== sequence);
  /** Whether a default sequence is turned off: a pair of the user gives it an empty replacement. */
  const off = (sequence: string) => !!settings?.symbols.some(([k, v]) => k === sequence && !v);

  function turn(sequence: string, on: boolean) {
    if (!settings) return;
    settings.symbols = on ? without(sequence) : [...without(sequence), [sequence, ""]];
    save();
  }

  function add() {
    if (!settings || !addable) return;
    settings.symbols = [...without(keys), [keys, insert]];
    [keys, insert] = ["", ""];
    save();
  }

  function remove(sequence: string) {
    if (!settings) return;
    settings.symbols = without(sequence);
    save();
  }

  function setColour(colour: number | null) {
    if (!settings) return;
    settings.review_colour = colour;
    save();
  }

  const updates = new Updates();

  /** A tab the app names (`settings#updates`, or told as `section`): shown; the updates also looked for, unless one is
   *  found (Check for Updates… of the menu). */
  function show(section: string) {
    const named = TABS.find((t) => t.id === section);
    if (!named) return;
    tab = named.id;
    if (section === "updates") updates.lookFor();
  }

  onMount(() => {
    invoke<Record<Tool, string | null>>("tools_found").then((f) => (found = f));
    updates.load().then(() => show(location.hash.slice(1)));
    const unlisten = listen<string>("section", (e) => show(e.payload));
    const unwatch = watchSettings((s) => (settings = s));
    return () => {
      unlisten.then((f) => f());
      unwatch();
    };
  });

  /** what is looked for in all the tabs: the rows whose label or hint has it, shown together (a section whose title
   *  has it, all its rows) */
  let query = $state("");
  let search = $state<HTMLInputElement>();
  let panels = $state<HTMLElement>();
  const searching = $derived(query.trim().length > 0);
  /** a row found for the search */
  let matched = $state(true);
  $effect(() => {
    const q = query.trim().toLowerCase();
    if (!panels || !settings) return;
    const has = (el: Element | null | undefined) => (el?.textContent ?? "").toLowerCase().includes(q);
    let anywhere = false;
    for (const panel of panels.querySelectorAll<HTMLElement>(".panel")) {
      let any = false;
      for (const section of panel.querySelectorAll<HTMLElement>("section")) {
        const titled = has(section.querySelector("h2"));
        const rows = [...section.querySelectorAll<HTMLElement>(".row")];
        let shown = 0;
        for (const row of rows) {
          const hit = !q || titled || has(row);
          row.classList.toggle("unmatched", !hit);
          if (hit) shown++;
        }
        const hit = !q || titled || shown > 0 || (rows.length === 0 && has(section));
        section.classList.toggle("unmatched", !hit);
        any ||= hit;
      }
      panel.classList.toggle("matched", !!q && any);
      anywhere ||= any;
    }
    matched = !q || anywhere;
  });

  /** ⌘1…⌘4 show a tab. Esc with no field in focus closes the window (a field gives up the focus first). */
  function key(e: KeyboardEvent) {
    // ⌘F: the search
    if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      search?.focus();
      search?.select();
      return;
    }
    const n = e.metaKey && !e.shiftKey && !e.altKey && !e.ctrlKey ? Number(e.code.replace("Digit", "")) : NaN;
    if (n >= 1 && n <= TABS.length) {
      e.preventDefault();
      tab = TABS[n - 1].id;
      query = "";
      return;
    }
    if (e.key !== "Escape") return;
    // the search emptied first
    if (searching && document.activeElement === search) {
      query = "";
      return;
    }
    const field = document.activeElement;
    if (field instanceof HTMLElement && field !== document.body) field.blur();
    else getCurrentWindow().close();
  }
</script>

<svelte:window onkeydown={key} />

{#if settings}
  <main class="settings">
    <div class="tabs" role="tablist" aria-label="Settings">
      {#each TABS as t, i (t.id)}
        <button
          role="tab"
          id="tab-{t.id}"
          aria-selected={tab === t.id}
          aria-controls="panel-{t.id}"
          class:on={!searching && tab === t.id}
          title={keyNames(`⌘${i + 1}`)}
          onclick={() => ((tab = t.id), (query = ""))}>{t.name}</button
        >
      {/each}
      <input class="search" type="search" placeholder="Search" aria-label="Search the settings" title={keyNames("⌘F")} bind:this={search} bind:value={query} />
    </div>

    <div class="panels" class:searching bind:this={panels}>

    <div class="panel" role="tabpanel" id="panel-editor" aria-labelledby="tab-editor" hidden={!searching && tab !== "editor"}>
      <section>
        <h2>Editor</h2>
        <label class="row">
          <span>
            <span class="label">Font</span>
            <span class="hint">The text of the documents</span>
          </span>
          <select bind:value={settings.editor_font} onchange={save}>
            {#each FONTS as [font, name] (font)}<option value={font}>{name}</option>{/each}
          </select>
        </label>
        <label class="row">
          <span>
            <span class="label">Size</span>
            <span class="hint">{keyNames("The text's own size. A− A+ in the toolbar, ⌘= ⌘− ⌘0 and View ▸ Zoom zoom the whole window, text and all")}</span>
          </span>
          <span class="size">
            <input type="range" min="9" max="32" step="0.5" bind:value={settings.editor_size} onchange={save} />
            <span class="points">{settings.editor_size} pt</span>
          </span>
        </label>
        <label class="row">
          <span>
            <span class="label">Tab inserts</span>
            <span class="hint">With lines selected, Tab indents them and {keyNames("⇧Tab")} takes it out. In Markdown, 4 spaces or a tab begin a block of code</span>
          </span>
          <select bind:value={settings.indent} onchange={save}>
            {#each INDENTS as [indent, name] (indent)}<option value={indent}>{name}</option>{/each}
          </select>
        </label>
        <label class="row">
          <span>
            <span class="label">Readable line length</span>
            <span class="hint">The text a column in the middle, with a margin on each side; off: as wide as the window</span>
          </span>
          <input type="checkbox" class="switch" bind:checked={settings.readable_width} onchange={save} />
        </label>
        <label class="row">
          <span class="label">Line numbers</span>
          <input type="checkbox" class="switch" bind:checked={settings.line_numbers} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Live Preview</span>
            <span class="hint">The text shown as the preview has it (headings, emphasis, math, citations, figures), but the line or block the cursor is in, shown as typed; in a LaTeX file, the figures under their lines. Also View ▸ Live Preview</span>
          </span>
          <input type="checkbox" class="switch" bind:checked={settings.inline_figures} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Check spelling</span>
            <span class="hint">As the text is typed</span>
          </span>
          <input type="checkbox" class="switch" bind:checked={settings.spelling} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Save automatically</span>
            <span class="hint">{keyNames("Half a second after the typing stops; off: only with File ▸ Save (⌘S), a star in the tab until then")}</span>
          </span>
          <input type="checkbox" class="switch" bind:checked={settings.autosave} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Preview follows</span>
            <span class="hint">The block the cursor is in, or what the text shows (the text then follows the preview too). A preview in a tab of its own always follows what the text shows</span>
          </span>
          <select bind:value={settings.preview_follows} onchange={save}>
            <option value="cursor">The Cursor</option>
            <option value="view">The View</option>
          </select>
        </label>
        <label class="row">
          <span>
            <span class="label">Suggestions in the preview</span>
            <span class="hint">The suggestions and comments kept in the text itself (CriticMarkup): marked as changes, or the text with all of them accepted, or all rejected</span>
          </span>
          <select bind:value={settings.preview_changes} onchange={save}>
            <option value="marked">Marked</option>
            <option value="accepted">All Accepted</option>
            <option value="original">All Rejected</option>
          </select>
        </label>
      </section>

      <section>
        <h2>Typed symbols</h2>
        <p class="intro">
          In Markdown, a sequence typed becomes its symbol as its last character is typed; {keyNames("⌘Z")} gives back what was
          typed. Tab after a LaTeX name (<code>\alpha</code>) gives its symbol; {keyNames("⌘/")} or Edit ▸ Symbols… lists them.
        </p>
        <h3>Your own</h3>
        <ul class="pairs">
          {#each settings.symbols.filter(([, v]) => v) as [sequence, symbol] (sequence)}
            <li>
              <code>{sequence}</code>
              <span class="arrow">→</span>
              <span class="symbol">{symbol}</span>
              <button class="remove" onclick={() => remove(sequence)} title="Remove" aria-label="Remove {sequence}">✕</button>
            </li>
          {:else}
            <li class="none">None yet</li>
          {/each}
        </ul>
        <form
          onsubmit={(e) => {
            e.preventDefault();
            add();
          }}
        >
          <input class="text" bind:value={keys} placeholder="Typed" spellcheck="false" autocomplete="off" />
          <span class="arrow">→</span>
          <input class="text" bind:value={insert} placeholder="Becomes" spellcheck="false" autocomplete="off" />
          <button type="submit" disabled={!addable}>Add</button>
        </form>
        <p class="hint">At least two characters. A sequence that is a default gives it another symbol.</p>
      </section>

      <section>
        <h2>Defaults</h2>
        <ul class="pairs">
          {#each DEFAULTS as rule (rule.keys)}
            <li>
              <label>
                <input type="checkbox" checked={!off(rule.keys)} onchange={(e) => turn(rule.keys, e.currentTarget.checked)} />
                <code>{rule.keys}</code>
                <span class="arrow">→</span>
                <span class="symbol">{rule.insert}</span>
              </label>
            </li>
          {/each}
        </ul>
        <p class="hint">Powers (<code>^2</code>) follow a letter, a digit or <code>)</code>; indices (<code>_2</code>) a letter.</p>
      </section>
    </div>

    <div class="panel" role="tabpanel" id="panel-review" aria-labelledby="tab-review" hidden={!searching && tab !== "review"}>
      <section>
        <h2>You in the review</h2>
        <label class="row">
          <span>
            <span class="label">Name</span>
            <span class="hint">Empty: the name of the git configuration, else the system's</span>
          </span>
          <input class="text name" bind:value={settings.review_name} onchange={save} placeholder="Your name" autocomplete="off" spellcheck="false" />
        </label>
        <label class="row">
          <span>
            <span class="label">E-mail</span>
            <span class="hint">Empty: the git configuration's</span>
          </span>
          <input class="text name" bind:value={settings.review_email} onchange={save} placeholder="you@example.org" autocomplete="off" spellcheck="false" />
        </label>
        <label class="row">
          <span>
            <span class="label">Initials</span>
            <span class="hint">For projects whose suggestions are in the text (CriticMarkup): put after each one, as {"{>>@MP<<}"}; empty: none</span>
          </span>
          <input class="text name" bind:value={settings.review_initials} onchange={save} placeholder="MP" autocomplete="off" spellcheck="false" />
        </label>
        <div class="row">
          <span>
            <span class="label">Colour</span>
            <span class="hint">Of your suggestions and comments, as everyone sees them (kept in your review files); automatic: from your name</span>
          </span>
          <span class="swatches" role="radiogroup" aria-label="Review colour">
            <button
              class="swatch none"
              class:on={settings.review_colour === null}
              role="radio"
              aria-checked={settings.review_colour === null}
              title="Automatic"
              aria-label="Automatic"
              onclick={() => setColour(null)}
            ></button>
            {#each REVIEW_COLOURS as css, i (css)}
              <button
                class="swatch"
                class:on={settings.review_colour === i + 1}
                style:--c="var(--review-{i + 1}, {css})"
                role="radio"
                aria-checked={settings.review_colour === i + 1}
                title="Colour {i + 1}"
                aria-label="Colour {i + 1}"
                onclick={() => setColour(i + 1)}
              ></button>
            {/each}
          </span>
        </div>
      </section>
    </div>

    <div class="panel" role="tabpanel" id="panel-build" aria-labelledby="tab-build" hidden={!searching && tab !== "build"}>
      <section>
        <h2>Tools</h2>
        <p class="intro">Empty: the tool is found on PATH, else in the usual folders (Homebrew, conda, MacTeX).</p>
        {#each TOOLS as tool (tool.name)}
          <div class="row">
            <span class="grow">
              <span class="label">{tool.name}</span>
              <span class="hint">{tool.hint}</span>
              <span class="hint" class:error={found && !found[tool.name]}>
                {#if !found}&nbsp;{:else if found[tool.name]}Found: <code>{found[tool.name]}</code>{:else}Not found{/if}
              </span>
            </span>
            <span class="buttons">
              <input
                class="text path"
                bind:value={settings[tool.field]}
                onchange={save}
                placeholder={found?.[tool.name] ?? "Path"}
                autocomplete="off"
                spellcheck="false"
                aria-label="{tool.name} path"
              />
              <button onclick={() => choose(tool)}>Choose…</button>
            </span>
          </div>
        {/each}
      </section>
    </div>

    <div class="panel" role="tabpanel" id="panel-read-aloud" aria-labelledby="tab-read-aloud" hidden={!searching && tab !== "read-aloud"}>
      <section>
        <h2>Read Aloud</h2>
        <label class="row">
          <span class="grow">
            <span class="label">Command</span>
            <span class="hint">
              Given the selection, or the paragraph under the pointer (the speaker button of the toolbar, and Read Aloud in the right-click menus); <code>{"{text}"}</code> stands for
              the text, else it is the command's input. Empty: no Read Aloud. For example <code>bard --text {"{text}"}</code>,
              or <code>say {"{text}"}</code> on macOS.
            </span>
          </span>
          <input class="text path" bind:value={settings.read_aloud} onchange={save} placeholder={"bard --text {text}"} autocomplete="off" spellcheck="false" aria-label="Read Aloud command" />
        </label>
        {#if speakers.length}
          <div class="row">
            <span class="grow"><span class="label">Found on this computer</span><span class="hint">A click puts its command above</span></span>
            <span class="speakers">
              {#each speakers as s (s.name)}
                <button onclick={() => settings && ((settings.read_aloud = s.command), save())} title={s.command}>{s.name}</button>
              {/each}
            </span>
          </div>
        {/if}
      </section>
    </div>

    <div class="panel" role="tabpanel" id="panel-window" aria-labelledby="tab-window" hidden={!searching && tab !== "window"}>
      <section>
        <h2>Window</h2>
        <label class="row">
          <span>
            <span class="label">Projects</span>
            <span class="hint">One window, the project bar switching between projects; or each project in a window of its own, switched between as windows are. Asks first, then moves the open projects at once</span>
          </span>
          <select
            value={settings.project_windows ? "own" : "one"}
            onchange={(e) => {
              if (settings) settings.project_windows = e.currentTarget.value === "own";
              save();
            }}
          >
            <option value="one">In one window</option>
            <option value="own">Each in its own window</option>
          </select>
        </label>
        <label class="row">
          <span>
            <span class="label">Project colour at the window's edge</span>
            <span class="hint">A strip in the project's colour down the left edge of its windows, to tell them apart; with the project bar on hover, the bar slides in from it</span>
          </span>
          <input type="checkbox" class="switch" bind:checked={settings.project_colour_edge} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Unload tabs not shown for</span>
            <span class="hint">Minutes (0: never). Their page is freed, and loaded again as it was when the tab is shown: its place, its undo history, its panes</span>
          </span>
          <input class="text number" type="number" min="0" max="1440" bind:value={settings.unload_after} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Tabs kept loaded</span>
            <span class="hint">At most, the most recently shown; the others are unloaded the same way</span>
          </span>
          <input class="text number" type="number" min="1" max="100" bind:value={settings.loaded_tabs} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Memory at most</span>
            <span class="hint">GB, the pages of the tabs included (0: no limit). Beyond, the tabs shown longest ago are unloaded the same way (Linux)</span>
          </span>
          <input class="text number" type="number" min="0" max="256" bind:value={settings.tabs_memory} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Tabs loaded at start</span>
            <span class="hint">In each window, the tab in front and then the most recently shown (0: all). All tabs are back; the others load when first shown</span>
          </span>
          <input class="text number" type="number" min="0" max="100" bind:value={settings.tabs_at_start} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Interface follows the text size</span>
            <span class="hint">With the text set larger than the default, menus, fields and icons grow with it (their text about 85% of the editor's)</span>
          </span>
          <input type="checkbox" class="switch" bind:checked={settings.interface_follows_text} onchange={save} />
        </label>
        <label class="row">
          <span>
            <span class="label">Appearance</span>
            <span class="hint">Light or dark, or as the system is; also in the View menu and the toolbar</span>
          </span>
          <select bind:value={settings.appearance} onchange={save}>
            <option value="system">System</option>
            <option value="light">Light</option>
            <option value="dark">Dark</option>
          </select>
        </label>
        <label class="row">
          <span>
            <span class="label">Project bar</span>
            <span class="hint">The projects at the left of the windows (with the projects in one window). On hover: hidden till the pointer comes to the window's left edge; also in the View menu, and the bar's own pin</span>
          </span>
          <select bind:value={settings.project_bar} disabled={settings.project_windows} onchange={save}>
            <option value="shown">Always shown</option>
            <option value="hover">On hover</option>
            <option value="hidden">Hidden</option>
          </select>
        </label>
        <label class="row">
          <span>
            <span class="label">Project tiles</span>
            <span class="hint">What a project's tile in the bar says: its name, or its initials with the word count of its main document and its open suggestions</span>
          </span>
          <select bind:value={settings.project_tiles} disabled={settings.project_windows} onchange={save}>
            <option value="names">Name</option>
            <option value="initials">Initials and word count</option>
          </select>
        </label>
      </section>
    </div>

    <div class="panel" role="tabpanel" id="panel-updates" aria-labelledby="tab-updates" hidden={!searching && tab !== "updates"}>
      <section>
        <h2>Updates</h2>
        <div class="row">
          <span class="grow">
            <span class="label">Version {updates.version}</span>
            <span class="hint" class:error={updates.updating === "failed"}>{updates.status}</span>
          </span>
          {#if updates.update}
            <button class="primary" disabled={updates.updating === "installing"} onclick={updates.install}>
              Install {updates.update.version} and Restart
            </button>
          {:else}
            <button disabled={updates.updating === "checking"} onclick={updates.check}>Check for Updates Now</button>
          {/if}
        </div>
        {#if updates.updating === "installing"}
          <progress value={updates.progress.done} max={updates.progress.total ?? undefined}></progress>
        {/if}
        {#if updates.installed}
          <p class="news">Updated from {updates.installed.from}.</p>
        {/if}
        <label class="row">
          <span>
            <span class="label">Check for updates automatically</span>
            <span class="hint">At start and twice a day; an update is installed only when you ask</span>
          </span>
          <input type="checkbox" class="switch" bind:checked={settings.check_updates} onchange={save} />
        </label>
      </section>
    </div>
    {#if searching && !matched}<p class="none">No setting has “{query.trim()}”.</p>{/if}
    </div>

    <footer>Changes apply at once.</footer>
  </main>
{/if}

<style>
  .speakers {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    justify-content: flex-end;
  }
  .number {
    width: 5em;
  }
  :global(html, body) {
    margin: 0;
    background: var(--bg);
    color: var(--fg);
    font-size: 13px;
    cursor: default;
    -webkit-user-select: none;
    user-select: none;
  }

  main {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }

  /* the bar of tabs: the one shown lifted, in the accent */
  .tabs {
    flex: none;
    display: flex;
    justify-content: center;
    gap: 2px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--sidebar);
  }
  .tabs button {
    padding: 4px 12px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: none;
    color: var(--muted);
  }
  .tabs button:hover {
    color: var(--fg);
  }
  .tabs button.on {
    border-color: var(--line);
    background: var(--menu-bg);
    color: var(--accent);
  }

  /* a tab: its cards, scrolled on their own */
  .panel {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px 22px;
  }
  .panel[hidden] {
    display: none;
  }
  /* the tabs' panels; searching, all those with a row found, one after the other, scrolled together */
  .panels {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .panels.searching {
    overflow-y: auto;
  }
  .panels.searching .panel {
    flex: none;
    overflow: visible;
  }
  .panels.searching .panel:not(.matched),
  .panels :global(.unmatched) {
    display: none;
  }
  .none {
    margin: 24px;
    text-align: center;
    color: var(--muted);
  }
  .search {
    margin-left: 12px;
    width: 10em;
    padding: 3px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--fg);
    font: inherit;
  }

  footer {
    flex: none;
    padding: 8px 22px 10px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: 11.5px;
    text-align: center;
  }

  .grow {
    flex: 1;
    min-width: 0;
  }
  .hint code {
    overflow-wrap: anywhere;
    -webkit-user-select: text;
    user-select: text;
  }
  .text.name,
  .text.path {
    -webkit-user-select: text;
    user-select: text;
  }
  .text.name {
    font-family: inherit;
    font-size: inherit;
  }
  .text.path {
    width: 200px;
  }
  .size {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  input[type="range"] {
    width: 150px;
    margin: 0;
  }
  .points {
    min-width: 42px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  /* the colours of the review: a dot each, the one chosen ringed; automatic crossed */
  .swatches {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
  }
  .swatch {
    width: 16px;
    height: 16px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 50%;
    background: var(--c);
    box-shadow: 0 0 0 1px var(--border);
    cursor: pointer;
  }
  .swatch.none {
    background: linear-gradient(135deg, transparent 45%, var(--muted) 45%, var(--muted) 55%, transparent 55%);
  }
  .swatch.on {
    border-color: var(--bg);
    box-shadow: 0 0 0 2px var(--fg);
  }

  /* the symbols */
  .intro {
    margin: 4px 0 0;
    color: var(--muted);
    font-size: 12px;
  }
  .pairs {
    list-style: none;
    margin: 4px 0 8px;
    padding: 0;
    columns: 2;
  }
  .pairs li,
  .pairs label {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 1px 0;
    break-inside: avoid;
  }
  .pairs .none {
    color: var(--muted);
  }
  .pairs input[type="checkbox"] {
    margin: 0;
  }
  .pairs .remove {
    margin-left: auto;
  }
  .arrow {
    color: var(--muted);
  }
  .symbol {
    font-size: 14px;
  }
  form {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 4px 0 6px;
  }
  form .text {
    width: 90px;
    -webkit-user-select: text;
    user-select: text;
  }
</style>
