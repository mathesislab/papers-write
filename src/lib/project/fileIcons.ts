// The icons of the file tree's files: a glyph per kind of file, with no page around it, in a 24 × 24 box, stroked in
// the colour the tree gives it. Folders keep the app's own filled icon, so that files and folders stand apart. The
// braces, the prompt, the gear, the box and the play mark are Lucide's (https://lucide.dev, ISC License, Copyright
// (c) 2026 Lucide Icons and Contributors); the others are drawn here in the same lines.

export type FileIcon =
  | "markdown"
  | "lines"
  | "latex"
  | "pdf"
  | "image"
  | "code"
  | "html"
  | "data"
  | "shell"
  | "config"
  | "table"
  | "archive"
  | "media"
  | "other";

export const FILE_ICONS: Record<FileIcon, string> = {
  // the Markdown mark (after Dustin Curtis's, CC0): M and a down arrow
  markdown: `<path d="M2.5 17V7l4.25 4.5L11 7v10" /> <path d="M17.5 7v10" /> <path d="m14 13.5 3.5 3.5 3.5-3.5" />`,
  // three lines of text: a text, a bibliography, a log
  lines: `<path d="M4 7h16" /> <path d="M4 12h16" /> <path d="M4 17h10" />`,
  // TeX's logo: T, a lowered E, X
  latex: `<path d="M1.5 6.5h7" /> <path d="M5 6.5V16" /> <path d="M13.5 10H10v9h3.5" /> <path d="M10 14.5h3" /> <path d="m15 6.5 7 9.5" /> <path d="m22 6.5-7 9.5" />`,
  // the letters PDF
  pdf: `<path d="M2 18V7h3.25a2.75 2.75 0 0 1 0 5.5H2" /> <path d="M10 7v11h1.75c2 0 3.25-2.25 3.25-5.5S13.75 7 11.75 7z" /> <path d="M18 18V7h4.5" /> <path d="M18 12.5h3.75" />`,
  // a hill and the sun
  image: `<path d="m2.5 19 6-7 4.5 4.5 3-3 5.5 5.5" /> <circle cx="16.5" cy="7" r="2" />`,
  // angle brackets; HTML's with a slash between
  code: `<path d="m8 6-6 6 6 6" /> <path d="m16 6 6 6-6 6" />`,
  html: `<path d="m7 6-5.5 6L7 18" /> <path d="m17 6 5.5 6-5.5 6" /> <path d="m14 4-4 16" />`,
  // Lucide's braces
  data: `<path d="M8 3H7a2 2 0 0 0-2 2v5a2 2 0 0 1-2 2 2 2 0 0 1 2 2v5c0 1.1.9 2 2 2h1" /> <path d="M16 21h1a2 2 0 0 0 2-2v-5c0-1.1.9-2 2-2a2 2 0 0 1-2-2V5a2 2 0 0 0-2-2h-1" />`,
  // Lucide's terminal: a prompt
  shell: `<path d="M12 19h8" /> <path d="m4 17 6-6-6-6" />`,
  // Lucide's settings: a gear
  config: `<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915" /> <circle cx="12" cy="12" r="3" />`,
  // a grid
  table: `<path d="M3 9h18" /> <path d="M3 15h18" /> <path d="M9 4v16" /> <path d="M15 4v16" />`,
  // Lucide's package: a box
  archive: `<path d="M11 21.73a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73z" /> <path d="M12 22V12" /> <polyline points="3.29 7 12 12 20.71 7" />`,
  // Lucide's play mark
  media: `<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z" />`,
  // anything else: a dot
  other: `<circle cx="12" cy="12" r="2" />`,
};

/** How much a file stands out in the tree: the sources one writes (Markdown, LaTeX, texts, bibliographies) and what
 *  one looks at or puts in them (PDFs, HTML pages and slides, images, sound and video) stand out; the others (code,
 *  settings, data and tables, LaTeX's classes and the files its builds leave, logs, archives) are muted, each with
 *  its icon. */
export type Weight = "edit" | "view" | "quiet";

type Kind = [FileIcon, Weight];

const BY_EXTENSION: Record<string, Kind> = {};
const kinds: [FileIcon, Weight, string][] = [
  // the sources one writes, the outputs one looks at, what one puts in them
  ["markdown", "edit", "md markdown qmd rmd"],
  ["lines", "edit", "txt rst org adoc bib"],
  ["latex", "edit", "tex ltx"],
  ["html", "view", "html htm"],
  ["pdf", "view", "pdf"],
  ["image", "view", "png jpg jpeg gif svg webp tif tiff bmp ico heic eps ps"],
  ["media", "view", "mp3 wav ogg flac m4a mp4 mov mkv webm avi"],
  // the rest, muted, each still with its icon: code, settings, data, LaTeX's classes and the files its builds leave
  [
    "code",
    "quiet",
    "py js mjs cjs ts tsx jsx r jl rs c h cc cpp hpp java go m lua rb php pl swift kt scala f f90 css scss svelte vue lean",
  ],
  ["shell", "quiet", "sh bash zsh fish ps1 bat cmd"],
  ["data", "quiet", "jsonl geojson ipynb xml"],
  ["config", "quiet", "json yml yaml toml ini cfg conf env lock"],
  [
    "latex",
    "quiet",
    "cls sty bst dtx ins aux bbl blg out toc lof lot fls fdb_latexmk synctex bcf nav snm vrb dvi xdv idx ind ilg glo gls",
  ],
  ["lines", "quiet", "log"],
  [
    "table",
    "quiet",
    "csv tsv xls xlsx ods nc h5 hdf5 parquet feather npy npz mat",
  ],
  ["archive", "quiet", "zip gz tgz tar bz2 xz 7z rar zst"],
];
for (const [icon, weight, extensions] of kinds)
  for (const extension of extensions.split(" "))
    BY_EXTENSION[extension] = [icon, weight];

/** Names that say their kind without an extension. */
const BY_NAME: Record<string, Kind> = {
  makefile: ["config", "quiet"],
  gnumakefile: ["config", "quiet"],
  dockerfile: ["config", "quiet"],
  justfile: ["config", "quiet"],
  latexmkrc: ["config", "quiet"],
  ".latexmkrc": ["config", "quiet"],
  ".gitignore": ["config", "quiet"],
  ".gitattributes": ["config", "quiet"],
  ".editorconfig": ["config", "quiet"],
  license: ["lines", "edit"],
  readme: ["lines", "edit"],
};

/** The icon of a file and how much it stands out, by its name. */
export function fileKind(name: string): Kind {
  const lower = name.toLowerCase();
  if (BY_NAME[lower]) return BY_NAME[lower];
  // LaTeX's files of two extensions, not an archive nor XML
  if (lower.endsWith(".synctex.gz") || lower.endsWith(".run.xml"))
    return ["latex", "quiet"];
  const dot = lower.lastIndexOf(".");
  return (dot > 0 && BY_EXTENSION[lower.slice(dot + 1)]) || ["other", "quiet"];
}

/** The icon of a file, by its name. */
export const fileIcon = (name: string): FileIcon => fileKind(name)[0];
