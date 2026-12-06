// The app's settings (settings.rs), for the pages: read, kept as they change, and the part of them the editors take.

import { invoke } from "@tauri-apps/api/core";
import { prefsFrom, setEditorFont, type EditorFont, type EditorPrefs, type Indent } from "papers-write/editor";
import { listen } from "$lib/events";

/** mirrors settings::Settings */
export type Settings = {
  editor_font: EditorFont;
  editor_size: number;
  indent: Indent;
  readable_width: boolean;
  /** the width of the column of text (em) */
  text_width: number;
  line_numbers: boolean;
  /** Live Preview: the Markdown rendered in the editor but for the lines the cursor is on, the figures under their
   *  lines (the key is that of the option it was, "Figures in the text") */
  inline_figures: boolean;
  spelling: boolean;
  /** a file written as it is typed; off: only when saved (⌘S), the text typed kept meanwhile as a draft */
  autosave: boolean;
  /** the user's own sequences typed that become symbols; an empty replacement turns off a default */
  symbols: [string, string][];
  review_name: string;
  review_email: string;
  /** put after the suggestions made in the text itself ({>>@MP<<}); empty: none */
  review_initials: string;
  /** 1 to 6, or null: from the name */
  review_colour: number | null;
  preview_follows: "cursor" | "view";
  /** the suggestions in the text itself (CriticMarkup) in the preview */
  preview_changes: "marked" | "accepted" | "original";
  texmark_path: string;
  quarto_path: string;
  latexmk_path: string;
  pandoc_path: string;
  /** Read Aloud: the command given the text ({text}); empty: none */
  read_aloud: string;
  /** each project in a window of its own, with no project bar */
  project_windows: boolean;
  /** light or dark, or as the system is */
  appearance: Appearance;
  /** the windows' zoom (⌘= ⌘− ⌘0 on a text): 1 is as designed */
  zoom: number;
  /** the interface as large as the text asks (settings.rs `scale`) */
  interface_follows_text: boolean;
  project_colour_edge: boolean;
  /** tabs not shown for this long have their page unloaded (minutes; 0: never); at most this many keep theirs */
  unload_after: number;
  loaded_tabs: number;
  tabs_memory: number;
  tabs_at_start: number;
  /** the project bar: always shown, shown on hover at the window's left edge, or hidden */
  project_bar: "shown" | "hover" | "hidden";
  /** what the project bar's tiles say: the whole name, or the initials with the word count */
  project_tiles: "names" | "initials";
  /** look for updates at start and twice a day; they are installed only when asked */
  check_updates: boolean;
};

export type Appearance = "system" | "light" | "dark";

/** The page light or dark as the settings say (`data-theme` on its root, which theme.css reads); none: as the system
 *  is. */
export function applyAppearance(appearance: Appearance | undefined) {
  const root = document.documentElement;
  if (appearance === "light" || appearance === "dark") root.dataset.theme = appearance;
  else delete root.dataset.theme;
}

/** The settings now, and again with each change (in this or another window): `apply` is called with them at once,
 *  the page's appearance set first. The function that stops it. */
export function watchSettings(apply: (settings: Settings) => void): () => void {
  const both = (s: Settings) => (applyAppearance(s.appearance), apply(s));
  invoke<Settings>("settings").then(both);
  const unlisten = listen<Settings>("settings-changed", (e) => both(e.payload));
  return () => void unlisten.then((f) => f());
}

/** The editors of the window set to the font and size of the settings; their prefs. */
export function applyEditor(settings: Settings): EditorPrefs {
  setEditorFont(settings.editor_font, settings.editor_size / textScale(settings));
  return prefsFrom(settings);
}

/** How much the window is scaled beyond its zoom for the interface to follow the text (settings.rs `scale`): the
 *  editors draw their text that much smaller, so that it shows at the size set. */
export function textScale(s: Settings): number {
  return s.interface_follows_text ? Math.max(1, (0.85 * s.editor_size) / 13) : 1;
}
