// The editor: slide sorter, slide canvas (select, move, resize, edit text),
// ribbon, notes, present mode, undo, open and save. Every change is an
// engine command (engine/src/cmd.rs); the engine returns operations with
// their undo, and the editor redraws from the engine's view.

import './style.css';
import { domFromPos, lengths, paraText, posFromDom, wordAfter, wordBefore } from './caret';
import { HANDLES, move, resize, dropIndex, type Box, type Handle } from './drag';
import { embedded, startEmbed, type Embed } from './embed';
import { Engine, EngineError } from './engine';
import { preset } from './geometry';
import { History } from './history';
import { present } from './present';
import { slide as renderSlide, type RenderCtx } from './render';
import { EMU, IMAGE_MIME } from './safe';
import * as store from './store';
import { Sync } from './sync';
import type { Peer } from './protocol';
import type { Op, Pos, Sel, Shape, SlideData, View } from './types';

const PPTX_TYPE = 'application/vnd.openxmlformats-officedocument.presentationml.presentation';
const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

const isEmbedded = embedded(location.search);
let embed: Embed | null = null;
let engine: Engine;
let docName = 'Presentation.pptx';
let readOnly = false;
const history = new History();

// The engine's view, merged across incremental updates.
let rev = 0;
let order: { id: string; rev: number }[] = [];
let size: [number, number] = [12192000, 6858000];
let layouts: View['layouts'] = [];
const data = new Map<string, SlideData>();

// What's selected: the slide, shapes on it, and the text being edited.
let cur = '';
let sel: number[] = [];
let edit: { i: number; cell?: [number, number]; caret?: Pos; anchor?: Pos } | null = null;

// ---- Pictures ---------------------------------------------------------------------------------

const urls = new Map<string, string | null>();
function imageUrl(key: string): string | null {
  if (urls.has(key)) return urls.get(key)!;
  const img = engine.image(key);
  const u = img && IMAGE_MIME.has(img.mime) ? URL.createObjectURL(new Blob([img.bytes as BlobPart], { type: img.mime })) : null;
  urls.set(key, u);
  return u;
}
function clearImages() {
  for (const u of urls.values()) if (u) URL.revokeObjectURL(u);
  urls.clear();
}
const editCtx: RenderCtx = { url: imageUrl, edit: true };
const showCtx: RenderCtx = { url: imageUrl, edit: false };

// ---- Status -----------------------------------------------------------------------------------

let statusTimer = 0;
function status(msg: string, error = false) {
  const s = $('status');
  s.textContent = msg;
  s.classList.toggle('error', error);
  clearTimeout(statusTimer);
  if (msg) statusTimer = window.setTimeout(() => (s.textContent = ''), error ? 8000 : 3000);
}
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

// ---- The view ---------------------------------------------------------------------------------

function refresh(all = false) {
  const v = engine.view(all ? 0 : rev);
  if (all) data.clear();
  rev = v.rev;
  order = v.slides;
  size = v.size;
  layouts = v.layouts;
  for (const [id, d] of Object.entries(v.data)) data.set(id, d);
  for (const id of [...data.keys()]) if (!order.some((s) => s.id === id)) data.delete(id);
  if (!order.some((s) => s.id === cur)) cur = order[0]?.id ?? '';
}

const slideW = () => size[0] / EMU;
const slideH = () => size[1] / EMU;
const curData = () => data.get(cur);
const shapeAt = (i: number): Shape | undefined => curData()?.shapes.find((s) => s.i === i);
const boxOf = (s: Shape | undefined): Box | null => (s && s.x !== undefined && s.w !== undefined ? { x: s.x, y: s.y ?? 0, w: s.w, h: s.h ?? 0 } : null);
let scale = 1;

const holder = $('holder');
const overlay = $('overlay');
const stage = $('stage');

function draw() {
  drawSlide();
  drawThumbs();
  drawNotes();
  updateChrome();
}

function drawSlide() {
  const d = curData();
  holder.replaceChildren();
  if (!d) return;
  const r = stage.getBoundingClientRect();
  scale = Math.max(0.05, Math.min((r.width - 48) / slideW(), (r.height - 48) / slideH()));
  const s = renderSlide(d, size, editCtx);
  s.style.transform = `scale(${scale})`;
  holder.style.width = overlay.style.width = `${slideW() * scale}px`;
  holder.style.height = overlay.style.height = `${slideH() * scale}px`;
  holder.append(s);
  if (edit) startEditing();
  drawSelection();
}

function drawSelection() {
  overlay.replaceChildren();
  for (const i of sel) {
    const b = boxOf(shapeAt(i));
    if (!b) continue;
    const box = document.createElement('div');
    box.className = 'selbox';
    box.dataset.i = String(i);
    place(box, b);
    const rot = shapeAt(i)?.rot;
    if (rot) box.style.transform = `rotate(${rot}deg)`;
    if (sel.length === 1 && !edit && !readOnly) {
      for (const h of HANDLES) {
        const k = document.createElement('div');
        k.className = `handle h-${h}`;
        k.dataset.h = h;
        box.append(k);
      }
    }
    overlay.append(box);
  }
  // Others' selections on this slide, outlined in their colours.
  peers.forEach((p, n) => {
    if (!p.sel || p.sel.s !== cur) return;
    for (const i of p.sel.i) {
      const b = boxOf(shapeAt(i));
      if (!b) continue;
      const box = document.createElement('div');
      box.className = 'peer';
      box.style.setProperty('--peer', peerColour(n));
      box.dataset.name = p.name || 'Guest';
      place(box, b);
      overlay.append(box);
    }
  });
  if (sync && (lastSent?.s !== cur || lastSent.i.join() !== sel.join())) {
    lastSent = { s: cur, i: [...sel] };
    sync.select(lastSent);
  }
}

function place(e: HTMLElement, b: Box) {
  e.style.left = `${(b.x / EMU) * scale}px`;
  e.style.top = `${(b.y / EMU) * scale}px`;
  e.style.width = `${Math.max((b.w / EMU) * scale, 1)}px`;
  e.style.height = `${Math.max((b.h / EMU) * scale, 1)}px`;
}

// ---- Slide sorter -----------------------------------------------------------------------------

const thumbs = $<HTMLOListElement>('thumbs');
const thumbCache = new Map<string, { key: string; el: HTMLLIElement }>();
const THUMB_W = 168;

function drawThumbs() {
  const keep = new Set<string>();
  const items: HTMLLIElement[] = [];
  order.forEach((s, n) => {
    const d = data.get(s.id);
    if (!d) return;
    const key = `${s.rev}:${size[0]}:${size[1]}`;
    let c = thumbCache.get(s.id);
    if (!c || c.key !== key) {
      const li = document.createElement('li');
      li.className = 'thumb';
      li.draggable = !readOnly;
      li.dataset.id = s.id;
      const num = document.createElement('span');
      num.className = 'num';
      const mini = document.createElement('div');
      mini.className = 'mini';
      const k = THUMB_W / slideW();
      mini.style.width = `${THUMB_W}px`;
      mini.style.height = `${slideH() * k}px`;
      const el = renderSlide(d, size, showCtx);
      el.style.transform = `scale(${k})`;
      mini.append(el);
      li.append(num, mini);
      c = { key, el: li };
      thumbCache.set(s.id, c);
    }
    c.el.querySelector('.num')!.textContent = String(n + 1);
    c.el.classList.toggle('current', s.id === cur);
    c.el.classList.toggle('hidden-slide', d.hidden);
    const here = peers.filter((p) => p.sel?.s === s.id);
    if (here.length) {
      c.el.dataset.peers = here.map((p) => p.name || 'Guest').join(', ');
      c.el.style.setProperty('--peer', peerColour(peers.indexOf(here[0])));
    } else {
      delete c.el.dataset.peers;
    }
    keep.add(s.id);
    items.push(c.el);
  });
  for (const id of [...thumbCache.keys()]) if (!keep.has(id)) thumbCache.delete(id);
  thumbs.replaceChildren(...items);
  thumbs.querySelector('.current')?.scrollIntoView({ block: 'nearest' });
}

thumbs.addEventListener('click', (e) => {
  const li = (e.target as HTMLElement).closest<HTMLLIElement>('.thumb');
  if (li?.dataset.id) goTo(li.dataset.id);
});

let dragSlide: string | null = null;
thumbs.addEventListener('dragstart', (e) => {
  const li = (e.target as HTMLElement).closest<HTMLLIElement>('.thumb');
  if (!li || readOnly) return;
  dragSlide = li.dataset.id ?? null;
  e.dataTransfer?.setData('text/plain', '');
  li.classList.add('dragging');
});
thumbs.addEventListener('dragover', (e) => {
  if (!dragSlide) return;
  e.preventDefault();
  const at = dropAt(e.clientY);
  thumbs.querySelectorAll('.drop-before').forEach((x) => x.classList.remove('drop-before'));
  const lis = [...thumbs.children] as HTMLElement[];
  (lis[at.raw] ?? thumbs).classList.add(at.raw < lis.length ? 'drop-before' : 'drop-end');
});
thumbs.addEventListener('drop', (e) => {
  if (!dragSlide) return;
  e.preventDefault();
  const id = dragSlide;
  const to = dropAt(e.clientY).to;
  endDrag();
  run({ cmd: 'move_slide', s: id, to });
});
thumbs.addEventListener('dragend', endDrag);
function endDrag() {
  dragSlide = null;
  thumbs.querySelectorAll('.drop-before, .dragging').forEach((x) => x.classList.remove('drop-before', 'dragging'));
  thumbs.classList.remove('drop-end');
}
function dropAt(y: number) {
  const lis = [...thumbs.children] as HTMLElement[];
  const rects = lis.map((l) => l.getBoundingClientRect());
  const from = order.findIndex((s) => s.id === dragSlide);
  let raw = 0;
  while (raw < rects.length && y > rects[raw].top + rects[raw].height / 2) raw++;
  return { raw, to: dropIndex(rects.map((r) => r.top), rects.map((r) => r.height), y, from) };
}

function goTo(id: string) {
  if (id === cur) return;
  flushNotes();
  history.seal();
  cur = id;
  sel = [];
  edit = null;
  draw();
}

function step(n: number) {
  const i = order.findIndex((s) => s.id === cur);
  const next = order[Math.min(Math.max(i + n, 0), order.length - 1)];
  if (next) goTo(next.id);
}

// ---- Commands and undo -------------------------------------------------------------------------

function current(): Sel {
  return { s: cur, i: [...sel], cell: edit?.cell, caret: edit ? textSel()?.focus ?? edit.caret : undefined };
}

/** Run an engine command, record its undo, and move the selection where it says. */
function run(cmd: Record<string, unknown>, key: string | null = null): boolean {
  if (readOnly) {
    status('This presentation is read-only.', true);
    return false;
  }
  const before = current();
  let done;
  try {
    done = engine.command(cmd);
  } catch (e) {
    status(message(e), true);
    return false;
  }
  if (!done.ops.length) return true;
  history.push(done.undo, before, done.sel ?? before, key);
  void sync?.sent(done.ops);
  refresh();
  if (done.sel) applySel(done.sel, !!edit && done.sel.caret !== undefined);
  changed();
  return true;
}

function applySel(s: Sel, keepEditing: boolean) {
  if (s.s && data.has(s.s)) cur = s.s;
  sel = s.i ?? [];
  if (keepEditing && s.caret && sel.length === 1) edit = { i: sel[0], cell: s.cell, caret: s.caret };
  else if (!keepEditing) edit = null;
}

function undoRedo(redo: boolean) {
  flushNotes();
  const apply = (ops: Op[]) => {
    const back = engine.apply(ops);
    void sync?.sent(ops);
    return back;
  };
  let s: Sel | null | undefined;
  try {
    s = redo ? history.redo(apply) : history.undo(apply);
  } catch (e) {
    return status(message(e), true);
  }
  if (s === undefined) return;
  const wasEditing = !!edit;
  refresh();
  if (s) applySel(s, wasEditing && s.caret !== undefined);
  else edit = null;
  changed();
}

function changed() {
  draw();
  embed?.dirty(history.dirty());
  if (!isEmbedded && history.dirty()) persistSoon();
}

function updateChrome() {
  $<HTMLButtonElement>('undo').disabled = !history.canUndo();
  $<HTMLButtonElement>('redo').disabled = !history.canRedo();
  $('docname').textContent = `${docName}${history.dirty() ? ' •' : ''}`;
  const i = order.findIndex((s) => s.id === cur);
  $('stats').textContent = `Slide ${i + 1} of ${order.length}`;
  $<HTMLButtonElement>('delslide').disabled = order.length < 2;
  reflectFormatting();
}

// ---- Selecting, moving and resizing ------------------------------------------------------------

type Drag = { kind: 'move' | 'resize'; handle?: Handle; x0: number; y0: number; boxes: Map<number, Box>; moved: boolean; keep: boolean; toggle?: number };
let drag: Drag | null = null;

holder.addEventListener('pointerdown', (e) => {
  if (e.button !== 0) return;
  const t = e.target as HTMLElement;
  if (edit && editingTx()?.contains(t)) return;
  const el = t.closest<HTMLElement>('.slide > .shape[data-i]');
  if (edit) stopEditing();
  if (!el) {
    sel = [];
    drawSelection();
    reflectFormatting();
    return;
  }
  const i = Number(el.dataset.i);
  let toggle: number | undefined;
  if (e.shiftKey || e.metaKey) {
    if (sel.includes(i)) toggle = i;
    else sel = [...sel, i];
  } else if (!sel.includes(i)) sel = [i];
  drawSelection();
  reflectFormatting();
  startDrag(e, 'move', undefined, toggle);
});

overlay.addEventListener('pointerdown', (e) => {
  const h = (e.target as HTMLElement).dataset.h as Handle | undefined;
  if (!h || e.button !== 0) return;
  e.stopPropagation();
  startDrag(e, 'resize', h);
});

function startDrag(e: PointerEvent, kind: Drag['kind'], handle?: Handle, toggle?: number) {
  if (readOnly) return;
  const boxes = new Map<number, Box>();
  for (const i of sel) {
    const b = boxOf(shapeAt(i));
    if (b) boxes.set(i, b);
  }
  drag = { kind, handle, x0: e.clientX, y0: e.clientY, boxes, moved: false, keep: false, toggle };
  (e.target as HTMLElement).setPointerCapture?.(e.pointerId);
}

window.addEventListener('pointermove', (e) => {
  if (!drag) return;
  const dx = ((e.clientX - drag.x0) / scale) * EMU;
  const dy = ((e.clientY - drag.y0) / scale) * EMU;
  if (!drag.moved && Math.hypot(e.clientX - drag.x0, e.clientY - drag.y0) < 3) return;
  drag.moved = true;
  for (const [i, b] of drag.boxes) {
    const nb = drag.kind === 'move' ? move(b, dx, dy) : resize(b, drag.handle!, dx, dy, e.shiftKey, 12700);
    // Preview: move the shape's element and its selection box.
    const el = holder.querySelector<HTMLElement>(`.slide > .shape[data-i="${i}"]`);
    if (el) {
      if (el.classList.contains('wrap') || drag.kind === 'move') el.style.translate = `${(nb.x - b.x) / EMU}px ${(nb.y - b.y) / EMU}px`;
      if (drag.kind === 'resize' && !el.classList.contains('wrap')) {
        el.style.translate = '';
        el.style.left = `${nb.x / EMU}px`;
        el.style.top = `${nb.y / EMU}px`;
        el.style.width = `${nb.w / EMU}px`;
        el.style.height = `${nb.h / EMU}px`;
      }
    }
    const box = overlay.querySelector<HTMLElement>(`.selbox[data-i="${i}"]`);
    if (box) place(box, nb);
  }
});

window.addEventListener('pointerup', (e) => {
  const d = drag;
  drag = null;
  if (!d) return;
  if (!d.moved) {
    if (d.toggle !== undefined) {
      sel = sel.filter((x) => x !== d.toggle);
      drawSelection();
    }
    return;
  }
  const dx = ((e.clientX - d.x0) / scale) * EMU;
  const dy = ((e.clientY - d.y0) / scale) * EMU;
  const items = [...d.boxes].map(([i, b]) => ({ i, ...(d.kind === 'move' ? move(b, dx, dy) : resize(b, d.handle!, dx, dy, e.shiftKey, 12700)) }));
  if (!items.length || !run({ cmd: 'xfrm', s: cur, items })) draw();
});

holder.addEventListener('dblclick', (e) => {
  const t = e.target as HTMLElement;
  const el = t.closest<HTMLElement>('.slide > .shape[data-i]');
  if (!el || readOnly) return;
  const i = Number(el.dataset.i);
  const sh = shapeAt(i);
  if (!sh) return;
  let cell: [number, number] | undefined;
  if (sh.kind === 'tbl') {
    const td = t.closest<HTMLElement>('td');
    if (!td) return;
    cell = [Number(td.dataset.r), Number(td.dataset.c)];
  } else if (sh.kind !== 'sp') return;
  const caret = pointToPos(e.clientX, e.clientY, el, cell);
  sel = [i];
  edit = { i, cell, caret: caret ?? undefined };
  if (!sh.text && !cell) {
    // A shape without text gets a text body on its first typing.
    edit.caret = { p: 0, o: 0 };
  }
  drawSlide();
});

function pointToPos(x: number, y: number, shapeEl: HTMLElement, cell?: [number, number]): Pos | null {
  const tx = cell ? shapeEl.querySelector(`.tx[data-cell="${cell[0]},${cell[1]}"]`) : shapeEl.querySelector('.tx');
  if (!tx) return null;
  const doc = document as Document & { caretPositionFromPoint?(x: number, y: number): { offsetNode: Node; offset: number } | null };
  const cp = doc.caretPositionFromPoint?.(x, y);
  if (cp) return posFromDom(tx, cp.offsetNode, cp.offset);
  const r = document.caretRangeFromPoint?.(x, y);
  return r ? posFromDom(tx, r.startContainer, r.startOffset) : null;
}

// ---- Editing text ----------------------------------------------------------------------------------

function editingTx(): HTMLElement | null {
  if (!edit) return null;
  const el = holder.querySelector<HTMLElement>(`.slide > .shape[data-i="${edit.i}"]`);
  if (!el) return null;
  return edit.cell ? el.querySelector<HTMLElement>(`.tx[data-cell="${edit.cell[0]},${edit.cell[1]}"]`) : el.querySelector<HTMLElement>('.tx');
}

/** Make the edited shape's text editable and put the caret back. */
function startEditing() {
  if (!edit) return;
  let tx = editingTx();
  const el = holder.querySelector<HTMLElement>(`.slide > .shape[data-i="${edit.i}"]`);
  if (!tx && el && !edit.cell) {
    // No text body yet: an empty editing surface; the first keystroke adds one.
    tx = document.createElement('div');
    tx.className = 'tx';
    tx.style.justifyContent = 'center';
    const p = document.createElement('div');
    p.className = 'para';
    p.dataset.p = '0';
    p.style.textAlign = 'center';
    p.append(document.createElement('br'));
    tx.append(p);
    el.append(tx);
  }
  if (!tx || !el) {
    edit = null;
    return;
  }
  el.classList.add('editing');
  el.querySelectorAll('.prompt').forEach((p) => p.remove());
  tx.contentEditable = 'true';
  tx.spellcheck = true;
  tx.focus({ preventScroll: true });
  const caret = edit.caret ?? (() => {
    const ls = lengths(tx);
    return { p: Math.max(ls.length - 1, 0), o: ls[ls.length - 1] ?? 0 };
  })();
  const s = window.getSelection();
  if (s) {
    const [n, o] = domFromPos(tx, caret);
    const [an, ao] = edit.anchor ? domFromPos(tx, edit.anchor) : [n, o];
    s.setBaseAndExtent(an, ao, n, o);
  }
  edit.anchor = undefined;
}

function stopEditing() {
  edit = null;
  history.seal();
  drawSlide();
  reflectFormatting();
}

/** The text selection in engine positions. */
function textSel(): { anchor: Pos; focus: Pos; from: Pos; to: Pos } | null {
  const tx = editingTx();
  const s = window.getSelection();
  if (!tx || !s || !s.anchorNode || !s.focusNode) return null;
  const anchor = posFromDom(tx, s.anchorNode, s.anchorOffset);
  const focus = posFromDom(tx, s.focusNode, s.focusOffset);
  if (!anchor || !focus) return null;
  const before = anchor.p < focus.p || (anchor.p === focus.p && anchor.o <= focus.o);
  return { anchor, focus, from: before ? anchor : focus, to: before ? focus : anchor };
}

function insertText(text: string, typing: boolean) {
  const r = textSel() ?? (edit?.caret ? { from: edit.caret, to: edit.caret } : null);
  if (!edit || !r) return;
  run({ cmd: 'insert', s: cur, i: edit.i, cell: edit.cell, from: r.from, to: r.to, text }, typing ? `${cur}/${edit.i}/text` : null);
}

function deleteText(dir: -1 | 1, unit: 'char' | 'word' | 'line') {
  const tx = editingTx();
  const r = textSel();
  if (!edit || !tx || !r) return;
  let { from, to } = r;
  if (from.p === to.p && from.o === to.o) {
    const ls = lengths(tx);
    const text = paraText(tx, from.p);
    if (dir < 0) {
      if (from.o === 0) {
        if (from.p === 0) return;
        from = { p: from.p - 1, o: ls[from.p - 1] };
      } else {
        const o = unit === 'word' ? wordBefore(text, from.o) : unit === 'line' ? 0 : from.o - (/[\udc00-\udfff]/.test(text[from.o - 1]) && from.o > 1 ? 2 : 1);
        from = { p: from.p, o };
      }
    } else if (to.o >= ls[to.p]) {
      if (to.p >= ls.length - 1) return;
      to = { p: to.p + 1, o: 0 };
    } else {
      const o = unit === 'word' ? wordAfter(text, to.o) : unit === 'line' ? ls[to.p] : to.o + (/[\ud800-\udbff]/.test(text[to.o]) ? 2 : 1);
      to = { p: to.p, o };
    }
  }
  run({ cmd: 'delete', s: cur, i: edit.i, cell: edit.cell, from, to }, `${cur}/${edit.i}/text`);
}

let composing: { from: Pos; to: Pos } | null = null;

holder.addEventListener('beforeinput', (e) => {
  const tx = editingTx();
  if (!tx || !tx.contains(e.target as Node)) return;
  if (e.isComposing || e.inputType === 'insertCompositionText') return;
  e.preventDefault();
  switch (e.inputType) {
    case 'insertText':
    case 'insertReplacementText':
      return insertText(e.data ?? e.dataTransfer?.getData('text/plain') ?? '', e.inputType === 'insertText');
    case 'insertParagraph':
      return insertText('\n', false);
    case 'insertLineBreak':
      return insertText('\v', false);
    case 'deleteContentBackward':
      return deleteText(-1, 'char');
    case 'deleteContentForward':
      return deleteText(1, 'char');
    case 'deleteWordBackward':
      return deleteText(-1, 'word');
    case 'deleteWordForward':
      return deleteText(1, 'word');
    case 'deleteSoftLineBackward':
    case 'deleteHardLineBackward':
      return deleteText(-1, 'line');
    case 'deleteSoftLineForward':
    case 'deleteHardLineForward':
      return deleteText(1, 'line');
    case 'deleteByCut':
    case 'deleteContent': {
      const r = textSel();
      if (r && edit) run({ cmd: 'delete', s: cur, i: edit.i, cell: edit.cell, from: r.from, to: r.to });
      return;
    }
    case 'formatBold':
      return toggle('b');
    case 'formatItalic':
      return toggle('i');
    case 'formatUnderline':
      return toggle('u');
    case 'historyUndo':
      return undoRedo(false);
    case 'historyRedo':
      return undoRedo(true);
  }
});

holder.addEventListener('compositionstart', () => {
  const r = textSel();
  composing = r ? { from: r.from, to: r.to } : null;
});
holder.addEventListener('compositionend', (e) => {
  const c = composing;
  composing = null;
  if (!c || !edit) return;
  // Throw away what the browser typed into the DOM; the engine types it instead.
  edit.caret = c.from;
  edit.anchor = c.to;
  drawSlide();
  if (e.data) insertText(e.data, true);
});

holder.addEventListener('paste', (e) => {
  if (!editingTx()) return;
  e.preventDefault();
  const t = e.clipboardData?.getData('text/plain');
  if (t) insertText(t.replace(/\r\n?/g, '\n'), false);
});

holder.addEventListener('cut', (e) => {
  const r = textSel();
  if (!edit || !r) return;
  e.preventDefault();
  e.clipboardData?.setData('text/plain', engine.textOf(cur, edit.i, edit.cell, r.from, r.to));
  run({ cmd: 'delete', s: cur, i: edit.i, cell: edit.cell, from: r.from, to: r.to });
});

holder.addEventListener('copy', (e) => {
  const r = textSel();
  if (!edit || !r) return;
  e.preventDefault();
  e.clipboardData?.setData('text/plain', engine.textOf(cur, edit.i, edit.cell, r.from, r.to));
});

holder.addEventListener('drop', (e) => {
  if (editingTx()) e.preventDefault();
});

document.addEventListener('selectionchange', () => {
  if (edit) reflectFormatting();
});

// ---- Ribbon ----------------------------------------------------------------------------------------

/** Apply run formatting: to the selected text when editing, else to the selected shapes' text. */
function format(set: Record<string, unknown>) {
  if (edit) {
    const r = textSel();
    if (!r) return;
    const anchor = r.anchor, focus = r.focus;
    if (run({ cmd: 'format', s: cur, i: edit.i, cell: edit.cell, from: r.from, to: r.to, set })) {
      if (edit) {
        edit.anchor = anchor;
        edit.caret = focus;
        drawSlide();
      }
    }
  } else if (sel.length) {
    run({ cmd: 'format', s: cur, i: sel, set });
  }
}

function para(set: Record<string, unknown>) {
  if (edit) {
    const r = textSel();
    if (!r) return;
    const anchor = r.anchor, focus = r.focus;
    if (run({ cmd: 'para', s: cur, i: edit.i, cell: edit.cell, from: r.from, to: r.to, set }) && edit) {
      edit.anchor = anchor;
      edit.caret = focus;
      drawSlide();
    }
  } else if (sel.length) run({ cmd: 'para', s: cur, i: sel, set });
}

function toggle(flag: string) {
  const on = $(`tools`).querySelector(`[data-flag="${flag}"]`)?.getAttribute('aria-pressed') === 'true';
  format({ [flag]: !on });
}

/** The ribbon shows the formatting at the caret, or of the first selected shape's text. */
function reflectFormatting() {
  let span: Element | null = null;
  const tx = editingTx();
  if (tx) {
    const s = window.getSelection();
    const n = s?.focusNode;
    const el = n instanceof Element ? n : n?.parentElement;
    span = el && tx.contains(el) ? (el.closest('[data-k]') ?? el.closest('.para')?.querySelector('[data-k="r"]') ?? el.closest('.para')) : null;
  } else if (sel.length) {
    span = holder.querySelector(`.slide > .shape[data-i="${sel[0]}"] [data-k="r"]`) ?? holder.querySelector(`.slide > .shape[data-i="${sel[0]}"] .para`);
  }
  const press = (sel: string, on: boolean) => $('tools').querySelector(sel)?.setAttribute('aria-pressed', String(on));
  if (!span) {
    for (const f of ['b', 'i', 'u', 's']) press(`[data-flag="${f}"]`, false);
    for (const a of ['l', 'ctr', 'r', 'just']) press(`[data-algn="${a}"]`, false);
    return;
  }
  const cs = getComputedStyle(span);
  press('[data-flag="b"]', Number(cs.fontWeight) >= 600);
  press('[data-flag="i"]', cs.fontStyle === 'italic');
  press('[data-flag="u"]', cs.textDecorationLine.includes('underline'));
  press('[data-flag="s"]', cs.textDecorationLine.includes('line-through'));
  const pt = Math.round((parseFloat(cs.fontSize) * 72) / 96);
  const sizeSel = $<HTMLSelectElement>('size');
  if (![...sizeSel.options].some((o) => o.value === String(pt) || o.text === String(pt))) {
    sizeSel.value = '';
  } else sizeSel.value = String(pt);
  const fam = /^"([^"]+)"/.exec(cs.fontFamily)?.[1] ?? '';
  const fontSel = $<HTMLSelectElement>('font');
  fontSel.value = [...fontSel.options].some((o) => o.value === fam) ? fam : '';
  const p = span.closest<HTMLElement>('.para');
  const algn = ({ left: 'l', start: 'l', center: 'ctr', right: 'r', justify: 'just' } as Record<string, string>)[p ? getComputedStyle(p).textAlign : 'left'] ?? 'l';
  for (const a of ['l', 'ctr', 'r', 'just']) press(`[data-algn="${a}"]`, a === algn);
}

document.querySelectorAll<HTMLButtonElement>('[data-flag]').forEach((b) => {
  b.addEventListener('mousedown', (e) => e.preventDefault());
  b.addEventListener('click', () => toggle(b.dataset.flag!));
});
document.querySelectorAll<HTMLButtonElement>('[data-algn]').forEach((b) => {
  b.addEventListener('mousedown', (e) => e.preventDefault());
  b.addEventListener('click', () => para({ algn: b.dataset.algn }));
});
// Remember the text selection while a select or colour picker has focus.
let saved: { anchor: Pos; focus: Pos } | null = null;
for (const id of ['font', 'size', 'color']) {
  $(id).addEventListener('pointerdown', () => {
    const r = textSel();
    saved = r ? { anchor: r.anchor, focus: r.focus } : null;
  });
}
function restoreTextSel() {
  if (edit && saved) {
    edit.anchor = saved.anchor;
    edit.caret = saved.focus;
    drawSlide();
  }
  saved = null;
}
$<HTMLSelectElement>('font').addEventListener('change', (e) => {
  const v = (e.target as HTMLSelectElement).value;
  restoreTextSel();
  if (v) format({ font: v });
});
$<HTMLSelectElement>('size').addEventListener('change', (e) => {
  const v = Number((e.target as HTMLSelectElement).value);
  restoreTextSel();
  if (v) format({ sz: Math.round(v * 100) });
});
$<HTMLInputElement>('color').addEventListener('change', (e) => {
  const v = (e.target as HTMLInputElement).value.slice(1);
  $('color-sw').style.background = `#${v}`;
  restoreTextSel();
  format({ color: v });
});
const styleShapes = (set: Record<string, unknown>) => {
  if (sel.length) run({ cmd: 'style', s: cur, i: sel, ...set });
  else status('Select a shape first.');
};
$<HTMLInputElement>('fill').addEventListener('change', (e) => {
  const v = (e.target as HTMLInputElement).value.slice(1);
  $('fill-sw').style.background = `#${v}`;
  styleShapes({ fill: v });
});
$('nofill').addEventListener('click', () => styleShapes({ fill: 'none' }));
$<HTMLInputElement>('line').addEventListener('change', (e) => {
  const v = (e.target as HTMLInputElement).value.slice(1);
  $('line-sw').style.background = `#${v}`;
  styleShapes({ line: v });
});
$('noline').addEventListener('click', () => styleShapes({ line: 'none' }));
$<HTMLSelectElement>('linew').addEventListener('change', (e) => {
  const v = Number((e.target as HTMLSelectElement).value);
  (e.target as HTMLSelectElement).value = '';
  if (v) styleShapes({ lineW: Math.round(v * 12700) });
});

// Ribbon tabs.
document.querySelectorAll<HTMLButtonElement>('#rtabs [data-tab]').forEach((t) =>
  t.addEventListener('click', () => {
    document.querySelectorAll('#rtabs [data-tab]').forEach((x) => x.setAttribute('aria-selected', String(x === t)));
    document.querySelectorAll<HTMLElement>('#tools .rgroup').forEach((g) => (g.hidden = g.dataset.tab !== t.dataset.tab));
  }),
);

// Menus.
function toggleMenu(menu: HTMLElement, show?: boolean) {
  const open = show ?? menu.hidden;
  document.querySelectorAll<HTMLElement>('.menu').forEach((m) => (m.hidden = true));
  menu.hidden = !open;
  if (open) {
    // Fixed, under its button: the ribbon scrolls sideways and would clip it.
    const r = menu.parentElement!.getBoundingClientRect();
    menu.style.left = `${Math.max(4, Math.min(r.left, window.innerWidth - menu.offsetWidth - 4))}px`;
    menu.style.top = `${r.bottom + 4}px`;
  }
}
document.addEventListener('pointerdown', (e) => {
  if (!(e.target as HTMLElement).closest('.menuwrap')) document.querySelectorAll<HTMLElement>('.menu').forEach((m) => (m.hidden = true));
});

$('newslide').addEventListener('click', () => {
  const menu = $('layoutmenu');
  menu.replaceChildren(
    ...layouts.map((l) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.textContent = l.name || 'Layout';
      b.addEventListener('click', () => {
        toggleMenu(menu, false);
        const at = order.findIndex((s) => s.id === cur) + 1;
        run({ cmd: 'add_slide', at, layout: l.path });
      });
      return b;
    }),
  );
  toggleMenu(menu);
});
$('dupslide').addEventListener('click', () => run({ cmd: 'dup_slide', s: cur }));
$('delslide').addEventListener('click', () => run({ cmd: 'del_slide', s: cur }));

const SHAPES: [string, string][] = [
  ['rect', 'Rectangle'], ['roundRect', 'Rounded rectangle'], ['ellipse', 'Oval'], ['triangle', 'Triangle'], ['rtTriangle', 'Right triangle'],
  ['diamond', 'Diamond'], ['parallelogram', 'Parallelogram'], ['trapezoid', 'Trapezoid'], ['pentagon', 'Pentagon'], ['hexagon', 'Hexagon'],
  ['octagon', 'Octagon'], ['plus', 'Plus'], ['star5', 'Star'], ['rightArrow', 'Right arrow'], ['leftArrow', 'Left arrow'], ['upArrow', 'Up arrow'],
  ['downArrow', 'Down arrow'], ['chevron', 'Chevron'], ['homePlate', 'Pentagon arrow'], ['line', 'Line'],
];
{
  const menu = $('shapemenu');
  for (const [prst, name] of SHAPES) {
    const b = document.createElement('button');
    b.type = 'button';
    b.title = name;
    b.setAttribute('aria-label', name);
    const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    s.setAttribute('viewBox', '-2 -2 28 22');
    s.setAttribute('width', '28');
    s.setAttribute('height', '22');
    const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    p.setAttribute('d', preset(prst, 24, prst === 'line' ? 18 : 18)[0].d);
    p.setAttribute('fill', prst === 'line' ? 'none' : 'currentColor');
    p.setAttribute('fill-opacity', '0.25');
    p.setAttribute('stroke', 'currentColor');
    s.append(p);
    b.append(s);
    b.addEventListener('click', () => {
      toggleMenu(menu, false);
      const w = 1_828_800, h = prst === 'line' ? 0 : 1_371_600;
      run({ cmd: 'add_shape', s: cur, kind: prst, x: Math.round((size[0] - w) / 2), y: Math.round((size[1] - h) / 2), w, h });
    });
    menu.append(b);
  }
  $('addshape').addEventListener('click', () => toggleMenu(menu));
}

$('addtext').addEventListener('click', () => {
  const w = 3_657_600, h = 646_331;
  if (run({ cmd: 'add_shape', s: cur, kind: 'text', x: Math.round((size[0] - w) / 2), y: Math.round((size[1] - h) / 2), w, h }) && sel.length === 1) {
    edit = { i: sel[0], caret: { p: 0, o: 0 } };
    drawSlide();
  }
});
$('addimage').addEventListener('click', () => $('imgpicker').click());
$<HTMLInputElement>('imgpicker').addEventListener('change', async (e) => {
  const f = (e.target as HTMLInputElement).files?.[0];
  (e.target as HTMLInputElement).value = '';
  if (f) await insertImage(f);
});

async function insertImage(f: File) {
  // Pictures' bytes don't travel in operations yet, so others couldn't see one.
  if (sync) return status("Pictures can't be added to a shared presentation yet.", true);
  if (readOnly) return;
  const ext = ({ 'image/png': 'png', 'image/jpeg': 'jpeg', 'image/gif': 'gif', 'image/bmp': 'bmp' } as Record<string, string>)[f.type];
  if (!ext) return status('Pictures can be PNG, JPEG, GIF or BMP.', true);
  const bytes = new Uint8Array(await f.arrayBuffer());
  let media: string;
  try {
    media = engine.addMedia(ext, bytes);
  } catch (err) {
    return status(message(err), true);
  }
  // Its natural size, shrunk to fit two thirds of the slide.
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: f.type }));
  const img = new Image();
  img.src = url;
  await img.decode().catch(() => {});
  URL.revokeObjectURL(url);
  let w = (img.naturalWidth || 400) * EMU, h = (img.naturalHeight || 300) * EMU;
  const k = Math.min(1, (size[0] * 2) / 3 / w, (size[1] * 2) / 3 / h);
  w *= k;
  h *= k;
  run({ cmd: 'add_image', s: cur, media, name: f.name.slice(0, 128), x: Math.round((size[0] - w) / 2), y: Math.round((size[1] - h) / 2), w: Math.round(w), h: Math.round(h) });
}

$('front').addEventListener('click', () => sel.length === 1 && run({ cmd: 'order', s: cur, i: sel[0], to: 'front' }));
$('back').addEventListener('click', () => sel.length === 1 && run({ cmd: 'order', s: cur, i: sel[0], to: 'back' }));
document.querySelectorAll<HTMLButtonElement>('[data-size]').forEach((b) =>
  b.addEventListener('click', () => run({ cmd: 'size', cx: b.dataset.size === '4:3' ? 9_144_000 : 12_192_000, cy: 6_858_000 })),
);

$('undo').addEventListener('click', () => undoRedo(false));
$('redo').addEventListener('click', () => undoRedo(true));

// ---- Notes -----------------------------------------------------------------------------------------

const notes = $<HTMLTextAreaElement>('notes');
let notesTimer = 0;
let notesFor = '';
function drawNotes() {
  if (document.activeElement === notes && notesFor === cur) return;
  notes.value = curData()?.notes ?? '';
  notesFor = cur;
  notes.readOnly = readOnly;
}
function flushNotes() {
  clearTimeout(notesTimer);
  if (!notesFor || !data.has(notesFor)) return;
  if ((data.get(notesFor)?.notes ?? '') === notes.value) return;
  const s = notesFor;
  const before = cur;
  cur = s;
  run({ cmd: 'notes', s, text: notes.value }, `${s}/notes`);
  cur = before;
  updateChrome();
}
notes.addEventListener('input', () => {
  clearTimeout(notesTimer);
  notesTimer = window.setTimeout(flushNotes, 500);
});
notes.addEventListener('blur', flushNotes);
notes.addEventListener('focus', () => {
  sel = [];
  edit = null;
  drawSelection();
});

// ---- Keyboard ---------------------------------------------------------------------------------------

window.addEventListener('keydown', (e) => {
  if (document.getElementById('present')) return;
  const mod = e.metaKey || e.ctrlKey;
  const k = e.key.toLowerCase();
  if (mod && k === 's') {
    e.preventDefault();
    return save();
  }
  if (mod && k === 'o' && !isEmbedded) {
    e.preventDefault();
    return $('picker').click();
  }
  if (mod && k === 'z') {
    e.preventDefault();
    return undoRedo(e.shiftKey);
  }
  if (mod && k === 'y') {
    e.preventDefault();
    return undoRedo(true);
  }
  if (e.key === 'F5') {
    e.preventDefault();
    return startPresenting(e.shiftKey ? order.findIndex((s) => s.id === cur) : 0);
  }
  const t = e.target as HTMLElement;
  if (editingTx()) {
    if (e.key === 'Escape') {
      e.preventDefault();
      const i = edit!.i;
      stopEditing();
      sel = [i];
      drawSelection();
    } else if (mod && ['b', 'i', 'u'].includes(k)) {
      e.preventDefault();
      toggle(k);
    } else if (e.key === 'Tab') {
      e.preventDefault();
    }
    return;
  }
  if (t.closest('input, select, textarea') || t.isContentEditable) return;
  if (mod && k === 'd') {
    e.preventDefault();
    return void (sel.length ? run({ cmd: 'dup_shapes', s: cur, i: sel }) : run({ cmd: 'dup_slide', s: cur }));
  }
  if (mod && k === 'a') {
    e.preventDefault();
    sel = (curData()?.shapes ?? []).filter((s) => s.i !== undefined && s.kind !== 'hidden').map((s) => s.i!);
    return drawSelection();
  }
  if (mod && ['b', 'i', 'u'].includes(k) && sel.length) {
    e.preventDefault();
    return toggle(k);
  }
  const inSorter = !!t.closest('#sorter');
  switch (e.key) {
    case 'Delete':
    case 'Backspace':
      e.preventDefault();
      if (sel.length && !inSorter) return void run({ cmd: 'del_shapes', s: cur, i: sel });
      if (inSorter || !sel.length) return void (order.length > 1 && run({ cmd: 'del_slide', s: cur }));
      return;
    case 'Escape':
      sel = [];
      return drawSelection();
    case 'PageDown':
      e.preventDefault();
      return step(1);
    case 'PageUp':
      e.preventDefault();
      return step(-1);
    case 'ArrowUp':
    case 'ArrowDown':
    case 'ArrowLeft':
    case 'ArrowRight': {
      e.preventDefault();
      if (!sel.length || inSorter) return step(e.key === 'ArrowUp' || e.key === 'ArrowLeft' ? -1 : 1);
      const d = (e.shiftKey ? 10 : 1) * 12_700 * 6;
      const [dx, dy] = { ArrowUp: [0, -d], ArrowDown: [0, d], ArrowLeft: [-d, 0], ArrowRight: [d, 0] }[e.key];
      const items = sel.flatMap((i) => {
        const b = boxOf(shapeAt(i));
        return b ? [{ i, ...move(b, dx, dy) }] : [];
      });
      return void (items.length && run({ cmd: 'xfrm', s: cur, items }, `${cur}/nudge`));
    }
    case 'Enter':
    case 'F2': {
      if (sel.length !== 1) return;
      const sh = shapeAt(sel[0]);
      if (sh?.kind !== 'sp') return;
      e.preventDefault();
      edit = { i: sel[0] };
      return drawSlide();
    }
  }
  // Typing with one text shape selected replaces its text, as in presentation software.
  if (e.key.length === 1 && !mod && sel.length === 1 && shapeAt(sel[0])?.kind === 'sp' && !readOnly) {
    e.preventDefault();
    const i = sel[0];
    edit = { i };
    drawSlide();
    const tx = editingTx();
    const ls = tx ? lengths(tx) : [0];
    run({ cmd: 'insert', s: cur, i, from: { p: 0, o: 0 }, to: { p: ls.length - 1, o: ls[ls.length - 1] ?? 0 }, text: e.key }, `${cur}/${i}/text`);
  }
});

// ---- Present -------------------------------------------------------------------------------------

function startPresenting(from: number) {
  flushNotes();
  if (edit) stopEditing();
  present({ ids: order.map((s) => s.id), data: (id) => data.get(id), size, ctx: showCtx }, Math.max(from, 0), (at) => {
    const id = order[at]?.id;
    if (id) goTo(id);
  });
}
$('present-btn').addEventListener('click', () => startPresenting(order.findIndex((s) => s.id === cur)));

// ---- Open, save, new --------------------------------------------------------------------------------

function loaded(name: string) {
  docName = name;
  history.clear();
  clearImages();
  thumbCache.clear();
  rev = 0;
  refresh(true);
  cur = order[0]?.id ?? '';
  sel = [];
  edit = null;
  notesFor = '';
  draw();
}

function openBytes(bytes: Uint8Array | null, name: string) {
  if (bytes) engine.open(bytes);
  else engine.newPres();
  loaded(name);
  if (!isEmbedded) void store.save({ name, bytes: engine.export() });
}

async function openFile(f: File) {
  if (history.dirty() && !confirm(`Open ${f.name}? Changes since you last saved this presentation will be lost.`)) return;
  try {
    openBytes(new Uint8Array(await f.arrayBuffer()), f.name);
    status(`Opened ${f.name}`);
  } catch (e) {
    status(`Couldn't open ${f.name}: ${message(e)}`, true);
  }
}

function save() {
  flushNotes();
  if (embed) return embed.saveRequest();
  let bytes: Uint8Array;
  try {
    bytes = engine.export();
  } catch (e) {
    return status(message(e), true);
  }
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: PPTX_TYPE }));
  const a = document.createElement('a');
  a.href = url;
  a.download = /\.pptx$/i.test(docName) ? docName : `${docName}.pptx`;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
  history.markSaved();
  updateChrome();
}

$('open').addEventListener('click', () => $('picker').click());
$<HTMLInputElement>('picker').addEventListener('change', async (e) => {
  const f = (e.target as HTMLInputElement).files?.[0];
  (e.target as HTMLInputElement).value = '';
  if (f) await openFile(f);
});
$('save').addEventListener('click', () => save());
$('new').addEventListener('click', () => {
  if (history.dirty() && !confirm('Start a new presentation? Changes since you last saved this one will be lost.')) return;
  openBytes(null, 'Presentation.pptx');
});
window.addEventListener('dragover', (e) => e.preventDefault());
window.addEventListener('drop', (e) => {
  e.preventDefault();
  if (isEmbedded) return;
  const f = e.dataTransfer?.files?.[0];
  if (!f) return;
  if (/\.pptx$/i.test(f.name)) void openFile(f);
  else if (IMAGE_MIME.has(f.type)) void insertImage(f);
});

let persistTimer = 0;
function persistSoon() {
  clearTimeout(persistTimer);
  persistTimer = window.setTimeout(() => {
    try {
      void store.save({ name: docName, bytes: engine.export() });
    } catch {
      // Keep editing; the next change tries again.
    }
  }, 1200);
}

window.addEventListener('resize', () => drawSlide());
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden' && !isEmbedded && history.dirty()) {
    flushNotes();
    void store.save({ name: docName, bytes: engine.export() });
  }
});

// ---- Editing together ------------------------------------------------------------------------------
//
// Sharing belongs to the host that embeds the editor (docs/embedding.md,
// "Sync tunnel"): when it says the open presentation is shared, every local
// edit goes to its session (`run` and undo hand the operations to
// `sync.sent`), everyone else's come back through `applyRemote`, and others'
// selections show in their colours. The session is the host's.

let sync: Sync | null = null;
let peers: Peer[] = [];
let lastSent: { s: string; i: number[] } | null = null;
let syncState = 'connecting';
/** The host's signed-in name for this person, shown to others ("Guest" if it gave none). */
let hostName: string | null = null;
const myName = () => hostName ?? 'Guest';
const peerColour = (n: number) => `hsl(${(n * 137 + 20) % 360} 70% 45%)`;
const shareEl = document.createElement('span');
shareEl.id = 'sharestate';
shareEl.title = 'Others see your account name.';
$('top').append(shareEl);

/** A random site for this copy's new slide and shape ids (1 to 2^31 - 1). */
const newSite = () => (crypto.getRandomValues(new Uint32Array(1))[0] % 0x7fff_fffe) + 1;

/** Shape indices on slide `s` after someone else's operations (shapes that went are left out). */
function movedShapes(s: string, ids: number[], ops: Op[]): Map<number, number> {
  const out = new Map<number, number>();
  for (const i of ids) {
    const r = engine.rebaseOps([{ v: 2, op: 'shape', s, i, xml: '' }], ops);
    const m = r.ok ? r.mine[0] : undefined;
    if (m) out.set(i, m.i as number);
  }
  return out;
}

/** Play operations the session ordered (someone else's, rebased over ours). */
function applyRemote(ops: Op[]): boolean {
  const moved = movedShapes(cur, [...sel, ...(edit ? [edit.i] : [])], ops);
  history.rebase((undo) => {
    const r = engine.rebaseOps(undo, ops);
    return r.ok && r.mine.length ? r.mine : null;
  });
  const res = engine.applyChecked(ops);
  if (!res.ok) return false;
  const was = cur;
  refresh();
  if (cur === was) {
    sel = sel.flatMap((i) => (moved.has(i) ? [moved.get(i)!] : []));
    if (edit) {
      const i = moved.get(edit.i);
      // Someone else replaced the shape being typed in: their text stands, so stop editing it.
      const replaced = ops.some((o) => o.op === 'shape' && o.s === cur && o.i === i);
      if (i === undefined || replaced) edit = null;
      else edit.i = i;
    }
  } else {
    sel = [];
    edit = null;
  }
  changed();
  embed?.dirty(true);
  return true;
}

/**
 * Embedded in a host that says this presentation is shared: sync through
 * its tunnel. The host supplied the file (the shared baseline) and keeps
 * the presentation, so nothing is stored here.
 */
async function startEmbeddedSync() {
  if (sync || !embed) return;
  const doc = embed.current();
  engine.setSite(newSite());
  const s = await Sync.open({ engine, apply: applyRemote, connect: embed.tunnel(), name: myName() });
  if (!embed || embed.current() !== doc || sync) return s.close();
  sync = s;
  document.body.classList.add('shared');
  s.on('reset', () => {
    // The session's copy replaced this one.
    engine.setSite(newSite());
    history.clear();
    refresh(true);
    sel = [];
    edit = null;
    changed();
  });
  s.on('presence', (p) => {
    peers = p;
    drawSelection();
    drawThumbs();
    showShareState();
  });
  s.on('status', (st) => {
    syncState = st.state;
    if (st.state === 'online') lastSent = null;
    showShareState();
  });
  s.on('gone', (reason) => status(`${reason}. Your copy stays here.`, true));
  s.on('rejected', (reason) => status(`Your latest edits couldn't be applied (${reason}); showing the shared copy`, true));
  showShareState();
}

function stopSync() {
  sync?.close();
  sync = null;
  peers = [];
  document.body.classList.remove('shared');
  showShareState();
}

function showShareState() {
  if (!sync) return void (shareEl.textContent = '');
  if (syncState !== 'online') {
    shareEl.textContent = syncState === 'offline' ? 'Shared · offline, edits will send when back' : 'Shared · connecting…';
    return;
  }
  const others = peers.length ? ` · ${peers.length} other${peers.length === 1 ? '' : 's'} here` : '';
  shareEl.textContent = `Shared as ${myName()}${others}`;
}

// ---- Start ------------------------------------------------------------------------------------------

async function start() {
  engine = await Engine.load(`${import.meta.env.BASE_URL}pptx_base_engine.wasm`);
  if (isEmbedded) {
    document.body.classList.add('embedded');
    engine.newPres();
    loaded('Presentation.pptx');
    embed = startEmbed(window as unknown as Parameters<typeof startEmbed>[0], __EMBED_ORIGINS__, {
      open(bytes, name, ro) {
        stopSync();
        if (bytes) engine.open(bytes);
        else engine.newPres();
        loaded(name || 'Presentation.pptx');
        readOnly = ro;
        document.body.classList.toggle('readonly', ro);
        draw();
      },
      save: () => {
        flushNotes();
        return engine.export();
      },
      saved() {
        history.markSaved();
        updateChrome();
      },
      close() {
        stopSync();
        engine.newPres();
        loaded('Presentation.pptx');
      },
      share(shared, name) {
        if (!shared) {
          hostName = null;
          return stopSync();
        }
        const renamed = (name ?? null) !== hostName;
        hostName = name ?? null;
        if (!sync) {
          void startEmbeddedSync().catch((e) => status(`Couldn't open the shared presentation: ${message(e)}`, true));
          return;
        }
        if (renamed) sync.rename(myName());
        showShareState();
      },
    }, { name: 'pptx-base', version: '0.1.0', formats: ['pptx'] });
  } else {
    const saved = await store.load();
    try {
      openBytes(saved?.bytes ?? null, saved?.name ?? 'Presentation.pptx');
    } catch {
      openBytes(null, 'Presentation.pptx');
    }
  }
  if (import.meta.env.DEV) Object.assign(window, { pptxBase: { engine, view: () => ({ order, data, size }), selection: () => ({ cur, sel, edit }) } });
}

start().catch((e) => status(e instanceof EngineError ? e.message : `The editor couldn't start: ${message(e)}`, true));
