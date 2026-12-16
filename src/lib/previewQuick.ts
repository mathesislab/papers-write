// The paragraph being typed, shown in the preview at each letter. The whole text is made again by pandoc only at a
// pause (half a second for a paper with its bibliography); the block the cursor is in is made on its own at once
// (`preview_blocks`: some 15 ms), without what needs the whole text: the citations and the numbers of the
// references, of the notes. Those are taken from the block the last whole run made, by comparing three renderings:
//   `was`    the block as the whole run made it (what the preview shows),
//   `alone`  the same text made on its own,
//   `now`    the text as it is typed, made on its own.
// Wherever `alone` differs from `was` (a citation as typed against the citation as printed), the same piece found
// in `now` is given what `was` has there. What is new in `now` (a citation just typed) stays as made on its own
// until the next whole run.

/** The blocks shown at each letter: prose. A heading, a figure, a table, an equation have a number or a layout the
 *  whole run gives, and wait for it. */
const QUICK = new Set(["P", "UL", "OL", "BLOCKQUOTE"]);

// the blocks are of the preview's frame, whose `Element` is not this page's: told by their type, not `instanceof`
const isElement = (n: Node): n is Element => n.nodeType === 1;
const keyOf = (n: Node) => (isElement(n) ? n.outerHTML : `#text:${n.textContent}`);

/** Same element but for its children: its name and attributes. */
function sameShell(a: Node, b: Node): boolean {
  if (!isElement(a) || !isElement(b)) return false;
  if (a.tagName !== b.tagName || a.attributes.length !== b.attributes.length) return false;
  return [...a.attributes].every((at) => b.getAttribute(at.name) === at.value);
}

/** What `was` has in place of each piece of `alone` that differs from it, by the piece (`keyOf`), in their order. */
function differences(alone: Node, was: Node, found: Map<string, Node[]>) {
  if (alone.isEqualNode(was)) return;
  const [a, w] = [[...alone.childNodes], [...was.childNodes]];
  if (!sameShell(alone, was) || !a.length || !w.length) {
    const key = keyOf(alone);
    found.set(key, [...(found.get(key) ?? []), was]);
    return;
  }
  // the children that are the same at both ends are left; those between are paired when as many
  let [start, end] = [0, 0];
  while (start < a.length && start < w.length && a[start].isEqualNode(w[start])) start++;
  while (end < a.length - start && end < w.length - start && a[a.length - 1 - end].isEqualNode(w[w.length - 1 - end])) end++;
  if (a.length !== w.length) {
    // not as many: paired from the start while they have the same shell or are both text, the rest left
    for (let i = start; i < Math.min(a.length, w.length) - end; i++) {
      if (!(sameShell(a[i], w[i]) || (a[i].nodeType === 3 && w[i].nodeType === 3))) return;
      differences(a[i], w[i], found);
    }
    return;
  }
  for (let i = start; i < a.length - end; i++) differences(a[i], w[i], found);
}

/** `now` with each piece `found` knows given what was in its place. */
function give(now: Node, found: Map<string, Node[]>) {
  for (const child of [...now.childNodes]) {
    const was = found.get(keyOf(child))?.shift();
    if (was) child.replaceWith(was.cloneNode(true));
    else give(child, found);
  }
}

const words = (e: Element) => new Set((e.textContent ?? "").toLowerCase().match(/[\p{L}\p{N}]{3,}/gu) ?? []);

/** The one block of `html`, in the document `doc`; null when it is not one block. */
function blockOf(doc: Document, html: string): Element | null {
  const t = doc.createElement("template");
  t.innerHTML = html.trim();
  const all = [...t.content.childNodes].filter((n) => n.nodeType !== 3 || n.textContent?.trim());
  return all.length === 1 && isElement(all[0]) ? all[0] : null;
}

/** The block to show for the text as typed: `now` with what the whole run made of the same pieces (`was` against
 *  `alone`). Null when it is not to be shown before the next whole run: not prose, not one block, or `was` is not
 *  the block `alone` is of (the blocks of the text and of the preview counted differently). */
export function quickBlock(doc: Document, was: string, alone: string, now: string): Element | null {
  const made = quickBlockOr(doc, was, alone, now);
  return typeof made === "string" ? null : made;
}

/** `quickBlock`, or why there is none. */
export function quickBlockOr(doc: Document, was: string, alone: string, now: string): Element | string {
  const [w, a, n] = [blockOf(doc, was), blockOf(doc, alone), blockOf(doc, now)];
  if (!w || !a || !n) return `not one block: ${!w ? "as shown" : !a ? "as it was, alone" : "as typed"}`;
  if (!QUICK.has(w.tagName)) return `not prose: ${w.tagName}`;
  if (a.tagName !== w.tagName || n.tagName !== w.tagName) return `another kind of block: ${w.tagName} shown, ${a.tagName} alone, ${n.tagName} typed`;
  // the same block: most words of the one made alone are in the one shown
  const [wa, ww] = [words(a), words(w)];
  let shared = 0;
  for (const word of wa) if (ww.has(word)) shared++;
  if (wa.size && shared < wa.size * 0.6) return `another block: ${shared} of ${wa.size} words shared`;
  const found = new Map<string, Node[]>();
  differences(a, w, found);
  // the block's own shell as the whole run made it (its id, its classes)
  if (!sameShell(n, w) && sameShell(a, n)) {
    for (const at of [...n.attributes]) n.removeAttribute(at.name);
    for (const at of [...w.attributes]) n.setAttribute(at.name, at.value);
  }
  give(n, found);
  return n;
}
