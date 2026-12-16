# The editor

The text editor of Papers Review and Papers Write: CodeMirror 6, Markdown with the markup dimmed (or plain text in monospace), the symbols typed as sequences or by LaTeX name, the sections of a file as tabs, a list of the references of the project to cite from. It is a self-contained module: only relative imports, no `$lib`, no Tauri. What belongs to an app is passed in.

## Use

Svelte 5 and CodeMirror 6 (`@codemirror/*`, `@lezer/highlight`) are the app's dependencies. From an app that has this repository as an npm git dependency:

```ts
import { FileEditor, RefList, SymbolList, makeEditor, prefsFrom, setEditorFont } from "papers-write/editor";
```

## What the app supplies

`FileEditor.svelte`:
- `load: () => Promise<{ path: string; text: string }>` and `save: (path: string, text: string) => Promise<void>`: where the file is read from and written to.
- `prefs: EditorPrefs`, made with `prefsFrom(settings)` from anything shaped as `EditorSettings` (`{ indent, readable_width, line_numbers }`); `symbols`, the user's own `[sequence, symbol]` pairs; `mono`; `latex` (a `.tex`, `.sty` or `.cls` file: highlighted by `lang/tex.ts`, in monospace, completed as Markdown is but with every LaTeX name after a backslash and the labels read from `\label{}`; the sequences typed and `\name` with Tab are off, the file stays ASCII LaTeX); `onchange`; the bindable `status`, `error`, `path`, `selected`.
- `extensions: Extension[]`: more CodeMirror extensions, for what is the app's own (Papers Review colours the page and line of a PDF quote this way).
- `placeholder`: what an empty editor shows (none by default; Papers Review says how to write a review).
- `hover: HoverSources` (optional; without it there are no tooltips, as in Papers Review): after 300 ms over a formula (`$…$`, `$$…$$`, a math environment; in a `.tex` file found in the text by `latexMathAt(text, pos)`, with `\$` and `%` comments respected), a citation key, an image path (`![…](path)`, `\includegraphics{path}`) or a cross-reference key, a tooltip in the editor's CSS variables; none while a mouse button is down (a selection being made). `HoverSources` is `{ math?(tex, display) => Promise<string>, citation?(key) => Promise<{ label, detail? } | null>, image?(path) => Promise<string | null> }`: `math` gives HTML with a `<math>` element (MathML: Papers Write's `render_math`, pandoc), `citation` the reference (`label` "Schoof (2007)", `detail` the title and journal), `image` a data URL (shown at 240 px wide at most). A cross-reference needs no source: its target is read from the text, as "Figure: The hysteresis loop", "Equation: \tau_b = …", "Section: Introduction" (`labelTarget(state, key)`; Markdown attributes and LaTeX `\label`, with the `\caption` of the figure or table around it). `targetAt(state, pos)` is what the pointer is over.
- `figures: (path) => Promise<string | null>` (optional; off without it): Live Preview. In a `.tex` file, the figures under their lines (`latexFigures.ts`), their images from it (a data URL; null: not found). In a Markdown text, with `pageSheet` (the stylesheet of the app's preview page), the text drawn as the app's preview renders it (`rendered.ts`): the app gives the HTML of each block with its range (`setRendered`), and each block is drawn in a shadow root with that sheet, but the blocks the selection is in, which are shown as typed, in the preview's font and colours (the `--paper-*` variables). In those, the marks of the inline markup are hidden (`marks.ts`: emphasis, code, a heading's `#` and attributes, a link's brackets and address, an escape's backslash), but those of the construct the cursor touches; tables, figures, math and citations stay as typed.
- `diagnostics: Diagnostics` (optional; none without it): wavy underlines with the reason on hover. The editor finds by itself the cross-references to a label the document does not define (`no label fig:x in the document`) and the labels defined twice (both; `labelProblems(state)`). `labels?(text: string) => Promise<string[]>` is the app's too: the labels defined in the files a LaTeX file includes, asked 800 ms after the typing stops and counted as defined with those of the text (`labelProblems(state, included)`). `missingKeys?(keys: string[]) => Promise<Set<string>>` is the app's: of the citation keys of the text (each once) those found neither in the bibliography nor in the library, asked 800 ms after the typing stops (a key under the cursor is not underlined) and again on `recheckKeys()` of FileEditor (`recheck(view)`). The underlines are plain decorations (`.cm-problem-warning`, `.cm-problem-error`), no `@codemirror/lint`.
- `spelling: Spelling` (optional; Markdown only; none without it; `setSpelling(view, app | undefined)` turns it on and off): the system's spell checker on the prose, the underlines (red dotted, `--spelling`) drawn by the editor, WebKit's own checking being off (`spellcheck="false"` on the content; it ignored the attribute on a span, so inline math and code were underlined). The prose is what the syntax tree leaves when math, code, raw LaTeX, the front matter, citation and cross-reference keys, labels, URLs and link targets, attributes, HTML and comments are taken out (`proseRanges`, `notProse`). The visible prose is sent as `check(texts: {id, text}[], language?) => Promise<{id, misses: {from, to}[]}[]>` 500 ms after the typing stops (150 ms after a scroll); the misses are mapped through edits until the next answer, and one at the cursor is not drawn. Hover: `guesses(word, language?)` (a click replaces), `learn(word)`, `ignore(word)`. The language is the front matter's `lang:` (`languageOf`), else the system's.
- `onoutline(headings, here)`: the headings of the text and the one the cursor is under, told as they change, for an outline the app shows where it likes (`Outline.svelte`: the headings by level, the current one marked, a click goes there; `goToHeading(heading)` of the editor takes the cursor there). `outline(state)` is the list, `{ level, title, from, number? }[]` (Markdown headings from the syntax tree, ATX and underlined, none in code; `\section`… lines of a `.tex` file; `number` is the section number as the preview and the PDF have it, "2.1": in Markdown once any heading has a `{#sec:…}` label, skipping `{.unnumbered}` and `{-}`; in LaTeX for the unstarred `\section`…`\subsubsection`, shown before the title), `currentHeading(headings, pos)` the one the cursor is under. Where the outline shows is the app's.
- Find: `find(what)` of the editor, `"find" | "replace" | "next" | "previous" | "selection" | "close"` (the app's menu gives the keys): a bar above the text (`find.ts`: count, case, whole word, regular expression, × at the right; the replace field with Replace and All under it, shown by `"replace"` and hidden by `"find"`, or by the arrow at the left; in suggest mode a replacement is a suggestion). `bind:findbar` says what the bar shows, `"find" | "replace" | null`, for buttons of the app (`findBar(state)`). `replaceAll(query, by)` replaces every match of a search of the project (`{ text, case, word, regex }`); `select(from, to)` selects a range (UTF-16), once the file is read if it is not yet.
- Format: `format(what)` of the editor, `"bold" | "italic" | "code" | "link" | "heading" | "bullet" | "numbered" | "quote"` (`format.ts`; the app's toolbar and menu give the buttons and keys). Bold, italic, code and a link go around the selection, or come off when it is already so; a cursor inside a word formats the word, elsewhere the marks go in with the cursor between them. A heading steps through `#`, `##`, `###` and none; bullets, numbers and `> ` go on or off the lines selected. In a LaTeX file: `\textbf`, `\emph`, `\texttt`, `\href`; `\section`, `\subsection`, `\subsubsection`; `itemize`, `enumerate`, `quote` around the lines (or taken off). It goes in as typing does (`input.format`): in suggest mode it is a suggestion. None in plain text. `formatSpec(state, what, latex)` is the change, for a test.
- `autofocus`: the keys to the editor once the file is read (a window that is the editor).
- `completion: Completion` (optional; without it the editor has no completion, as in Papers Review): what the app gives for the popup of citations, references and LaTeX names (`makeEditor` takes it as `options.completion`). The types are in `types.ts`:
  - `citations(prefix) => Promise<CitationOption[]>`: the papers for `@key`, `[@key`, `[-@key`, `; @key` and `\cite{`, `\citep{`, `\citet{`, `\citeauthor{` (after `{` or `,`). A `CitationOption` is `{ key, label, detail?, inBib }`: `label` is shown ("Schoof 2007"), `detail` beside it (the title); those not `inBib` are listed under "From the library" with a "＋" before the detail. The app does the matching of `prefix`; the list is asked again after each key typed.
  - `oncite(key)`: a citation key was accepted (the app adds it to the bibliography). Accepting inserts the key, nothing else.
  - `paths(prefix) => Promise<string[]>` (optional): the files for `![…](` and `\includegraphics{`, `\input{`, `\include{`.
  - Not the app's: the labels of the document (`{#fig:x}`, `\label{x}`; Quarto's `{#fig-x}` and a code cell's `#| label: fig-x`) after `@fig:`, `@eq:`, `@tbl:`, `@sec:`, `@lst:` (of that kind; `@fig-`... for Quarto's) and in `\ref{`, `\eqref{`; LaTeX names after a backslash: in math and LaTeX environments the usual ones (`lang/latex-names.ts`), in the text only the structural commands and the environments (`\begin{equation}`, `align`, `figure`, `table`), so that `\alpha` and Tab there is still α.
  - Tab and Enter accept the option marked when the list is open (Tab before the symbols and the indent; Enter does what it did otherwise when it is not), Esc closes it. Ordinary prose never opens it.
- The sequences typed (`->`, `^2`, `--`) and `\name` with Tab do not apply in code, in math (`$…$`, `$$…$$`, `equation`, `align`...), in LaTeX environments, in the front matter, nor in citation keys, labels and paths. In math and LaTeX Tab in the middle of a line leaves the text alone (no indent).
- It calls `changedOnDisk()` when the file changed elsewhere; `flush`, `reload`, `focus`, `view`, `undo`, `redo`, `indent`, `outdent`, `list` are exported.
- `review: ReviewHandlers` (optional; without it there is no review, as in Papers Review): the suggestions and comments drawn over the text, and suggest mode. Then `setReview(items)`, `setMode(mode)`, `accept(item)`, `scrollTo(id)` are exported too (see below); `undo` and `redo` step through the user's suggestions in suggest mode.

`RefList.svelte` (the references over the editor):
- `search: (query: string, limit: number) => Promise<Found>`, `closest: (text: string, limit: number) => Promise<Found>`, `sources: () => Promise<string[]>` (the .bib files shown in the footer).
- `text` (a selected reference: the closest papers are listed first), `enter` (what ↵ puts in: `"citation"`, Schoof (2007), by default, or `"pandoc"`, `[@key]`), `oninsert(text)`, `onopen(path)` (a paper's PDF), `onclose()`.
- It gives `cite(form)` (`"citation" | "reference" | "pandoc" | "latex"`): the paper marked put in. macOS takes ⌘. for Cancel before the page sees it, so the app needs a menu item with ⌘. that calls `cite("pandoc")` on the list.

`SymbolList.svelte`: `entries` (`DEFAULTS` and `LATEX` merged with the user's, see `merged`), `oninsert`, `onclose`.

## The review

The suggestions and comments of everyone, drawn over the text as Word's All Markup: the editor's text is always the file's, and nothing of the review is ever in it. The types are in `review/types.ts` (the app's Rust, papers-write-core's `review::Item`, mirrors them); positions are UTF-16 code units of the editor's text.

- Drawn: a suggestion's text struck through and what it puts there after it, both in the colour of its author (from a hash of the person's slug, the `<slug>` of `<slug>-<n>` ids, over `--review-1` … `--review-6`); a comment as a light highlight of its text, or a small mark where it has none. Items whose text changed or is gone (`status` outdated, orphaned) are dimmed; those not `open` are not drawn. The Accepted view applies only suggestions whose text is where it was (exact, moved); outdated and orphaned ones stay unapplied, shown as in All Markup (dimmed). A tooltip on hover says who, when and what (the note or comment, how many replies). A click on one calls `select(id)`.
- Edit mode: typing changes the text as usual; the items move with it until the app gives them again.
- The user's own suggestions are held in the editor's text, as Word holds tracked changes (`review/held.ts`): what they insert is text of the editor, marked inserted; the file's text they delete stays in it, struck. The editor's text is the file's with the user's changes in it; the file's text is the editor's without the inserted text (`fileText(state)`), and positions go from one to the other (`toFile(state, pos)`, `toEditor(state, pos, side)`). Everything the app gives or is given is of the file's text: the items (`setReview`), what is suggested and commented, the places it asks for. FileEditor saves the file's text, and takes and gives positions of it (`select`, `markFound`, `goToLine`, `fileSelection`).
- Suggest mode: what the user types (CodeMirror's `input`, `delete` and `move` changes) goes into the text marked inserted; what they delete of the file's text is struck (Backspace passes over struck text to the character before it); what they delete of their inserted text goes. Their inserted text is typed into, selected and deleted as any text. Marked text that touches is one suggestion; one typed back to the text it struck is taken out. Someone else's suggestions are drawn over the text as before: typing in their range suggests on the text beneath. The symbols typed as sequences and the completion are off. The app's own changes (reading the file again, `replaceText`, `accept`) go through as edits. In edit mode typing changes the file; typed inside the user's inserted text, it is more of it.
- The user's suggestions (theirs: ids `<me>-<n>`) as the file sees them are each sent with `suggest(s)` 400 ms after its last change, with its `id` once known; the answer is its id (a new one when the app writes an edited suggestion as a new record: the old one is then no longer taken from the items). One request at a time for each: typing on while a new one's id is awaited is sent after the answer, with the id. A suggestion typed away is withdrawn (`withdraw(id)`); one gone from the text by a change not the user's (the file read again) is not, and is put back from the app's items. The app's items of the user's that are open and in place are put into the text where they are not as the editor holds them; one being typed into is kept as typed. What has not gone out when the editor closes is sent then.
- Undo and redo are the editor's own in both modes: the marks are set back with the text.
- The mode indicator, the review panel, replies and decisions are the app's.

```ts
import { review, setReview, setReviewMode, reviewMode, accept, scrollToItem, itemsAt, fileText, toFile, toEditor } from "papers-write/editor";
```

- `review(handlers: ReviewHandlers): Extension`: the review of an editor (it can sit in a Compartment). `ReviewHandlers` is `{ me, suggest(s: Suggested): Promise<string>, withdraw(id): Promise<void>, select?(id) }`; `Suggested` is `{ id?, from, to, insert }`.
- `setReview(view, items: ReviewItem[])`: the app's items on the file's current text; they replace those drawn (the user's put into the text, the others' placed on it).
- `setReviewMode(view, "edit" | "suggest")`, `reviewMode(state)`.
- `accept(view, item)`: a suggestion's `replacement` put at `at` (where it is now in the editor) as an ordinary edit, `userEvent` `"review.accept"`, in either mode (one of the user's: its struck text taken out, its inserted text the file's); it is not drawn until the app gives the items again. Writing the decision is the app's.
- `scrollToItem(view, id)`: scrolled to and its range selected (false if not drawn). `itemsAt(state, pos)`: the items drawn whose range holds `pos`, where they are now (a suggestion of the user's not yet answered has an empty `id`).
- `fileText(state)`, `toFile(state, pos)`, `toEditor(state, pos, side)`: the file's text and positions, of the editor's with the user's suggestions held in it.

`setEditorFont(font, size)` sets `--editor-font` and `--editor-size` on the page; call it when the settings change. The types of the references (`Item`, `Hit`, `Found` ...) are in `types.ts`; the app's Rust mirrors them.

## CSS variables

The editor and the components use these, set by the app's theme (light and dark); Papers Review's `src/lib/theme.css` has values to start from:

| variable | used for | Papers Review: light / dark |
|---|---|---|
| `--bg` | the reference list's background | `#f6f6f8` / `#262628` |
| `--fg` | text | `#1d1d1f` / `#f2f2f4` |
| `--muted` | markup, placeholder, line numbers, secondary text | `#6e6e73` / `#9a9aa0` |
| `--border` | the outline of the lists | `rgba(0,0,0,.14)` / `rgba(255,255,255,.16)` |
| `--line` | thin separators | `rgba(0,0,0,.08)` / `rgba(255,255,255,.08)` |
| `--accent` | cursor, links | `#2f6fde` / `#3a78e6` |
| `--selection` | selected text, the marked row of a list | `rgba(47,111,222,.16)` / `rgba(58,120,230,.35)` |
| `--chip` | fields and small buttons | `rgba(0,0,0,.05)` / `rgba(255,255,255,.07)` |
| `--error` | an error shown, the underline of a reference to a label not defined | `#c4321f` / `#ff7a66` |
| `--warning` | the underline of a citation key not found (default `#d98e04`) | |
| `--md-heading` | Markdown headings | `#2f6fde` / `#7ea6f5` |
| `--md-quote` | Markdown quotes | `#5f5f66` / `#b4b4bc` |
| `--md-meta` | the keys of the YAML front matter | `--md-heading` |
| `--md-math` | the LaTeX commands, in math and in the text, and the names of environments | `--accent` |
| `--md-math-number` | the numbers in math | `--md-quote`, else `--muted` |
| `--md-cite` | the keys of citations (`[@key]`, `@key`, `\cite{key}`) | `--accent` |
| `--md-ref` | cross-references (`@fig:x`, `\ref{x}`) and labels (`{#fig:x}`, `\label{x}`) | `--md-cite` |
| `--md-quote-style` | the style of Markdown quotes | `italic` |
| `--paper-bg`, `--paper-fg`, `--paper-muted`, `--paper-rule`, `--paper-code`, `--paper-link` | Live Preview's page in a Markdown text: its background, text, muted text, quote bar, code shade, links (the app's `src/lib/paper.css`, which its preview takes too) | the editor's own colours |
| `--paper-font`, `--paper-size`, `--paper-line` | Live Preview's font, size and line height | `--editor-font`, `--editor-size`, `1.6` |
| `--paper-ins`, `--paper-del` | Live Preview's suggestions, inserted and deleted | the author's colour |
| `--paper-h1`, `--paper-h2`, `--paper-h3` | Live Preview's headings' sizes | `1.6em`, `1.3em`, `1.1em` |
| `--review-1` … `--review-6` | the colours of the reviewers (suggestions, comments) | `#c2410c`, `#7c3aed`, `#0f766e`, `#be185d`, `#1d4ed8`, `#4d7c0f` |
| `--editor-font`, `--editor-size` | the font and size of the Markdown (with a default); set by `setEditorFont` | |
