<script lang="ts">
  // The page of a project with no file open (papers-tabs' page of no file): its last tab closed, or nothing to open
  // it with. The frame as every tab has it (the project bar, the sidebar with its files), and where the text would be
  // what opens one. Not a tab: a file opened takes its place; ⌘W takes the project away from the window.

  import { onMount } from "svelte";
  import { keys } from "papers-write/editor";
  import { ready } from "papers-write/project";
  import Frame from "$lib/Frame.svelte";
  import GoToFile from "$lib/GoToFile.svelte";
  import { listen } from "$lib/events";
  import "$lib/theme.css";

  /** the project bar and the sidebar (Frame) */
  let frame = $state<Frame>();
  let said = $state("");
  /** Go to File… (⌘P) shown */
  let goingToFile = $state(false);

  onMount(() => {
    ready(Promise.resolve(), frame?.loaded() ?? Promise.resolve());
    const unlisten = [listen("go-to-file", () => (goingToFile = true))];
    return () => unlisten.forEach((u) => u.then((f) => f()));
  });
</script>

<Frame bind:this={frame} path={null} onsay={(what) => (said = what)}>
  <div class="none">
    <p class="title">No file open</p>
    <p>{keys("Choose one in the sidebar's Files, or Go to File… (⌘P); a new text with New (⌘N).")}</p>
    {#if said}<p class="said">{said}</p>{/if}
  </div>
</Frame>
{#if goingToFile}
  <GoToFile headings={[]} onheading={() => {}} online={() => {}} onclose={() => (goingToFile = false)} />
{/if}

<style>
  .none {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    color: var(--muted);
    font-size: 13px;
    text-align: center;
    padding: 0 24px;
  }
  .none p {
    margin: 0;
  }
  .title {
    font-size: 15px;
    font-weight: 600;
  }
  .said {
    color: var(--error);
    margin-top: 8px;
  }
</style>
