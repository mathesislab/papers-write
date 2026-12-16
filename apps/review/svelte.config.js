// Tauri doesn't have a Node.js server to do proper SSR
// so we use adapter-static with a fallback to index.html to put the site in SPA mode
// See: https://svelte.dev/docs/kit/single-page-apps
// See: https://v2.tauri.app/start/frontend/sveltekit/ for more info
import adapter from "@sveltejs/adapter-static";
import { vitePreprocess } from "@sveltejs/vite-plugin-svelte";

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    adapter: adapter({
      fallback: "index.html",
    }),
    // Papers Write's components, from the root of the repository: one copy of each, built with this app
    alias: {
      // what both apps have: the updates, the events of a web view, the cards' and the settings' styles
      $write: "../../src/lib",
      "papers-write/project": "../../src/lib/project/index.ts",
      "papers-write/editor": "../../src/lib/editor/index.ts",
    },
  },
};

export default config;
