// DOM positions ↔ engine positions inside a text body (`.tx`). A position is
// a paragraph index and an offset in UTF-16 units, where a line break, a
// field or another item counts as one and bullets and prompts as nothing
// (engine/src/text.rs). JavaScript string offsets are UTF-16 units too.

import type { Pos } from './types';

/** How many units a paragraph child counts for. */
function units(n: Node): number {
  if (!(n instanceof HTMLElement)) return 0;
  const k = n.dataset.k;
  if (k === 'r') return n.textContent?.length ?? 0;
  return k ? 1 : 0;
}

function paras(tx: Element): HTMLElement[] {
  return Array.from(tx.children).filter((c): c is HTMLElement => c instanceof HTMLElement && c.classList.contains('para'));
}

export function paraLength(p: Element): number {
  let n = 0;
  for (const c of Array.from(p.childNodes)) n += units(c);
  return n;
}

/** The engine position of a DOM point inside `tx`, or null if it isn't in it. */
export function posFromDom(tx: Element, node: Node, offset: number): Pos | null {
  if (!tx.contains(node)) return null;
  const ps = paras(tx);
  if (!ps.length) return { p: 0, o: 0 };
  if (node === tx) {
    if (offset >= ps.length) return { p: ps.length - 1, o: paraLength(ps[ps.length - 1]) };
    return { p: offset, o: 0 };
  }
  const el = node instanceof Element ? node : node.parentElement;
  const para = el?.closest('.para');
  if (!para || !tx.contains(para)) return null;
  const p = Number((para as HTMLElement).dataset.p) || 0;
  const kids = Array.from(para.childNodes);
  if (node === para) {
    let o = 0;
    for (const c of kids.slice(0, offset)) o += units(c);
    return { p, o };
  }
  let o = 0;
  for (const c of kids) {
    if (c === node || c.contains(node)) {
      if (!(c instanceof HTMLElement) || !c.dataset.k) return { p, o };
      if (c.dataset.k === 'r') {
        // Offset within the run's text node (or the span itself: 0 or the end).
        o += node.nodeType === Node.TEXT_NODE ? Math.min(offset, node.textContent?.length ?? 0) : offset > 0 ? units(c) : 0;
      } else {
        o += offset > 0 ? 1 : 0;
      }
      return { p, o };
    }
    o += units(c);
  }
  return { p, o };
}

/** The DOM point for an engine position (clamped to the text). */
export function domFromPos(tx: Element, pos: Pos): [Node, number] {
  const ps = paras(tx);
  const para = ps[Math.min(Math.max(pos.p, 0), ps.length - 1)];
  if (!para) return [tx, 0];
  const kids = Array.from(para.childNodes);
  let acc = 0;
  let lastItem = -1;
  for (let i = 0; i < kids.length; i++) {
    const c = kids[i];
    if (!(c instanceof HTMLElement) || !c.dataset.k) continue;
    lastItem = i;
    const n = units(c);
    if (c.dataset.k === 'r') {
      if (pos.o <= acc + n) {
        const t = c.firstChild;
        return t ? [t, pos.o - acc] : [c, 0];
      }
    } else if (pos.o <= acc) {
      return [para, i];
    }
    acc += n;
  }
  // After the last item (an empty paragraph: before its prompt and end mark).
  return [para, lastItem + 1];
}

/** The text of paragraph `p` as the engine counts it (breaks and fields as one unit). */
export function paraText(tx: Element, p: number): string {
  const para = paras(tx)[p];
  if (!para) return '';
  let s = '';
  for (const c of Array.from(para.childNodes)) {
    if (!(c instanceof HTMLElement) || !c.dataset.k) continue;
    s += c.dataset.k === 'r' ? c.textContent ?? '' : c.dataset.k === 'br' ? '\n' : '￼';
  }
  return s;
}

/** The start of the word before offset `o` (for Option/Ctrl+Backspace). */
export function wordBefore(text: string, o: number): number {
  let i = o;
  while (i > 0 && /\s/.test(text[i - 1])) i--;
  while (i > 0 && !/\s/.test(text[i - 1])) i--;
  return i;
}

export function wordAfter(text: string, o: number): number {
  let i = o;
  while (i < text.length && /\s/.test(text[i])) i++;
  while (i < text.length && !/\s/.test(text[i])) i++;
  return i;
}

/** The number of paragraphs in a text body and their lengths, for moving across them. */
export function lengths(tx: Element): number[] {
  return paras(tx).map(paraLength);
}
