<script lang="ts">
  // The projects to switch to, under the head of the sidebar's files (the project's folder, clicked): the open ones
  // in the bar's order, this window's marked, and the loose files when there are some, then a few opened recently
  // that are not open, then Open Project….
  // A click switches the window to a project, or brings forward the window that shows it (switch_project, as a tile
  // of the project bar does); Up, Down, Enter, Esc; a click elsewhere closes it.

  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { cssOf, type Colour } from "papers-write/project";

  let { anchor, onclose }: { anchor: HTMLElement; onclose: () => void } = $props();

  type Offered = { root: string; name: string; colour: Colour; current: boolean };
  let open = $state.raw<Offered[]>([]);
  let recent = $state.raw<Offered[]>([]);
  let at = $state(0);
  let list = $state<HTMLElement>();

  /** the lines: the open projects, the recent ones, Open Project… */
  const lines = $derived([...open, ...recent]);
  const box = $derived(anchor.getBoundingClientRect());

  function go(i: number) {
    const project = lines[i];
    onclose();
    if (!project) void invoke("choose_project");
    else if (!project.current) void invoke("switch_project", { root: project.root });
  }

  function keys(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
    else if (e.key === "Enter") go(at);
    else if (e.key === "ArrowDown") at = Math.min(lines.length, at + 1);
    else if (e.key === "ArrowUp") at = Math.max(0, at - 1);
    else return;
    e.preventDefault();
  }

  onMount(() => {
    list?.focus();
    invoke<[Offered[], Offered[]]>("project_menu").then(([o, r]) => {
      [open, recent] = [o, r];
      at = Math.max(0, o.findIndex((p) => p.current));
    });
  });
</script>

{#snippet line(p: Offered, i: number)}
  <li class:on={i === at}>
    <button onclick={() => go(i)} onmousemove={() => (at = i)} title={p.root || "The tabs of no project"}>
      {#if p.root}<span class="dot" style:background={cssOf(p.colour) ?? "var(--line)"}></span>{:else}<svg class="box" viewBox="0 0 24 24" width="12" height="12" aria-hidden="true"><path d="M3 8l2-4h14l2 4M3 8h18v11a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1zM9.5 12h5" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" /></svg>{/if}
      <span class="name">{p.name}</span>
      {#if p.current}<span class="check" aria-label="this window">✓</span>{/if}
    </button>
  </li>
{/snippet}

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="veil" onclick={onclose} oncontextmenu={(e) => (e.preventDefault(), onclose())}></div>
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<ul
  class="list"
  role="menu"
  tabindex="0"
  bind:this={list}
  onkeydown={keys}
  style:top="{box.bottom + 2}px"
  style:left="{box.left}px"
  style:width="{Math.max(box.width, 220)}px">
  {#each open as p, i (p.root)}{@render line(p, i)}{/each}
  {#if recent.length}
    <li class="heading" role="presentation">Recent</li>
    {#each recent as p, i (p.root)}{@render line(p, open.length + i)}{/each}
  {/if}
  <li class="rule" role="presentation"></li>
  <li class:on={at === lines.length}>
    <button class="other" onclick={() => go(lines.length)} onmousemove={() => (at = lines.length)}>Open Project…</button>
  </li>
</ul>

<style>
  .veil {
    position: fixed;
    inset: 0;
    z-index: 40;
  }
  .list {
    position: fixed;
    z-index: 41;
    max-height: 60vh;
    overflow: auto;
    margin: 0;
    padding: 4px;
    list-style: none;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 8px;
    box-shadow: 0 8px 28px rgba(0, 0, 0, 0.28);
    box-sizing: border-box;
    outline: none;
  }
  button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 5px 8px;
    font: inherit;
    color: inherit;
    text-align: left;
    background: none;
    border: none;
    border-radius: 5px;
    cursor: pointer;
  }
  .on button {
    background: var(--selection);
  }
  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .box {
    flex: none;
    width: 12px;
    color: var(--muted);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .check {
    flex: none;
    color: var(--accent);
  }
  .heading {
    margin: 6px 8px 2px;
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }
  .rule {
    margin: 4px 6px;
    border-top: 1px solid var(--line);
  }
  .other {
    color: var(--muted);
  }
  .on .other {
    color: var(--fg);
  }
</style>
