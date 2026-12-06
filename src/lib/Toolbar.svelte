<script lang="ts">
  // The toolbar above a text, under the tabs: the formats (bold, italic, code, a link; a heading, bullets, numbers, a
  // quotation: Markdown, or LaTeX in a .tex file; none in plain text), those that do not fit in a narrow window in a
  // menu of their own (⋯); Find (pressed while the find bar is open, Find or Find and
  // Replace, and a click closes it); then Live Preview (M↓, a Markdown text) and Aa, a panel of how the text is shown:
  // the zoom of the whole window, light, dark or as the system is, the width of its column, and Read Aloud; at the
  // right the review: a comment on the selection, the review panel, shown or hidden, with the number of open suggestions and comments, and Suggest Changes,
  // pressed or not, with its menu of views (ModeControl). Each button says its key, where it has one (the menus give them).
  // The bar folds as it narrows (container queries on its width): wide, zoom, light or dark and Read Aloud are buttons
  // beside Aa, whose panel keeps the width alone; below 880 px they are in Aa's panel; below 740 px the review's mode
  // loses its words; below 620 px the blocks go to ⋯, below 500 px code and link too.

  import { keys, TEXT_WIDTH, type FindBar, type Format, type ReviewMode, type ReviewView } from "papers-write/editor";
  import { popupReleased } from "papers-write/project";
  import ModeControl from "$lib/ModeControl.svelte";
  import { CheckMenuItem, Menu } from "@tauri-apps/api/menu";
  import { LogicalPosition } from "@tauri-apps/api/dpi";
  import type { Appearance } from "$lib/settings";
  import ReadAloudButton from "$lib/ReadAloudButton.svelte";

  let {
    kind,
    mode,
    view,
    open,
    colour,
    panel,
    reviewing,
    findbar,
    onformat,
    oncomment,
    onfind,
    onpanel,
    width,
    onwidth,
    appearance,
    onsize,
    onappearance,
    where = "",
    store,
    onstore,
    onmode,
    onview,
    speak,
    review = true,
    live,
    onlive,
  }: {
    /** Live Preview on (its button pressed), off; none: no button (plain text) */
    live?: boolean;
    onlive?: () => void;
    /** what Read Aloud reads (its button, when a command is set) */
    speak?: () => string;
    /** the review's tools (comment, the panel, the mode); none in a folder of notes */
    review?: boolean;
    /** what the text is: the formats are Markdown's, LaTeX's, or none */
    kind: "markdown" | "latex" | "text";
    mode: ReviewMode;
    view: ReviewView;
    /** the open suggestions and comments */
    open: number;
    /** the user's colour (CSS) */
    colour: string;
    /** the review panel is shown */
    panel: boolean;
    /** the document has a review (it is a file) */
    reviewing: boolean;
    /** what the find bar shows */
    findbar: FindBar;
    onformat: (what: Format) => void;
    oncomment: () => void;
    /** the bar shown, Find or Find and Replace; or closed */
    onfind: (what: "find" | "replace" | "close") => void;
    onpanel: () => void;
    /** the width of the column of text (em); none: as wide as the window */
    width: number | null;
    onwidth: (width: number | null) => void;
    /** light, dark or as the system is */
    appearance: Appearance;
    /** the window zoomed a step in (1) or out (-1), text and all */
    onsize: (by: number) => void;
    onappearance: (appearance: Appearance) => void;
    /** where suggestions are kept, said by the mode control, and its change */
    where?: string;
    store?: "notes" | "in-file";
    onstore?: (store: "notes" | "in-file") => void;
    onmode: (mode: ReviewMode) => void;
    onview: (view: ReviewView) => void;
  } = $props();

  const tex = $derived(kind === "latex");
  /** the system's own appearance, as it is now: what "Match System" shows */
  const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");
  let systemDark = $state(darkQuery.matches);
  $effect(() => {
    const changed = (e: MediaQueryListEvent) => (systemDark = e.matches);
    darkQuery.addEventListener("change", changed);
    return () => darkQuery.removeEventListener("change", changed);
  });
  /** what is shown: light or dark, the system's when it is matched */
  const shown = $derived<"light" | "dark">(appearance === "system" ? (systemDark ? "dark" : "light") : appearance);
  const NAMES = { light: "Light", dark: "Dark" };

  /** the popover open: Aa (how the text is shown), or ⋯ (the formats that do not fit); the width last set, kept
   *  while the text is full width */
  let popover = $state<"look" | "more" | null>(null);
  let lastWidth = $state(46);
  let lookBox = $state<HTMLElement>();
  let moreBox = $state<HTMLElement>();
  // a popover closes on a press anywhere outside it and its button (its button toggles it), and on Esc
  $effect(() => {
    if (!popover) return;
    const box = popover === "look" ? lookBox : moreBox;
    const away = (e: PointerEvent) => {
      if (!box?.contains(e.target as Node)) popover = null;
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && (popover = null);
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", esc, true);
    return () => {
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("keydown", esc, true);
    };
  });
  const toggle = (which: "look" | "more") => (popover = popover === which ? null : which);
  $effect(() => {
    if (width !== null) lastWidth = width;
  });
  const INLINE: [Format, string][] = $derived([
    ["bold", keys(tex ? "Bold: \\textbf (⌘B)" : "Bold (⌘B)")],
    ["italic", keys(tex ? "Italic: \\emph (⌘I)" : "Italic (⌘I)")],
    ["code", tex ? "Code: \\texttt" : "Code"],
    ["link", keys(tex ? "Link: \\href (⌘K)" : "Link (⌘K)")],
  ]);
  const BLOCKS: [Format, string][] = $derived([
    ["heading", keys(tex ? "Section: \\section, \\subsection, \\subsubsection, none (⇧⌘H)" : "Heading: #, ##, ###, none (⇧⌘H)")],
    ["bullet", keys(tex ? "Bulleted List: itemize (⇧⌘8)" : "Bulleted List (⇧⌘8)")],
    ["numbered", keys(tex ? "Numbered List: enumerate (⇧⌘7)" : "Numbered List (⇧⌘7)")],
    ["quote", keys(tex ? "Quote: the quote environment (⇧⌘9)" : "Quote (⇧⌘9)")],
  ]);
  /** the formats' names in the ⋯ menu */
  const NAMED: Record<Format, string> = {
    bold: "Bold",
    italic: "Italic",
    code: "Code",
    link: "Link",
    heading: "Heading",
    bullet: "Bulleted List",
    numbered: "Numbered List",
    quote: "Quote",
  } as Record<Format, string>;
</script>

{#snippet icon(what: Format | "comment" | "find" | "replace" | "panel" | "width" | "light" | "dark")}
  <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round">
    {#if what === "bold"}
      <path d="M4.5 2.75h4.25a2.6 2.6 0 0 1 0 5.2H4.5zM4.5 7.95h5a2.65 2.65 0 0 1 0 5.3h-5z" stroke-width="1.9" />
    {:else if what === "italic"}
      <path d="M7 2.75h5M4 13.25h5M10 2.75l-4 10.5" stroke-width="1.5" />
    {:else if what === "code"}
      <path d="M5.25 4.5 1.75 8l3.5 3.5M10.75 4.5 14.25 8l-3.5 3.5M9.25 3l-2.5 10" />
    {:else if what === "link"}
      <path d="M6.75 9.25l2.5-2.5M7.5 4.75l1-1a2.65 2.65 0 0 1 3.75 3.75l-1 1M8.5 11.25l-1 1a2.65 2.65 0 0 1-3.75-3.75l1-1" />
    {:else if what === "heading"}
      <path d="M3.5 2.75v10.5M11 2.75v10.5M3.5 8H11" stroke-width="1.6" />
    {:else if what === "bullet"}
      <circle cx="3" cy="4" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="3" cy="8" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="3" cy="12" r="1.1" fill="currentColor" stroke="none" />
      <path d="M6.5 4h7M6.5 8h7M6.5 12h7" />
    {:else if what === "numbered"}
      <path d="M2 2.6h1v3M1.9 5.6h2.2" stroke-width="1" />
      <path d="M1.8 9.4c.25-.6 2.1-.7 2.1.35 0 .85-2.1 1.3-2.1 2.45h2.2" stroke-width="1" />
      <path d="M6.5 4h7M6.5 8h7M6.5 12h7" />
    {:else if what === "quote"}
      <path d="M2.75 3v10" stroke-width="2" />
      <path d="M6.5 4.5h7M6.5 8h7M6.5 11.5h5" />
    {:else if what === "comment"}
      <path d="M2.5 3.25h11v7.5H8l-3 2.5v-2.5H2.5z" />
      <path d="M8 5.25v3.5M6.25 7h3.5" />
    {:else if what === "find"}
      <circle cx="7" cy="7" r="4.25" />
      <path d="M10.25 10.25 13.75 13.75" />
    {:else if what === "replace"}
      <circle cx="6" cy="6" r="3.5" />
      <path d="M8.6 8.6 10.5 10.5" />
      <path d="M9.5 13.5h4.25l-1.5-1.5M13.75 13.5l-1.5 1.5" stroke-width="1.2" />
    {:else if what === "light"}
      <circle cx="8" cy="8" r="3" />
      <path d="M8 1.75v1.5M8 12.75v1.5M1.75 8h1.5M12.75 8h1.5M3.6 3.6l1.05 1.05M11.35 11.35l1.05 1.05M3.6 12.4l1.05-1.05M11.35 4.65l1.05-1.05" />
    {:else if what === "dark"}
      <path d="M13 9.5A5.5 5.5 0 0 1 6.5 3a5.5 5.5 0 1 0 6.5 6.5z" />
    {:else if what === "width"}
      <path d="M2.25 2.75v10.5M13.75 2.75v10.5M5 8h6M6.5 6.25 4.75 8l1.75 1.75M9.5 6.25 11.25 8 9.5 9.75" />
    {:else if what === "panel"}
      <rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2" />
      <path d="M10 2.75v10.5M11.6 5.5h1M11.6 7.75h1" />
    {/if}
  </svg>
{/snippet}

<!-- a press on a button leaves the keys and the selection with the text -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  data-zen="hide"
  class="toolbar"
  role="toolbar"
  aria-label="Text"
  tabindex="-1"
  onmousedown={(e) => !(e.target as HTMLElement).closest(".popover") && e.preventDefault()}
>
  {#if kind !== "text"}
    <!-- bold and italic always; code and link, then the blocks, go to ⋯ as the bar narrows -->
    <div class="group">
      {#each INLINE as [what, title] (what)}
        <button class:late={what === "code" || what === "link"} onclick={() => onformat(what)} {title} aria-label={title}>{@render icon(what)}</button>
      {/each}
    </div>
    <span class="rule blocks"></span>
    <div class="group blocks">
      {#each BLOCKS as [what, title] (what)}
        <button onclick={() => onformat(what)} {title} aria-label={title}>{@render icon(what)}</button>
      {/each}
    </div>
    <div class="pop more" bind:this={moreBox}>
      <button class:on={popover === "more"} onclick={() => toggle("more")} title="More Formats" aria-label="More Formats" aria-expanded={popover === "more"}>
        <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true"><circle cx="3.5" cy="8" r="1.2" fill="currentColor" /><circle cx="8" cy="8" r="1.2" fill="currentColor" /><circle cx="12.5" cy="8" r="1.2" fill="currentColor" /></svg>
      </button>
      {#if popover === "more"}
        <div class="popover menu" role="menu">
          {#each [...INLINE, ...BLOCKS] as [what, title] (what)}
            <button
              class="item"
              class:late={what === "code" || what === "link"}
              class:block={BLOCKS.some(([b]) => b === what)}
              class:early={what === "bold" || what === "italic"}
              onclick={() => ((popover = null), onformat(what))}
              {title}>{@render icon(what)}<span>{NAMED[what]}</span></button
            >
          {/each}
        </div>
      {/if}
    </div>
    <span class="rule"></span>
  {/if}
  <button
    class:on={findbar !== null}
    onclick={() => onfind(findbar !== null ? "close" : "find")}
    title={findbar !== null ? "Close the find bar (Esc)" : keys("Find (⌘F); Find and Replace (⌥⌘F)")}
    aria-label="Find"
    aria-pressed={findbar !== null}>{@render icon("find")}</button
  >
  <!-- in the middle, how the text is shown: Live Preview, and the rest in Aa's panel -->
  <div class="middle">
    {#if live !== undefined}
      <button
        class:on={live}
        onclick={onlive}
        title={live ? "Live Preview is on: the text drawn as its preview but where the cursor is. Click: as typed" : "Live Preview: the text drawn as its preview but where the cursor is"}
        aria-label="Live Preview"
        aria-pressed={live}
      >
        <svg viewBox="0 0 20 16" width="19" height="15" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round">
          <rect x="1" y="2.75" width="18" height="10.5" rx="1.75" />
          <path d="M4 10.75v-5.5l2.25 2.75 2.25-2.75v5.5M14.25 5.25v5.25M12.25 8.75l2 2 2-2" />
        </svg>
      </button>
    {/if}
    <!-- a wide bar: zoom and light or dark beside Aa, out of its panel -->
    <span class="wide">
      <button class="size" onclick={() => onsize(-1)} title={keys("Zoom Out: the whole window, text and all (⌘−)")} aria-label="Zoom Out">A<sup>−</sup></button>
      <button class="size" onclick={() => onsize(1)} title={keys("Zoom In: the whole window, text and all (⌘=)")} aria-label="Zoom In">A<sup>+</sup></button>
      <button
        onclick={() => onappearance(shown === "dark" ? "light" : "dark")}
        title={`${shown === "dark" ? "Light" : "Dark"} (as the system: View ▸ Appearance)`}
        aria-label={shown === "dark" ? "Light" : "Dark"}>{@render icon(shown === "dark" ? "light" : "dark")}</button
      >
      {#if speak}<ReadAloudButton text={speak} />{/if}
    </span>
    <div class="pop" bind:this={lookBox}>
      <button class="look" class:on={popover === "look"} onclick={() => toggle("look")} title="How the text is shown: zoom, light or dark, width, Read Aloud" aria-label="Appearance" aria-expanded={popover === "look"}>Aa</button>
      {#if popover === "look"}
        <div class="popover look-panel">
          <div class="line zoom">
            <span>Zoom</span>
            <span class="buttons">
              <button class="size" onclick={() => onsize(-1)} title={keys("Zoom Out: the whole window, text and all (⌘−)")} aria-label="Zoom Out">A<sup>−</sup></button>
              <button class="size" onclick={() => onsize(1)} title={keys("Zoom In: the whole window, text and all (⌘=)")} aria-label="Zoom In">A<sup>+</sup></button>
            </span>
          </div>
          <div class="line appearance">
            <span>Appearance</span>
            <span class="buttons segmented">
              {#each [["light", "Light"], ["dark", "Dark"], ["system", "System"]] as [a, name] (a)}
                <button class:on={appearance === a} onclick={() => onappearance(a as Appearance)} title={a === "system" ? `Match the system (now ${NAMES[shown]})` : name}
                  >{#if a !== "system"}{@render icon(a as "light" | "dark")}{/if}{name}</button
                >
              {/each}
            </span>
          </div>
          <label class="line">
            <span>Width</span>
            <input type="range" min={TEXT_WIDTH.least} max={TEXT_WIDTH.most} step="1" value={width ?? lastWidth} disabled={width === null} oninput={(e) => onwidth(Number(e.currentTarget.value))} />
            <span class="value">{width === null ? "—" : `${width} em`}</span>
          </label>
          <label class="line">
            <span></span>
            <span class="check"><input type="checkbox" checked={width === null} onchange={(e) => onwidth(e.currentTarget.checked ? null : lastWidth)} />Full width</span>
          </label>
          {#if speak}<div class="line speak"><span>Read Aloud</span><span class="buttons"><ReadAloudButton text={speak} /></span></div>{/if}
        </div>
      {/if}
    </div>
  </div>
  <!-- at the right, together on a line of their own in a narrow window -->
  {#if review}
  <div class="end">
    <button
      onclick={oncomment}
      disabled={!reviewing}
      title={reviewing ? keys("Add Comment on the selection (⌥⌘M)") : "Save the document to comment on it"}
      aria-label="Add Comment">{@render icon("comment")}</button
    >
    <button
      class="panel"
      class:on={panel}
      onclick={onpanel}
      disabled={!reviewing}
      title={reviewing ? keys(`${panel ? "Hide" : "Show"} Review Panel (⌥⌘R)`) : "Save the document to review it"}
      aria-label="{panel ? 'Hide' : 'Show'} Review Panel"
      aria-pressed={panel}
    >
      {@render icon("panel")}
      {#if open}<span class="count" title="{open} open">{open}</span>{/if}
    </button>
    <ModeControl {mode} {view} {colour} {reviewing} {where} {store} {onstore} {onmode} {onview} />
  </div>
  {/if}
</div>

<style>
  .toolbar {
    container-type: inline-size;
    flex: none;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 4px;
    min-height: 32px;
    box-sizing: border-box;
    padding: 3px 10px;
    background: var(--bg);
    border-bottom: 1px solid var(--line);
    font-size: 12px;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 1px;
  }
  .rule {
    flex: none;
    width: 1px;
    height: 16px;
    margin: 0 4px;
    background: var(--line);
  }
  .middle {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 1px;
  }
  /* ⋯ and what it holds: shown only as the bar narrows */
  .more,
  .menu .block,
  .menu .late,
  .menu .early {
    display: none;
  }
  /* a wide bar: zoom and light or dark out of Aa's panel */
  .wide {
    display: none;
    align-items: center;
    gap: 1px;
  }
  @container (min-width: 880px) {
    .wide {
      display: flex;
    }
    .look-panel .zoom,
    .look-panel .appearance,
    .look-panel .speak {
      display: none;
    }
  }
  /* narrower: the review's mode without words (ModeControl), then the blocks, code and link to ⋯ */
  @container (max-width: 620px) {
    .blocks {
      display: none;
    }
    .more {
      display: block;
    }
    .menu .block {
      display: flex;
    }
  }
  @container (max-width: 500px) {
    .late {
      display: none;
    }
    .menu .late {
      display: flex;
    }
  }
  .pop {
    position: relative;
  }
  .look {
    font-weight: 600;
    font-size: 12.5px;
    letter-spacing: -0.02em;
  }
  /* placed from their button's left (⋯) or right (Aa) edge: .popover's centring, later, is not theirs */
  .popover.menu {
    left: 0;
    transform: none;
    gap: 1px;
    padding: 4px;
  }
  .menu .item {
    justify-content: flex-start;
    gap: 8px;
    width: 100%;
    padding: 0 8px;
    color: var(--fg);
  }
  .popover.look-panel {
    left: auto;
    right: 0;
    transform: none;
    min-width: 260px;
  }
  .line {
    display: grid;
    grid-template-columns: 82px 1fr auto;
    align-items: center;
    gap: 8px;
  }
  .line > span:first-child {
    color: var(--muted);
  }
  .buttons {
    display: flex;
    gap: 2px;
  }
  .segmented button {
    padding: 0 7px;
    color: var(--fg);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .size {
    font-weight: 600;
    font-size: 12px;
  }
  .size sup {
    font-size: 9px;
    margin-left: 1px;
  }
  .popover {
    position: absolute;
    top: calc(100% + 4px);
    left: 50%;
    transform: translateX(-50%);
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.2);
    white-space: nowrap;
  }
  .popover label {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--fg);
  }
  .popover input[type="range"] {
    width: 110px;
  }
  .popover .value {
    min-width: 44px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .end {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-width: 26px;
    height: 24px;
    padding: 0 5px;
    box-sizing: border-box;
    font: inherit;
    color: var(--muted);
    background: none;
    border: 1px solid transparent;
    border-radius: 5px;
  }
  button:hover:not(:disabled) {
    color: var(--fg);
    background: var(--chip);
  }
  button:disabled {
    opacity: 0.4;
  }
  button.on {
    color: var(--fg);
    background: var(--chip);
    border-color: var(--line);
  }
  .count {
    min-width: 14px;
    padding: 0 4px;
    border-radius: 7px;
    font-size: 10px;
    line-height: 14px;
    text-align: center;
    color: var(--fg);
    background: color-mix(in srgb, var(--fg) 12%, transparent);
  }
</style>
