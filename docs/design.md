# Design (draft)

A desktop app to write papers in plain text: Markdown with LaTeX where
needed, cited from the papers library, built into a journal's format by
texmark, and reviewed by co-authors in a suggesting mode that leaves the
manuscript untouched until a change is accepted, and that travels through
git or as a file.

First of all a text editor: it opens any file at once, in as many windows
as wanted, with or without a project.

Status: built, as written here (the README says how to use it).

## What exists

| Kind | Tools | Suggest / comment | Plain files, local, git |
|---|---|---|---|
| Word processors | Word, LibreOffice, Pages | yes, mature | no: binary, own format |
| Online, rich text | Google Docs | yes, the reference UX | no: online only |
| Online, LaTeX | Overleaf | track changes on paid plans (and the community fork *overleaf-cep*, self-hosted) | git bridge on paid plans; online |
| Online, other | Typst app, Authorea, Curvenote/MyST, HackMD | some comments; suggestions partial or paid | own formats, online |
| Self-hosted, academic | Fidus Writer (AGPL) | track changes, citations, LaTeX/JATS export | its own database, not files |
| Local Markdown | Zettlr, Obsidian, Typora, MarkText, iA Writer, Quarto / Positron | none of their own | yes |
| Local LaTeX | TeXstudio, TeXShop, VS Code + LaTeX Workshop / texlab | none | yes |
| Markup for changes | CriticMarkup (`{++ ++}` `{-- --}` `{~~ ~> ~~}` `{>> <<}`); LaTeX `changes` package | inline in the file | yes, but the file itself changes |
| Plugins on that markup | Obsidian: CriticMarkup (Fevol, beta), Inkling Markup; VS Code: Critique Markup | suggest mode writing CriticMarkup into the file | yes |
| Sidecar review files | MRSF (draft spec, 2025–26) with Sidemark for Obsidian and VS Code; markdown-review; mdreview | comments, and (Sidemark) replacements to accept or decline, in `paper.md.review.yaml` | yes; nothing git-specific |
| Diff of versions | latexdiff, `git diff --word-diff`, GitHub "suggested changes" in a PR | after the fact; GitHub's are line-based and online | yes |
| Research | Ink & Switch Patchwork (Automerge: branches, edit groups, diff views for prose) | the closest to the idea | a prototype, not a tool |

What no tool does: a local, plain-file editor for academic Markdown with the
library's citations and a journal build, whose suggestions and comments are
files of their own in the repository. The nearest kit is VS Code with
Sidemark, LaTeX Workshop and a citation extension: most of the parts, none of
them made for each other, nothing for the library or texmark, and too much
for co-authors who are not programmers.

What to take rather than make:

- The editor: CodeMirror 6, as papers-review.
- The conversion: pandoc and texmark (already the pipeline). Pandoc also
  writes Word documents with tracked changes and comments and reads them
  back (`--track-changes=all`; checked with pandoc 3.9).
- The library: papers-core / papers-rs, as Papers Desktop and papers-review.
- The anchoring of comments: the W3C text-quote selector (prefix, exact,
  suffix), as Hypothesis and MRSF use it.
- The PDF: tauri-plugin-pdfkit. latexdiff and latexmk from the TeX
  installed.

## Principles

- A text editor first: any file opens at once, alone, in its own window.
  A project adds to it; it is never required.
- The text is edited as text. Previews show the result; nothing is edited in
  a rendered view.
- Plain files, no database. A project is a folder, usually a git repository.
- Suggestions and comments stay out of the manuscript: it changes only when
  someone edits it directly or accepts a suggestion. A project may choose
  otherwise, its suggestions kept in the text as CriticMarkup for co-authors
  whose tools read it (In the text, below); the review's notes are the
  default.
- Every file the app writes merges in git without conflicts in normal use,
  and reads in a diff.
- Co-authors without git, or without the app, are not shut out.
- Tauri 2 and SvelteKit, macOS first, as the rest of the family; Linux next.
  What macOS has natively has its counterpart there behind one interface:
  PDFKit and pdf.js (the PDF views, `pdf.ts`), the Finder and the file
  manager, ⌘ and Ctrl (`platform.ts`: the keys shown, the Trash's keys).

## The family: what is shared

### The editor, in papers-write

The editor lives in papers-write, and papers-review takes it from there at a
tag (npm and Cargo git dependencies), as papers-review took papers-core from
papers-desktop. It moves to a repository of its own only if a third app
needs it, as papers-rs did.

- `src/lib/editor/`, exported as `papers-write/editor`: the CodeMirror setup
  (fonts, readable width, word count, reload keeping cursor and undo), the
  Markdown + LaTeX language, the symbols and their list, the file editor
  (load, save, changed on disk, Reload or Keep mine), the headings for an
  outline, find and replace, the
  completion with its sources given by the app (citations, labels, paths),
  the reference list, and the review overlay (suggest mode, comments). What
  is one app's own (the page and line of a quote in papers-review, the
  commands that search the references) is passed in by that app.
- A crate of papers-write's workspace (later): files written atomically and
  watched, the references (papers-core: the project's `.bib`, the papers
  library), and the review files (read, written, anchored, accepted).
- `src/lib/project/`, exported as `papers-write/project`: the project bar
  (`ProjectBar.svelte`: a column of tiles, each in its colour with its label,
  the current one marked, an optional detail line and level bar; `items`,
  `onswitch(id)`, `onmenu(id, event)`, `onadd()`), the labels of the tiles
  (`bar.ts`: the short name or the initials, on one line or two, the font
  fitted) and the colours (`colour.ts`). What a tile says and does is each
  app's: papers-review gives the due date as `detail` and how near it is as
  `level`, papers-write the words and the open suggestions. The colours by
  name are `write_core::colour` (papers-review's `colour.rs`). The info card
  stays each app's: their project files say different things.

The editor came out of papers-review with its history, and so did the
project bar's labels and colours (`bar.ts`, `colour.ts`, their test, and
`colour.rs`).

### One app or two

papers-review and papers-write as one app:

- For: one install, one updater, one settings window; one project model, one
  project bar; reviewing a manuscript and writing one's reply side by side;
  no code kept twice.
- Against: they are centred on different things (the PDF fills
  papers-review, with the review over it; the text fills papers-write, with
  the preview beside it), and every view of each would carry the other's
  menus and commands. A quick plain editor is harder to keep quick inside a
  larger app. Their project files say different things (`review.toml`:
  journal, due date, manuscript; `write.toml`: build, bib, journal
  template). Two simple apps are easier to explain than one with modes.

Chosen: two apps, everything below the window shared, from papers-write.
One app later is then a matter of windows, not code.

## The app

- Opens any text file: Open With and the Dock, `⌘O`, `⌘N` for a blank one,
  a command (`pw paper.md`, not yet), files dropped. A new window is untitled
  text kept in its tab, saved with `⌘S` (a file is saved as typed).
  A window per project, a tab per file: each tab is a page of its
  own, a child of the window, shown in front or hidden but alive (text, undo,
  scroll, find kept), so the backend's per-document state stays per page.
  The windows and their tabs are the crate papers-tabs (`crates/tabs`), shared
  with papers-review: a model of the sets of tabs tested without windows, and
  the windows driven from it; the app says what its pages are (a `Host`:
  `tabs.rs` here). The pages draw the strip of tabs themselves (Tabs and
  TabStrip of papers-write/project, shared with papers-review). A tab's page is
  shown once it says it is drawn, the page before staying in view till then,
  so no tab shows an empty page. A single tab shows in the strip too, to be
  closed. A project whose last tab is closed, or that has nothing to open with
  (no main document), stays with no file open: a page of its frame without a
  text (papers-tabs' page of no file, `routes/no-file`), not a tab; a file
  opened takes its place, ⌘W on it takes the project away. Every tab of a project, a text, a PDF or a
  history, has the same frame (ProjectFrame of papers-write/project, also
  papers-review's): the project bar, the project's sidebar, the strip of
  tabs; only the content under the strip changes from tab to tab. macOS's own tabs are not
  used: on recent macOS their bar cannot be hidden, and they are macOS only;
  this works the same on Linux and Windows.
  Opens in well under a second: the library, pandoc and git are loaded when
  first needed. It stays in the Dock when the last window closes, as
  papers-review does, so the next window is there at once; on Linux closing
  the last window quits, its windows kept for the next start. Tabs are dragged
  to another place (or Window ▸ Move Tab Left, Right), and gone through as
  Sublime and VS Code have it: ⌃Tab the tab in front before (again while ⌃ is
  held, the one before that), Back and Forward among the tabs visited, ⌘1…⌘9
  (Alt elsewhere) a tab by its place; papers-review the same (papers-tabs'
  `menu`, and ProjectFrame for ⌃ let go). At the start the tab in
  front of each window loads first and the others one at a time after it
  (twenty loading at once kept every one from showing for seconds).
- Saving: a file is written half a second after the typing stops, unless
  Settings ▸ Editor ▸ Save automatically is off (then ⌘S, and before a build,
  a commit or an export). Text not saved is kept as a draft in the app's cache
  (`unsaved/`) and comes back with its tab after a quit or a crash. A tab with
  changes not saved has a star; its window shows it as the platform does (the
  dot in the close button on macOS, a star after the title elsewhere:
  papers-tabs' `Host::edited`).
- The column of text: its width dragged at its margins or set in the
  toolbar (View ▸ Text Width), the whole window zoomed (⌘= ⌘− ⌘0 with a text in
  front; A− A+), light, dark or as the system is (View ▸ Appearance), the
  windows' own background following it.
- Go to File… (⌘P): a file of the project by the letters of its name in order,
  `@` a heading of the text in front, `:42` a line. Switch Project… (⌃⌘P, Ctrl+Alt+P
  elsewhere) the same for the projects of the bar and the recent ones. Open…
  starts in the project's folder.
- Outside macOS the menus are as GNOME's apps have them: no menu of the app's
  name, Quit and Settings… in File, About in Help.
- A file alone already has most of it: its front matter says the
  bibliography and the journal, the papers library is found as papers-review
  finds it, the preview and the build work.
- A project (File ▸ Open Project, a folder) adds the project bar, as in
  papers-review and with its component: a tile per project in its colour
  with its short name, and a bar in its colour at the top of the window. A
  file opened from inside a project's folder (or below) belongs to it, and
  opens in its tabs. A window shows one project at a time, as in
  papers-review: a tile switches it to that project (its tabs as left, or as
  saved, else its main document). With Settings ▸ Window ▸ Each project in its
  own window, there is no bar: each project has a window. The other projects' tabs stay alive, hidden. Each project's tabs
  and the windows open as the app quits are kept in `state.json` and opened
  again at the next start. The sidebar is the project's, the same in all its
  tabs and kept (shown, its width, its tab); so are the folders open in its
  tree, which are not kept: a project opens with its folders closed. The tree
  keeps the keys (arrows, Enter, and the Trash's keys as the file manager has
  them: ⌘⌫ on macOS, Delete elsewhere). The project bar is always shown, shown
  on hover at the window's left edge (sliding in over the page; PDFKit's view,
  above the page, makes way), or hidden; its tiles are dragged to another
  place.
- What differs from papers-review is what a project says. No due date: the
  tile shows the main document's words and its open suggestions (whether the
  last build passed, later). The info card asks for the name, short name,
  colour, main file, build folder and library, not a manuscript ID; the
  journal and the bib stay in the front matter.
- A project may be a folder of notes (`kind = "notes"`; offered for a folder
  that Obsidian, Logseq, Foam, Zettlr or Dendron keeps): no main document, it
  opens on the note changed last, and Find in Project is a search of the notes
  by title, name and text, which makes a new note of a query.

## The project

```
ice-sheet-paper/              a git repository, or any folder
├── write.toml                what the files do not say
├── paper.md                  the manuscript, texmark's yaml front matter
├── references.bib            grows as keys are cited
├── figures/
├── build/                    texmark's output (ignored by git)
└── .papers-write/            the review (below)
```

texmark's front matter stays the truth for what it reads (`journal`,
`template`, `bibliography`, `figure_folders`, `copy_figures`, …).
`write.toml` holds the rest: name, short name and colour, the main file(s),
the build folder, the library searched. A folder without it opens with a
card asking for these, and offers to start from the paper-draft skeleton.

```toml
name = "Ice sheet paper"
short = "ISP"
colour = "teal"
main = "paper.md"        # or an array
build = "build"
engine = "quarto"        # optional: texmark without; a .qmd is Quarto's
library = "refs.bib"     # optional
kind = "paper"           # or "notes" (a folder of notes)
review = "in-file"       # suggestions as CriticMarkup in the text; or "notes"; without: by document
profile = "synopsis"     # the build profile a fresh checkout starts with
```

It is read as written and changed key by key (`toml_edit`), so comments and
keys the app does not know stay. The bar and the recent projects are the
app's (`state.json` in its data folder), not the project's. As built, `build`
and `library` are kept but not yet used by the build and the references.

## The editor

- From papers-editor (fonts, readable width, symbols, word count, reload).
- Highlighting, as Lezer extensions of the Markdown parser: the yaml front
  matter; math inline and display (`$…$`, `$$…$$`, `\begin{equation}`…),
  highlighted as LaTeX inside; raw LaTeX commands; pandoc citations
  (`[@key]`, `@key`, `[-@key; @key2, p. 3]`) and `\cite{}`; cross-references
  (`@fig:x`, `\ref{}`, `{#fig:x}`); fenced divs and attributes; CriticMarkup
  if present.
- Completion (`Tab` / as typed): citation keys after `[@`, `@`, `\cite{`,
  from the bib first, then the library (marked "adds to references.bib");
  labels after `@fig:`, `\ref{`, `\eqref{`; figure paths; LaTeX commands and
  environments, with snippets for equations, figures, tables; the symbols;
  front-matter fields and texmark's journals.
- The bib grows: citing a library key copies its entry into the bib of the
  front matter. A check lists keys cited but missing (offered from the
  library), and entries never cited (offered for removal).
- Hover: an equation rendered (pandoc's MathML), a figure's thumbnail, a
  reference's citation, a label's target.
- Outline of the sections; diagnostics for undefined labels and keys;
  spelling from the system. Grammar (Harper, a local Rust checker) later.
- Live Preview (an option, once "Figures in the text"): the Markdown shown
  rendered in the editor but where the cursor is (there as typed, the marks
  of emphasis, code, headings and links hidden but in the construct the
  cursor touches); as the cursor goes from a block to another its line stays
  where it is on screen, the blocks above changing height; each figure under its line,
  a PDF figure as its first page drawn by pdf.js (WebKitGTK draws no PDF in an
  `<img>`).
- Read Aloud (when Settings names a command): the selection, the paragraph,
  or a PDF's page from the line clicked, given to that command.
- Outside macOS the keys follow the editors there (Ctrl+G Go to Line, F3 Find
  Next, Ctrl+H Replace, Ctrl+/ Toggle Comment); every text that shows a key
  goes through `keys()`, which writes ⌘ as Ctrl there.
- `.tex` files: a LaTeX mode (`lang/tex.ts`, a stream language with the tags
  of the Markdown mode; no typed symbols, the file stays ASCII), the same
  completion (every command name; keys from the `\bibliography` and
  `\addbibresource` of the file; labels from `\label{}`), built with latexmk;
  the texlab language server later. `.bib` stays plain.

## Previews and builds

- Quick preview, beside the text: pandoc to HTML with `--citeproc` and
  MathML (WebKit renders it natively, so no MathJax and no network), the
  parser texmark uses, so what shows is what the build reads. One pandoc run
  per window at a time (a newer request kills the old), images embedded as
  data URIs (under 5 MB; no asset protocol or CSP to scope), in a sandboxed
  frame whose policy runs none of the document's scripts. Cross-references
  stay as pandoc leaves them. A chapter that names no bibliography is given
  the main document's, and its references to the other chapters (a thesis's
  `chapters:`) their numbers from a table of the whole document's labels, made
  aside and kept till a file changes.
  A 9,400-word paper with 60 display equations takes 0.22 s, fast enough to
  run a moment after the typing stops. It follows the cursor.
- The preview's frame is loaded once; as the text changes, only the blocks
  of the page that differ are replaced (the others keep their images and
  the frame its scroll). A preview in a tab behind another is made when it
  is shown, not at each pause of the typing.
- The preview's images are named by a key in the HTML (the file's path, date
  and size) and asked once by the page, which keeps them: the HTML made at
  each pause is then the text's alone.
- The paragraph being typed is shown in the preview at each letter: pandoc
  is run on that block alone (a few milliseconds), and what the whole run
  made of it (printed citations, the numbers of references and notes) is
  kept where the text has not changed. The whole text is made again at a
  pause of twice the time a whole run takes (at least 300 ms). Headings,
  figures, tables, display equations, and a block just added or removed
  wait for the whole run. A whole run of an earlier text that ends while
  letters are typed does not take the block back.
- A step that holds a page's thread over 40 ms is written in the app's log
  with its name (`held.ts`), as freezes of the main thread are.
- Build with Quarto: a `.qmd`, or the Markdown of a project whose `write.toml`
  says `engine = "quarto"`: `quarto render --to pdf` into the build folder,
  `keep-tex` (the `.tex` maps errors to Markdown lines, as texmark's) and
  `latex-auto-install: false` (a build never runs tlmgr). Quarto writes
  `name.tex` beside the document whatever the output folder: moved into the
  build folder after, and one already there that is not Quarto's stops the
  build rather than be written over. Its marked-up PDF: both versions by
  `quarto render --to latex` (figures copied beside), latexdiff, then latexmk
  with Quarto's engine (lualatex, or `pdf-engine`).
- Build: texmark with `--pdf` into `build/` beside the document (⇧⌘B, ⌘B
  being Bold; ⌥⇧⌘B shows the PDF in a tab, PDFKit, which reloads by itself when the file
  changes), one build per document at a time, the status only told to the
  page. Failures list the `!` errors of `build/name.log` with their `.tex`
  lines. A `.tex` document is built by latexmk itself in its folder
  (`-outdir=build`, so `build/name.pdf` as texmark's, and `-file-line-error`):
  an error `file:line:` at the document's own file is a line of the editor,
  and a click puts the cursor there. Not yet: rebuilt on save; the errors
  mapped back to the Markdown's lines.
- Marked-up PDF: two versions each converted by texmark to LaTeX, then
  latexdiff and latexmk: the marked-up manuscript journals ask for with a
  revision. Built: a tag or one of the last 30 commits of the file, or
  another file, against the text now (`build/diff/old` the earlier text as
  LaTeX only, `build/diff/new` the current one built, as texmark copies the
  journal's class files and the bibliography only when it compiles, and there
  `diff.tex` is made and compiled). Not yet: a base and its suggestions
  accepted, two commits. For a `.tex` document: latexdiff of the earlier and
  the current file directly, `diff.tex` compiled by latexmk from the document's
  folder into `build/diff/`.
- Build profiles: what Build does, as files of the project
  (`.papers-write/build/<name>.toml`: a command, the PDF it makes, and whether
  Build runs it, starts it as a watch process, or only shows its PDF). One is
  active, chosen in the Build button's menu; without one Build builds the
  document in front, as above.
- The PDF beside the text (View ▸ Show PDF): the one chosen for the file,
  else the one built from it, read again when it changes on disk. Both ways
  between text and PDF: ⌘-click (Ctrl elsewhere) in the PDF opens the source
  at the words clicked, ⌘-click in the text (Show in PDF) shows its place in
  the PDF. Exact where the build left a map beside the PDF (texmark's
  `.srcmap.json`, SyncTeX's `.synctex.gz`); else by the words around the
  place.
- The PDF views: PDFKit's on macOS (tauri-plugin-pdfkit, a native view over
  the page), pdf.js's elsewhere. Both take the same props and answer the same
  commands (`PdfViewer`, `pdf.ts`): zoom, pages, back and forward, find, the
  outline (the sidebar's Outline and the PDF's tools), ⌘-click to the source,
  the right-click menu, Show in PDF marking the word where its neighbours are
  most like the source's. What reads a click or picks the place is shared; each
  view only gives a page's text and a place in it (pdf.js's text layer,
  PDFKit's `place`) and marks a stretch of it.
- TeX: the one installed (MacTeX / TeX Live), through latexmk; the app says
  so when there is none. Not tectonic: latexdiff and the journals' classes
  need a full TeX anyway, and texmark already calls the installed engine.

## Suggesting and comments

### Choices weighed

1. CriticMarkup in the file: plain text, readable everywhere. But the
   manuscript itself changes with every suggestion, the build must strip
   it, and it fights with math and LaTeX. Kept as an export, and as an
   option of a project whose writers' tools read it (In the text, below).
2. A whole copy of the document per reviewer (or a git branch): the
   reviewer edits freely, and the copy is compared with the manuscript.
   But each copy drifts from the manuscript as the author works, so every
   comparison mixes the reviewer's changes with the author's own; a
   rejection has nowhere to live; and comments need anchors anyway. Kept as
   a way in: a copy or branch can be turned into suggestions.
3. References into a version (chosen): each suggestion or comment says
   which version of the text it was made on and where in it, and that
   version is kept. The manuscript is untouched, and a suggestion can be
   carried onto any later version exactly.

### The review files

```
.papers-write/review/paper.md/
├── bases/
│   ├── 3f2a91c….md       each version of paper.md that was reviewed,
│   └── 8b04e7d….md       named by its git blob hash
├── jane-doe.toml         Jane's suggestions, comments, replies, decisions
└── alex-robinson.toml
```

- A base is written when the first suggestion or comment is made on that
  version. In git it costs nothing when that version was committed: git
  stores the same content once, whatever its name. Without git it is what
  lets the review stand alone.
- One file per person, which only that person's app writes and only by
  appending. Two people reviewing at once never touch the same file, so git
  merges them without conflict, and a file sent back by e-mail is simply
  added. The state of the review is all the files read together.
- Not a folder per round: a person's suggestions may be made on several
  versions in turn (they pull a new one halfway), and each record says its
  own base. A round is a label on the records, for showing, accepting and
  sending one round.
- Resolved records and the bases no record needs any more can be cleared
  (Clean Up Review, below); git history keeps them.

```toml
[person]
name = "Jane Doe"
email = "jane@example.org"

[[record]]
id = "jane-doe-7"
kind = "suggestion"        # suggestion | comment | reply | decision
time = "2026-11-05T14:02:11Z"
round = "second draft"
base = "3f2a91c…"
start = 10412              # UTF-8 byte offsets into the base
end = 10431
prefix = "the grounding line "
exact = "retreats rapidly"
suffix = " when the bed slopes"
insert = "retreats irreversibly"
text = "Stronger, and what Fig. 3 shows."

[[record]]
id = "jane-doe-8"
kind = "comment"
time = "2026-11-05T14:05:40Z"
base = "3f2a91c…"
start = 11020
end = 11076
prefix = "…"
exact = "…"
suffix = "…"
text = "Cite Schoof (2007) here?"

# in alex-robinson.toml
[[record]]
id = "alex-robinson-12"
kind = "decision"
time = "2026-11-06T09:00:00Z"
on = "jane-doe-7"
decision = "accepted"      # accepted | rejected | resolved | reopened | withdrawn
```

The `[person]` header may also hold `through = 12`, set by Clean Up Review: the
highest number of the ids it removed, so that new ids go above it.
It may hold `colour = 4` (1 to 6) too: the colour its person chose in Settings, which
co-authors see their suggestions and comments in (the colour of the hash of the
slug when there is none). It is the second thing but appending that an owner
does to their own file: the header alone is rewritten (the records byte for byte,
atomically) when the setting changes.

A reply has `on` (the record answered) and `text`. A counter-suggestion is a
suggestion with `on` (the suggestion it answers) and its own base. A
suggestion edited by its author is a new record with `supersedes`; the latest
one counts. TOML, because a record is appended as one `[[record]]` table at
the end of the file, which needs no rewriting of what is there. The hash is
git's blob hash of the text (`git hash-object`). The quote (`prefix`,
`exact`, `suffix`, up to 32 characters of context) is kept with the offsets.
The app talks in UTF-16 code units of the current text (what CodeMirror
counts); the core converts.

The format is the app's own, documented, with MRSF's field names where they
fit and an MRSF export. MRSF itself does not fit: one file per document,
which conflicts in git when two people append, anchors by line and column,
and no version or decisions.

### Clean Up Review

The one thing but appending that is done to a person's file, by its owner
only (the file is written beside and moved over the old one). The rule:

- Everybody cleans their own file; nobody's file is touched by anyone else. The
  fold leaves decided items out already, so the review looks the same before
  and after, for everybody.
- Removed from the user's file: the suggestions and comments of items that are
  resolved (accepted, rejected, resolved, withdrawn), with the older records of
  an edited one and the replies in its thread, unless an open
  counter-suggestion still answers it; and decisions and replies of the user
  that name a record no file has any more.
- A decision of the user on an item still in someone else's file stays:
  without it the item is open again. It goes at the user's next clean-up after
  the item's owner has cleaned up. (So an item decided by two people takes a
  clean-up by each, the owner's first.)
- Bases no record of any file names, other than the text of the document as it
  is, are deleted: they belong to nobody, and the current text's is kept so
  that a suggestion made in another clone on it still finds its base.
- Nothing is done while a review file cannot be read.
- `through` keeps the ids removed from being given again: a decision of
  someone else naming one must not land on a new record.
- Git has all of it in its history. A `.review` package made before the clean-up
  can bring removed (decided) records back when it is merged.

A sheet says what goes before: "Remove 3 resolved records of yours, 2 bases?
The 4 resolved items of others stay in their files until they clean up. Git
history keeps everything." In the core: `review::cleanup_plan(doc, me)` (what
would go) and `review::cleanup(doc, me)`.

### A new version

The manuscript changes under a review: the author goes on writing, or a
reviewer pulls a newer version halfway. Each record is carried from its base
to the current text through the diff between the two (word level), so it
lands where its text now is:

- its text unchanged: shown in place;
- the text around it changed: moved with it, nothing to do;
- its own text changed: the suggestion is merged three ways (base, current
  text, base with the suggestion). If the two changes do not overlap it
  still applies; if they do, it is shown as outdated, with what it said and
  what is there now, to apply by hand, re-anchor or drop. A comment on
  changed text stays, marked as such.

Without a base (an imported review whose version is lost) the quote is
searched for, fuzzily.

None of this needs the review to go one way. Several people review the same
version at once, each in their own file, and all of it shows together. The
author accepts some, which makes a new version; someone reviews that one
while their earlier suggestions are carried onto it; two people go back and
forth on a passage with counter-suggestions. Two suggestions on the same
text both show; accepting one leaves the other outdated, to be dealt with.

### In the app (as built)

- The panel at the right lists the open items in text order and replaces the
  preview while shown (the two do not share the window). Accept puts the
  replacement in the text as an edit of the editor, then appends the decision;
  accepting a counter-suggestion also decides the suggestion it answers, and
  rejecting a suggestion rejects the counter-suggestions still open on it.
- A counter-suggestion from the panel replaces all of what the first one puts
  there: the commands take its positions relative to that replacement (the
  core makes it on the text as the first would leave it).
- Accept All takes the open suggestions that are exact or moved, from the end
  of the text backwards, leaving those that are outdated, answered by a
  counter-suggestion or overlapping one taken. The panel's foot does the same
  (and Reject all) for the person and the round its filters show, "Accept all
  of Jane Doe in round 'Draft of 5 Nov'"; the Review menu's act on everyone.
- The views (Review ▸ All Markup ⌥⌘1, Accepted ⌥⌘2, Original ⌥⌘3, per window)
  are decorations only: Accepted hides the replaced text (atomic ranges, so the
  cursor skips it) and shows the insertions as plain text in the author's
  colour; Original draws no suggestion (the user's own inserted text hidden),
  comments stay marked. Suggest mode is
  All Markup only: choosing it sets the view back, choosing another view leaves
  it.
- The review folder is watched while a window shows its document; the page
  reloads the items (also after its own appends) 100 ms after the last change.

### In the text, as CriticMarkup

Suggestions are kept in the text itself or in the review's notes. A project
says which with `review = "in-file"` or `"notes"` (Project Settings, or the
mode control's menu). When it does not (`project::review_store_of`), they are in
the notes, except for a Markdown or Quarto document whose text has suggestions
as CriticMarkup already and whose review has no open items: that one's are in
the text. texmark renders the marks with the LaTeX `changes` package.

Suggestions are not moved between the two (Export as CriticMarkup… and Import
Review… do that).

- The marks are drawn as the notes' suggestions are, in their author's colour
  (`@XY` at the start of the note after a mark; Settings ▸ Review ▸ Initials
  adds it to the user's own).
- Suggest mode writes what is typed as marks: an insertion, a replacement, a
  deletion that grows; typing inside a mark's new text edits it.
- In Live Preview, a mark in a rendered block has the same tooltip, and the
  block stays rendered when it is accepted or rejected: the preview's HTML
  says where each mark starts in the text (`data-critic`).
- Accept, Reject and Resolve are edits of the text, undone as any. The panel
  lists the marks; the Review menu acts on them as on the notes (one
  `Reviewer`: `reviewer.ts`); the views and Clean Up are the notes' only.

### In the editor

- Edit mode: typing changes the file.
- Suggest mode: typing changes only the reviewer's file. The editor shows
  the current text with the suggestions laid over it: insertions coloured
  by person, deletions struck through, as Word's All Markup. Typing runs
  together into one suggestion until the cursor leaves it, as in Google
  Docs. The user's own suggestions are held in the editor's text, as Word
  holds tracked changes (the editor's `review/held.ts`): what they insert is
  text, clicked into, selected, typed into and deleted as any; what they
  delete stays, struck. The file is the editor's text without the inserted
  text: it is what is saved, built and previewed, and every position the app
  gives or is given (items, comments, Show in PDF, a build's errors) is of it.
  Undo and redo are the editor's, the marks with the text.
- A suggestion can answer another: a counter-suggestion, in the thread of
  the first, made on the text as the first would leave it (its base is the
  first suggestion). Accepting it accepts both; rejecting the first rejects
  it too.
- Comments: on a selection, in the margin, with replies; resolved ones
  hidden.
- Accept or reject one (in its tooltip, the panel, or Review ▸ Accept Change
  for the one at the cursor), a selection, all of a person or a round, all.
  Accepting writes the file and appends the decision; with git the next
  commit's message says it ("Accept 12 suggestions of Jane Doe", Git below).
- Views: All Markup, Accepted (as if all were accepted), Original.
- Tools can write a review file too: an agent (Claude) suggests in its own
  file instead of editing the manuscript.

### Sending a review, without git

- To someone with the app: Send for Review… makes one file,
  `paper — second draft.review` (a zip made by the system's `ditto`, macOS
  first; two small functions know the zip): `manifest.toml` (kind `send` or
  `back`, the document's name, the base's blob hash, the round, who and when),
  `document/` (the text as sent, with the figures it shows and the bib files
  of its front matter at their relative paths; what is outside the document's
  folder or missing is listed, not sent), `review/` (the review folder: the
  person files and the bases). It opens in the app as the document with its
  changes, unpacked once in the app's data folder, in suggest mode, with a bar
  that says whose draft it is; they suggest and comment, and Send Back makes
  their own `.review` (kind `back`: their person file and the bases it
  needs). Opened by the author, it finds the document (the open window with
  that base among its bases, its text or its history; else it asks) and joins
  the review folder: bases copied if missing, a person's file copied or the
  records whose ids it lacks appended (ids are per person, so the same
  package again adds nothing).
- To someone with Word: Export as Word with Changes writes a `.docx` with
  real tracked changes and comments (pandoc; the math as Word equations).
  They edit with Track Changes on and send it back; Import Review reads
  their changes and comments as theirs, anchored on the text around them.
  Edits made with tracking off are found only if asked (a box in the sheet):
  the whole text is compared with the base made into a .docx by the same
  pipeline as the export, so front matter, headings and citations are alike on
  both sides. Only the text comes back: formatting Word adds is
  dropped, and what pandoc cannot carry is listed.
  Each change is placed by its quote, found by words: the words that changed
  with those around them, ignoring the Markdown's punctuation and markup (the
  text pandoc reads from the .docx is plain, the document is Markdown); what is
  not found, or stands in two places the words around do not tell apart, is
  listed unplaced, not guessed.
- To someone with a plain-text editor: CriticMarkup (`pw review export
  --markdown`), the open suggestions and comments as marks in the Markdown.
  Their marks come back by Import Review (or `pw review import`): the file
  with the marks rejected is the text they had, so each mark is placed
  exactly, or carried through the word-level difference when the document has
  changed since (a mark in a stretch that changed is listed). Whose: the
  name a note begins with, else the one asked for. What the review has open
  already is not added again, so the file exported and sent back adds only
  what is new.
- To read only: a single HTML page (the preview, changes coloured, comments
  in the margin), or the marked-up PDF (latexdiff, comments as margin
  notes).
- From anyone: an edited copy of the file, a commit or a branch: Compare as
  Suggestions… turns the word-level diff into suggestions under their name
  (Ways in, below).

### Ways in

Edits made without the app (in another editor, in git, without suggest mode)
become suggestions to accept or reject one by one. The difference is always
taken from where the other person started, never from the text as it is now:
a diff from the current text would show everything the author wrote since as
a suggestion to undo it.

- A branch or a commit (Compare as Suggestions…, Git ▸ Review Branch…): start
  is `git merge-base HEAD <rev>`, end is the revision. The word-level hunks of
  the diff from start to end are the suggestions, with positions in the start
  text and that text as their base (written like any other). The review's own
  carrying (A new version, above) puts them on the current text: only the
  other person's edits appear, and where the author changed the same words
  the suggestion is outdated, never a silent revert. A revision already in
  HEAD's history has nothing to add (that is Review Commits).
- Commits already on the branch (Git ▸ Review Commits…: a co-author pushed to
  main): start is the file at the parent of the first commit chosen, end is
  HEAD's. The suggestions are made as above, and the file is set back to the
  start text (written as the app writes), so that accepting a suggestion
  brings its change back. The document must have nothing uncommitted (it
  would be lost); nothing is committed (the Commit sheet does it). The first
  commit offered is the first after the user's own last one.
- An edited copy of the file: no history, so the diff is from the current
  text to the copy, under the name asked for.
- Who: each hunk is put down to a commit (`review::history`): of the lines
  with inserted text, the newest commit of the range that wrote them (`git
  blame --porcelain <start>..<end>`); else of the deleted lines, the commit
  that removed them (`git blame --reverse`: the line was last seen in a
  commit; the next commit of the range that touched the file removed it);
  else the newest commit of the range. Its author is the suggestion's (a
  person file each), its short hash and subject the round ("a1b2c3d Tighten
  the abstract"), its date the record's time. Blame is by line: two commits
  that changed one line both come out as the later one.
- Twice: a suggestion whose author already has the same one (same base,
  round, range and text) is not written again, and the sheet says "already in
  the review".

### Git

The app shows the repository's state and offers commits, pull and push for
the files it writes; the rest is left to git. The history of a file is
shown as tracked changes between two commits. Nothing is rewritten.

- State: branch, ahead and behind of the upstream (as of the last fetch, made
  quietly on window focus, at most every 5 minutes) and the files changed,
  at the foot of the window.
- Commit…: the document, its bibliography files and its review folder ticked;
  `git add` of the ticked paths, then `git commit` of them (never `-a`, never
  an amend; what else is staged is left staged). It is the one place a commit
  is made, for writing and reviewing alike (the review panel does not offer
  one). Its message is prefilled from a log the window keeps of what it did
  since the last commit: suggestions accepted or rejected (counted by whose),
  the review cleaned up, a branch or commits reviewed as suggestions, a Word
  review imported; joined into one ("Accept 3 suggestions of Jane Doe; review
  of jane/edits as suggestions"). Writing only leaves it empty, for the user to
  write. A commit empties the log, so does a commit made outside the app (HEAD
  moved, seen when the window gets the keys again; the app's own pull or
  checkout does not), and so does showing another file. A review sent back and
  joined to the document is logged ("review of Jane Doe received: 12
  suggestions, 3 comments").
- Pull is `--ff-only` (never a merge commit, never a rebase: when it cannot go
  forward it stops and says so). Push needs an upstream and is never forced.
- Compare with Commit…: a read-only tab with the text of the commit and the
  changes since (the word-level diff of Compare as Suggestions, from that
  commit to the file now) as tracked changes under "since <rev>", drawn by the
  editor's review. Nothing is written to the review files.
- Review Branch…: `git fetch --quiet` (a failure is not told), then the local
  and remote branches with commits touching the document that HEAD has not
  (`git log HEAD..<branch> -- <file>`; a remote branch at the same commit as a
  local one is left out), with their authors, how many and the last date. The
  one chosen is reviewed as suggestions (Ways in).
- Review Commits…: the last 30 commits of HEAD touching the document, the
  first to review chosen among them (Ways in).

## Code

- The editor (TypeScript, Svelte), exported for papers-review; a crate for
  files, references, review files, anchoring (the diff with `similar` or
  `imara-diff`).
- The app (Tauri): windows, projects, previews and builds (pandoc, texmark,
  latexdiff), git (the `git` command), import and export. A small CLI on the
  review crate (`pw review list|accept|export`).
- The windows and tabs: papers-tabs, told by the app what its pages are
  (`Host`: their titles, whether edited, the windows' background); the Window
  menu's items for the tabs are its own (`menu`), the same in each app.
- One file system watcher for the app (`watch.rs`): each folder watched once
  for all who ask, as Linux allows few watchers per user.
- Where the platforms differ, one interface and an implementation each: the
  PDF views (`pdf.ts`), the keys and the file manager (`platform.ts`).

## Steps

1. The editor out of papers-review, with its history, into papers-write;
   papers-review on it.
2. papers-write: the plain editor (windows, files, highlighting, completion,
   the growing bib).
3. Previews and builds: the quick preview, texmark, the PDF tab, latexdiff.
4. Comments: the review files, bases and anchoring, on the simpler case.
5. Suggest mode: suggestions, accept and reject, the views, new versions.
6. Sending: `.review` files, Word, HTML and PDF; Compare as Suggestions.
7. Projects and git: the project bar, commits, history as changes (built;
   the build folder and library of `write.toml` not used yet).
8. LaTeX files.
