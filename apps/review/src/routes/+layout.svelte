<script lang="ts">
  // Every page: an internal error of the app (a panic, papers-guard; those of the start too) said in a dialog by the
  // page in view, once for each message, one dialog at a time; the others hidden. It is logged with where it happened.
  import { onMount, type Snippet } from "svelte";
  import { message } from "@tauri-apps/plugin-dialog";
  import { internalErrors } from "$write/internalErrors";

  let { children }: { children: Snippet } = $props();

  onMount(() => {
    const said = new Set<string>();
    let open = false;
    return internalErrors(async (what) => {
      if (open || said.has(what)) return;
      said.add(what);
      open = true;
      await message(`Something went wrong inside Papers Review: ${what}`, { title: "Internal error", kind: "error" }).catch(() => {});
      open = false;
    });
  });
</script>

{@render children()}
