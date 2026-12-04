// The projects, as the backend gives them (projects.rs).

import type { Colour, Tile } from "papers-write/project";

/** mirrors write_core::project::Manifest: what write.toml says */
export type Manifest = {
  name: string | null;
  short: string | null;
  colour: Colour | null;
  /** the main document(s), relative to the folder */
  main: string[];
  build: string | null;
  /** what builds the Markdown documents: texmark (none) or Quarto; a `.qmd` is always Quarto's */
  engine: "texmark" | "quarto" | null;
  library: string | null;
  /** the build profile a fresh checkout starts with */
  profile: string | null;
  /** where the suggestions and comments are kept: notes (none) or in the text as CriticMarkup */
  review: "notes" | "in-file" | null;
  /** a paper (none) or a folder of notes */
  kind: "paper" | "notes" | null;
  /** Go to File and Find in Project: the .gitignore followed (null: it is), paths left out, paths brought back */
  gitignore: boolean | null;
  hide: string[];
  show: string[];
  /** the project's notes (View ▸ Show Notes), relative to the folder: notes.md when null */
  notes: string | null;
  /** View ▸ Show Build, Show Review: shown when null, but in a folder of notes */
  show_build: boolean | null;
  show_review: boolean | null;
};

/** mirrors projects::Card */
export type Card = { root: string; defined: boolean; manifest: Manifest; documents: string[] };

/** mirrors projects::Bar: the project of the window's document (none: no bar), and the tiles */
export type Bar = { current: { root: string; name: string; colour: Colour } | null; tiles: Tile[] };
