// View JSON → DOM. One slide is a fixed-size box in CSS pixels (EMU / 9525)
// that the editor, the sorter and present mode scale to fit. File strings
// reach the DOM only as text nodes; colours, fonts and numbers go through
// safe.ts before they reach a style or an SVG attribute.

import { DASH, outline } from './geometry';
import { color, EMU, fontStack, num, oneOf } from './safe';
import type { Cell, Fill, Line, Para, Run, Shape, SlideData, Text } from './types';

export interface RenderCtx {
  /** A blob: URL for a picture key, or null. */
  url(key: string): string | null;
  /** Editing view: prompts in empty placeholders, outlines for them. */
  edit: boolean;
}

const SVG = 'http://www.w3.org/2000/svg';
let ids = 0;
const px = (emu: unknown, fallback = 0) => num(emu, -1e9, 1e9, fallback) / EMU;
const PT = 96 / 72;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  return e;
}

function svg(tag: string, attrs: Record<string, string | number>): SVGElement {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
  return e;
}

/** A fill as CSS (for boxes: backgrounds, table cells). */
export function cssFill(f: Fill | undefined, ctx: RenderCtx): string {
  if (!f) return 'transparent';
  if (f.t === 'solid') return color(f.c, f.a) ?? 'transparent';
  if (f.t === 'grad') {
    const stops = f.stops.map(([p, c]) => `${color(c.c, c.a) ?? 'transparent'} ${num(p, 0, 100, 0)}%`).join(', ');
    if (!stops) return 'transparent';
    return f.radial ? `radial-gradient(${stops})` : `linear-gradient(${num(f.ang, -3600, 3600, 90) + 90}deg, ${stops})`;
  }
  const u = ctx.url(f.key);
  return u ? `center / cover no-repeat url("${u}")` : 'transparent';
}

/** Paint a fill onto an SVG shape, adding a gradient or pattern definition if needed. */
function svgFill(f: Fill | undefined, defs: SVGElement, w: number, h: number, ctx: RenderCtx): { fill: string; opacity?: number } {
  if (!f) return { fill: 'none' };
  if (f.t === 'solid') {
    const c = color(f.c);
    return c ? { fill: c, opacity: f.a } : { fill: 'none' };
  }
  const id = `pb${++ids}`;
  if (f.t === 'grad') {
    const a = (num(f.ang, -3600, 3600, 90) * Math.PI) / 180;
    const g = f.radial ? svg('radialGradient', { id }) : svg('linearGradient', { id, x1: 0.5 - Math.cos(a) / 2, y1: 0.5 - Math.sin(a) / 2, x2: 0.5 + Math.cos(a) / 2, y2: 0.5 + Math.sin(a) / 2 });
    for (const [p, c] of f.stops) {
      const hex = color(c.c);
      if (hex) g.append(svg('stop', { offset: `${num(p, 0, 100, 0)}%`, 'stop-color': hex, 'stop-opacity': num(c.a, 0, 1, 1) }));
    }
    defs.append(g);
    return { fill: `url(#${id})` };
  }
  const u = ctx.url(f.key);
  if (!u) return { fill: 'none' };
  const pat = svg('pattern', { id, patternUnits: 'userSpaceOnUse', width: w, height: h });
  const img = svg('image', { width: w, height: h, preserveAspectRatio: 'none' });
  img.setAttribute('href', u);
  pat.append(img);
  defs.append(pat);
  return { fill: `url(#${id})` };
}

function marker(defs: SVGElement, c: string, kind: string, start: boolean): string {
  const id = `pb${++ids}`;
  const m = svg('marker', { id, viewBox: '0 0 10 10', refX: 5, refY: 5, markerWidth: 4, markerHeight: 4, orient: start ? 'auto-start-reverse' : 'auto' });
  const shape = kind === 'oval' ? svg('circle', { cx: 5, cy: 5, r: 4, fill: c }) : kind === 'diamond' ? svg('path', { d: 'M5,0L10,5L5,10L0,5Z', fill: c }) : kind === 'arrow' ? svg('path', { d: 'M0,0L10,5L0,10', fill: 'none', stroke: c, 'stroke-width': 1.5 }) : svg('path', { d: 'M0,0L10,5L0,10Z', fill: c });
  m.append(shape);
  defs.append(m);
  return `url(#${id})`;
}

function geometry(sh: Shape, w: number, h: number, ctx: RenderCtx): SVGElement {
  const s = svg('svg', { width: Math.max(w, 1), height: Math.max(h, 1), class: 'geom' });
  s.setAttribute('overflow', 'visible');
  const defs = svg('defs', {});
  s.append(defs);
  const line: Line | null | undefined = sh.line;
  for (const o of outline(sh.geom, w, h)) {
    const path = svg('path', { d: o.d });
    const paint = o.fill && sh.kind !== 'cxn' ? svgFill(sh.fill ?? undefined, defs, w, h, ctx) : { fill: 'none' };
    path.setAttribute('fill', paint.fill);
    if (paint.opacity !== undefined) path.setAttribute('fill-opacity', String(num(paint.opacity, 0, 1, 1)));
    const stroke = line && o.stroke ? color(line.c) : null;
    if (line && stroke) {
      const lw = Math.max(px(line.w), 0.5);
      path.setAttribute('stroke', stroke);
      path.setAttribute('stroke-width', String(lw));
      if (line.a !== undefined) path.setAttribute('stroke-opacity', String(num(line.a, 0, 1, 1)));
      const dash = line.dash ? DASH[oneOf(line.dash, Object.keys(DASH), 'dash')] : undefined;
      if (dash) path.setAttribute('stroke-dasharray', dash.map((d) => d * lw).join(' '));
      if (line.head) path.setAttribute('marker-start', marker(defs, stroke, line.head, true));
      if (line.tail) path.setAttribute('marker-end', marker(defs, stroke, line.tail, false));
    }
    s.append(path);
  }
  return s;
}

function runStyle(e: HTMLElement, r: Run) {
  const sz = num(r.sz, 1, 4000, 18);
  e.style.fontSize = `${(sz * PT * (r.base ? 0.7 : 1)).toFixed(2)}px`;
  e.style.fontFamily = fontStack(r.font);
  if (r.b) e.style.fontWeight = '700';
  if (r.i) e.style.fontStyle = 'italic';
  const deco = [r.u ? 'underline' : '', r.s ? 'line-through' : ''].filter(Boolean).join(' ');
  if (deco) e.style.textDecoration = deco;
  if (r.caps) e.style.textTransform = 'uppercase';
  const c = color(r.c, r.a);
  if (c) e.style.color = c;
  if (r.base) e.style.verticalAlign = r.base > 0 ? 'super' : 'sub';
}

function spacing(sp: { pct?: number; pt?: number } | undefined, sz: number): number {
  if (!sp) return 0;
  if (sp.pt !== undefined) return num(sp.pt, 0, 2000, 0) * PT;
  return num(sp.pct, 0, 10, 0) * sz * PT * 1.2;
}

function paragraph(p: Para, index: number, prompt: string | null): HTMLDivElement {
  const d = el('div', 'para');
  d.dataset.p = String(index);
  d.style.textAlign = ({ l: 'left', ctr: 'center', r: 'right', just: 'justify' } as Record<string, string>)[oneOf(p.algn, ['l', 'ctr', 'r', 'just'], 'l')];
  const sz = num(p.end?.sz, 1, 4000, 18);
  runStyle(d, p.end);
  d.style.textDecoration = 'none';
  d.style.paddingLeft = `${px(p.marL)}px`;
  if (p.lnSpc?.pt !== undefined) d.style.lineHeight = `${num(p.lnSpc.pt, 0, 2000, 0) * PT}px`;
  else d.style.lineHeight = String(1.2 * num(p.lnSpc?.pct, 0, 10, 1));
  const bef = spacing(p.spcBef, sz);
  const aft = spacing(p.spcAft, sz);
  if (bef) d.style.marginTop = `${bef}px`;
  if (aft) d.style.marginBottom = `${aft}px`;
  const ind = px(p.ind);
  if (p.bu && p.runs.length) {
    const b = el('span', 'bu');
    b.contentEditable = 'false';
    b.textContent = p.bu.t;
    const first = p.runs[0] ?? p.end;
    runStyle(b, { ...first, b: false, i: false, u: false, s: false, font: p.bu.font ?? first.font, c: p.bu.c ?? first.c, sz: num(first.sz, 1, 4000, 18) * num(p.bu.size, 0.25, 4, 1) });
    b.style.marginLeft = `${ind}px`;
    b.style.minWidth = `${Math.max(-ind, 0)}px`;
    d.append(b);
  } else if (ind) {
    d.style.textIndent = `${ind}px`;
  }
  for (const r of p.runs) {
    const s = el('span');
    s.dataset.k = r.k;
    if (r.k === 'r') {
      s.textContent = r.t ?? '';
    } else if (r.k === 'br') {
      s.append(el('br'));
    } else {
      s.contentEditable = 'false';
      s.textContent = r.k === 'fld' ? r.t ?? '' : '';
    }
    runStyle(s, r);
    d.append(s);
  }
  if (prompt !== null) {
    const s = el('span', 'prompt');
    s.contentEditable = 'false';
    s.textContent = prompt;
    d.append(s);
  }
  if (!p.runs.length || p.runs[p.runs.length - 1].k === 'br') {
    const end = el('br');
    end.dataset.end = '1';
    d.append(end);
  }
  return d;
}

/** A text body as DOM: `.tx` holding `.para`s. */
export function textBody(t: Text, ctx: RenderCtx): HTMLDivElement {
  const d = el('div', 'tx');
  const [l, tp, r, b] = t.ins.map((v) => px(v));
  d.style.padding = `${tp}px ${r}px ${b}px ${l}px`;
  d.style.justifyContent = ({ t: 'flex-start', ctr: 'center', b: 'flex-end' } as Record<string, string>)[oneOf(t.anchor, ['t', 'ctr', 'b'], 't')];
  if (!t.wrap) d.style.whiteSpace = 'pre';
  const vert = oneOf(t.vert, ['horz', 'vert', 'vert270', 'eaVert', 'wordArtVert', 'mongolianVert', 'wordArtVertRtl'], 'horz');
  if (vert !== 'horz') d.style.writingMode = 'vertical-rl';
  if (vert === 'vert270') d.style.transform = 'rotate(180deg)';
  const prompt = ctx.edit && t.prompt ? t.prompt : null;
  t.paras.forEach((p, i) => d.append(paragraph(p, i, i === 0 ? prompt : null)));
  return d;
}

function table(sh: Shape, ctx: RenderCtx): HTMLElement {
  const t = sh.tbl!;
  const tbl = el('table', 'tbl');
  const cg = el('colgroup');
  for (const w of t.cols) {
    const c = el('col');
    c.style.width = `${px(w)}px`;
    cg.append(c);
  }
  tbl.append(cg);
  for (const row of t.rows) {
    const tr = el('tr');
    tr.style.height = `${px(row.h)}px`;
    for (const c of row.cells) {
      if (c.merged) continue;
      tr.append(cell(c, ctx));
    }
    tbl.append(tr);
  }
  return tbl;
}

function cell(c: Cell, ctx: RenderCtx): HTMLTableCellElement {
  const td = el('td');
  td.dataset.r = String(c.r);
  td.dataset.c = String(c.c);
  if (c.cs) td.colSpan = num(c.cs, 1, 1000, 1);
  if (c.rs) td.rowSpan = num(c.rs, 1, 1000, 1);
  td.style.background = cssFill(c.fill ?? undefined, ctx);
  const sides = ['Left', 'Top', 'Right', 'Bottom'] as const;
  c.bdr.forEach((b, k) => {
    const col = b ? color(b.c) : null;
    if (b && col) td.style[`border${sides[k]}`] = `${Math.max(px(b.w), 0.5)}px solid ${col}`;
  });
  if (c.text) {
    const tx = textBody(c.text, ctx);
    tx.dataset.cell = `${c.r},${c.c}`;
    td.style.verticalAlign = ({ t: 'top', ctr: 'middle', b: 'bottom' } as Record<string, string>)[oneOf(c.text.anchor, ['t', 'ctr', 'b'], 't')];
    td.append(tx);
  }
  return td;
}

function picture(sh: Shape, w: number, h: number, ctx: RenderCtx): HTMLElement {
  const box = el('div', 'pic');
  const u = sh.img ? ctx.url(sh.img) : null;
  if (!u) {
    box.classList.add('missing');
    return box;
  }
  const img = el('img');
  img.alt = '';
  img.draggable = false;
  img.src = u;
  const [l, t, r, b] = (sh.crop ?? [0, 0, 0, 0]).map((v) => num(v, -100, 100, 0) / 100);
  const fw = Math.max(1 - l - r, 0.01), fh = Math.max(1 - t - b, 0.01);
  img.style.width = `${w / fw}px`;
  img.style.height = `${h / fh}px`;
  img.style.left = `${(-l * w) / fw}px`;
  img.style.top = `${(-t * h) / fh}px`;
  box.append(img);
  return box;
}

/** One shape (and, for groups, its children, already in slide coordinates). */
export function shape(sh: Shape, ctx: RenderCtx, top: boolean): HTMLElement | null {
  if (sh.kind === 'hidden') return null;
  const e = el('div', `shape k-${oneOf(sh.kind, ['sp', 'pic', 'grp', 'cxn', 'frame', 'tbl', 'alt', 'other'], 'other')}`);
  if (top && sh.i !== undefined) e.dataset.i = String(sh.i);
  if (sh.kids) {
    // Children carry slide coordinates: the wrapper is a zero-size origin.
    e.classList.add('wrap');
    for (const k of sh.kids) {
      const c = shape(k, ctx, false);
      if (c) e.append(c);
    }
    return e;
  }
  if (sh.x === undefined || sh.w === undefined) return null;
  const w = px(sh.w), h = px(sh.h);
  e.style.left = `${px(sh.x)}px`;
  e.style.top = `${px(sh.y)}px`;
  e.style.width = `${w}px`;
  e.style.height = `${h}px`;
  const rot = num(sh.rot, -3600, 3600, 0);
  if (rot) e.style.transform = `rotate(${rot}deg)`;
  const flip = sh.fh || sh.fv ? `scale(${sh.fh ? -1 : 1}, ${sh.fv ? -1 : 1})` : '';
  if (sh.kind === 'tbl' && sh.tbl) {
    e.append(table(sh, ctx));
    return e;
  }
  if (sh.kind === 'frame') {
    const f = el('div', 'object');
    f.textContent = sh.what === 'chart' ? 'Chart' : sh.what === 'diagram' ? 'Diagram' : 'Object';
    e.append(f);
    return e;
  }
  if (sh.kind === 'pic') {
    const p = picture(sh, w, h, ctx);
    if (flip) p.style.transform = flip;
    e.append(p);
  }
  if (sh.kind !== 'pic' || sh.line) {
    const g = geometry(sh, w, h, ctx);
    if (flip) g.style.transform = flip;
    if (sh.kind === 'pic') {
      for (const path of g.querySelectorAll('path')) path.setAttribute('fill', 'none');
    }
    e.append(g);
  }
  if (sh.text) {
    const tx = textBody(sh.text, ctx);
    e.append(tx);
    if (ctx.edit && sh.text.prompt !== undefined) e.classList.add('ph-empty');
  }
  return e;
}

/** A slide, sized in CSS pixels; scale it with a transform. */
export function slide(data: SlideData, size: [number, number], ctx: RenderCtx): HTMLDivElement {
  const s = el('div', 'slide');
  s.style.width = `${px(size[0], 12192000)}px`;
  s.style.height = `${px(size[1], 6858000)}px`;
  s.style.background = cssFill(data.bg ?? undefined, ctx);
  if (!data.bg) s.style.background = '#fff';
  const behind = el('div', 'behind');
  for (const sh of data.behind) {
    const e = shape(sh, ctx, false);
    if (e) behind.append(e);
  }
  s.append(behind);
  for (const sh of data.shapes) {
    const e = shape(sh, ctx, true);
    if (e) s.append(e);
  }
  return s;
}
