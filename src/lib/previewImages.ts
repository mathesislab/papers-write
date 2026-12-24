// The images of the preview. Pandoc's HTML names each local image by a key (`src="pw-image:<key>"`, the app's
// `preview.rs`): its data is asked once (`preview_image`) and kept here as a blob URL, which takes the key's place
// in the HTML given to the frame, the editor and the print. The HTML is made again at each pause of the typing; with
// the images written in it, megabytes were sent and read each time. A figure drawn again has another key.

import { invoke } from "@tauri-apps/api/core";
import { shownImage } from "$lib/pdfImage";

const NAMED = /pw-image:([0-9a-f]{16})/g;
/** The images asked, by key: their blob URL, or null when there is none (the file gone). */
const urls = new Map<string, Promise<string | null>>();
const KEEP = 200;

async function ask(key: string): Promise<string | null> {
  try {
    const uri = await invoke<string | null>("preview_image", { key });
    // a PDF figure: its first page as a PNG
    const shown = uri && (await shownImage(uri));
    if (!shown) return null;
    return URL.createObjectURL(await (await fetch(shown)).blob());
  } catch {
    return null;
  }
}

/** The keys of the images `html` names. */
export function imageKeys(html: string): string[] {
  return [...new Set([...html.matchAll(NAMED)].map((m) => m[1]))];
}

/** `html` with `image(key)` in place of each image's name; a name with no image is left. */
export function namedImages(html: string, image: (key: string) => string | null | undefined): string {
  return html.replace(NAMED, (name, key: string) => image(key) ?? name);
}

/** `html` with its images: each one's URL in place of its key, asked when not yet known. */
export async function withImages(html: string): Promise<string> {
  const keys = imageKeys(html);
  if (!keys.length) return html;
  for (const key of keys) {
    if (urls.has(key)) continue;
    urls.set(key, ask(key));
    if (urls.size > KEEP) {
      // the oldest, of a figure since drawn again or of a text closed: asked again if named again
      const [old, url] = urls.entries().next().value!;
      urls.delete(old);
      void url.then((u) => u && URL.revokeObjectURL(u));
    }
  }
  const found = new Map(await Promise.all(keys.map(async (key) => [key, await urls.get(key)] as const)));
  return namedImages(html, (key) => found.get(key));
}
