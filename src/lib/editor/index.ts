// The public API of the editor: what an app imports as `papers-write/editor`.

export {
  COLUMN_WIDTH_EVENT,
  PREFS,
  TEXT_WIDTH,
  inCode,
  literalIn,
  insertSymbol,
  makeEditor,
  prefsFrom,
  replaceText,
  selectedWords,
  setEditorFont,
  setPrefs,
  setRules,
  setSpelling,
  showSection,
  wordCount,
  wordsOf,
  type EditorPrefs,
  type EditorSettings,
  type Options,
} from "./editor";
export * from "./lang/index.ts";
export { difference } from "./difference";
export { keepPlace, rendered, setRendered, type Rendered, type RenderedBlock } from "./rendered";
export { citation, familyName, fullReference, initials, latex as latexCite, pandoc, splitName } from "./refs";
export { languageOf, notProse, proseRanges, spelling } from "./spelling";
export { currentHeading, headingTitle, outline, type Heading } from "./outline";
export { sections, type Section } from "./sections";
export { DEFAULTS, LATEX, find as findSymbols, latex, merged, typed, type Entry, type Rule } from "./symbols";
export { completionSource } from "./completion";
export { find, findBar, finding, replaceEverywhere, type FindBar, type FindCommand, type ProjectQuery } from "./find";
export { format, formatSpec, type Format } from "./format";
export { insertQuote, quoteSpec } from "./quote";
export { citationKeys, diagnostics, labelProblems, recheck, type Problem } from "./diagnostics";
export { environmentTex, hover, isTex, labelTarget, targetAt, type Target } from "./hover";
export { contextAt, labelsOf, literalAt, nameOptions, refOptions, texContextAt, texLabelsOf, type Context, type Literal } from "./context";
export { MATH_NAMES, TEXT_NAMES, TEX_NAMES, type LatexName } from "./lang/latex-names.ts";
export type { CitationOption, Completion, Diagnostics, EditorFont, Found, Hit, HoverSources, Indent, Item, Span, Spelling, YearCount } from "./types";
export { acceptMark, commentOn, parseCritic, rejectMark, resolveAll, type Mark, type MarkKind } from "./review/critic";
export { criticMarks, criticReview } from "./review/criticMode";
export { accept, fileText, itemsAt, review, reviewColour, REVIEW_COLOURS, setColours, reviewMode, reviewView, scrollToItem, setReview, setReviewMode, setReviewView, toEditor, toFile } from "./review/review";
export type {
  ReviewDecision,
  ReviewAction,
  ReviewHandlers,
  ReviewItem,
  ReviewKind,
  ReviewMode,
  ReviewView,
  ReviewRecord,
  ReviewState,
  ReviewStatus,
  Suggested,
} from "./review/types";
export { default as FileEditor } from "./FileEditor.svelte";
export type { FileRead, Status } from "./FileEditor.svelte";
export { default as Outline } from "./Outline.svelte";
export { default as RefList } from "./RefList.svelte";
export { default as SymbolList } from "./SymbolList.svelte";
export { OPEN_FOLDER, REVEAL, keys, mac, trashKey } from "./platform";
