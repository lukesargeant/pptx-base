// Shape outlines as SVG path data, in pixels of the shape's box. Preset
// geometries follow DrawingML's definitions for their common adjustments
// (values in 1/100000 of the shorter side or of the box, as the format
// does); unknown presets draw as rectangles. Every number that reaches the
// path is computed here, never copied from the file as text.

import type { Geom, Path } from './types';

export interface Outline {
  d: string;
  fill: boolean;
  stroke: boolean;
}

const f = (n: number) => (Number.isFinite(n) ? Math.round(n * 100) / 100 : 0);
const poly = (pts: [number, number][]) => `M${pts.map(([x, y]) => `${f(x)},${f(y)}`).join('L')}Z`;

function adj(av: Record<string, number>, name: string, dflt: number, lo = 0, hi = 100_000): number {
  const v = av[name];
  return (typeof v === 'number' && Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : dflt) / 100_000;
}

/** A preset's outline in a `w`×`h` box. */
export function preset(prst: string, w: number, h: number, av: Record<string, number> = {}): Outline[] {
  const ss = Math.min(w, h);
  const one = (d: string, fill = true): Outline[] => [{ d, fill, stroke: true }];
  switch (prst) {
    case 'line':
    case 'straightConnector1':
    case 'bentConnector1':
      return one(`M0,0L${f(w)},${f(h)}`, false);
    case 'ellipse':
    case 'flowChartConnector': {
      const rx = w / 2, ry = h / 2;
      return one(`M0,${f(ry)}A${f(rx)},${f(ry)} 0 1 1 ${f(w)},${f(ry)}A${f(rx)},${f(ry)} 0 1 1 0,${f(ry)}Z`);
    }
    case 'roundRect': {
      const r = ss * adj(av, 'adj', 16_667, 0, 50_000);
      return one(`M${f(r)},0H${f(w - r)}A${f(r)},${f(r)} 0 0 1 ${f(w)},${f(r)}V${f(h - r)}A${f(r)},${f(r)} 0 0 1 ${f(w - r)},${f(h)}H${f(r)}A${f(r)},${f(r)} 0 0 1 0,${f(h - r)}V${f(r)}A${f(r)},${f(r)} 0 0 1 ${f(r)},0Z`);
    }
    case 'triangle':
    case 'flowChartExtract':
      return one(poly([[w * adj(av, 'adj', 50_000), 0], [w, h], [0, h]]));
    case 'rtTriangle':
      return one(poly([[0, 0], [w, h], [0, h]]));
    case 'diamond':
    case 'flowChartDecision':
      return one(poly([[w / 2, 0], [w, h / 2], [w / 2, h], [0, h / 2]]));
    case 'parallelogram': {
      const a = ss * adj(av, 'adj', 25_000, 0, 100_000 * Math.max(w, 1) / Math.max(ss, 1));
      return one(poly([[a, 0], [w, 0], [w - a, h], [0, h]]));
    }
    case 'trapezoid': {
      const a = ss * adj(av, 'adj', 25_000, 0, 50_000 * Math.max(w, 1) / Math.max(ss, 1));
      return one(poly([[a, 0], [w - a, 0], [w, h], [0, h]]));
    }
    case 'pentagon':
      return one(poly([[w / 2, 0], [w, h * 0.382], [w * 0.809, h], [w * 0.191, h], [0, h * 0.382]]));
    case 'hexagon': {
      const a = ss * adj(av, 'adj', 25_000, 0, 50_000 * Math.max(w, 1) / Math.max(ss, 1));
      return one(poly([[a, 0], [w - a, 0], [w, h / 2], [w - a, h], [a, h], [0, h / 2]]));
    }
    case 'octagon': {
      const a = ss * adj(av, 'adj', 29_289, 0, 50_000);
      return one(poly([[a, 0], [w - a, 0], [w, a], [w, h - a], [w - a, h], [a, h], [0, h - a], [0, a]]));
    }
    case 'plus': {
      const a = ss * adj(av, 'adj', 25_000, 0, 50_000);
      return one(poly([[a, 0], [w - a, 0], [w - a, a], [w, a], [w, h - a], [w - a, h - a], [w - a, h], [a, h], [a, h - a], [0, h - a], [0, a], [a, a]]));
    }
    case 'rightArrow':
    case 'leftArrow':
    case 'upArrow':
    case 'downArrow': {
      const vertical = prst === 'upArrow' || prst === 'downArrow';
      const [L, T] = vertical ? [h, w] : [w, h];
      const shaft = T * adj(av, 'adj1', 50_000);
      const head = Math.min(L, ss * adj(av, 'adj2', 50_000, 0, 100_000 * Math.max(L, 1) / Math.max(ss, 1)));
      const y0 = (T - shaft) / 2, y1 = (T + shaft) / 2, x1 = L - head;
      let pts: [number, number][] = [[0, y0], [x1, y0], [x1, 0], [L, T / 2], [x1, T], [x1, y1], [0, y1]];
      if (prst === 'leftArrow' || prst === 'upArrow') pts = pts.map(([x, y]) => [L - x, y]);
      if (vertical) pts = pts.map(([x, y]) => [y, x]);
      return one(poly(pts));
    }
    case 'chevron':
    case 'homePlate': {
      const a = Math.min(w, ss * adj(av, 'adj', 50_000, 0, 100_000 * Math.max(w, 1) / Math.max(ss, 1)));
      const pts: [number, number][] = prst === 'chevron' ? [[0, 0], [w - a, 0], [w, h / 2], [w - a, h], [0, h], [a, h / 2]] : [[0, 0], [w - a, 0], [w, h / 2], [w - a, h], [0, h]];
      return one(poly(pts));
    }
    case 'star5': {
      const pts: [number, number][] = [];
      for (let k = 0; k < 10; k++) {
        const r = k % 2 ? 0.382 : 1;
        const t = -Math.PI / 2 + (k * Math.PI) / 5;
        pts.push([w / 2 + (w / 2) * r * Math.cos(t), h / 2 + (h / 2) * r * Math.sin(t) * 1.05 + h * 0.025]);
      }
      return one(poly(pts));
    }
    default:
      return one(`M0,0H${f(w)}V${f(h)}H0Z`);
  }
}

/** A custom geometry's paths, scaled from each path's own space to the box. */
export function custom(paths: Path[], w: number, h: number): Outline[] {
  return paths.map((p) => {
    const sx = p.w > 0 ? w / p.w : 1;
    const sy = p.h > 0 ? h / p.h : 1;
    let d = '';
    let cx = 0, cy = 0, sx0 = 0, sy0 = 0;
    for (const c of p.cmds) {
      const n = c.slice(1).map((v) => (typeof v === 'number' && Number.isFinite(v) ? v : 0));
      switch (c[0]) {
        case 'M':
          cx = n[0] * sx; cy = n[1] * sy; sx0 = cx; sy0 = cy;
          d += `M${f(cx)},${f(cy)}`;
          break;
        case 'L':
          cx = n[0] * sx; cy = n[1] * sy;
          d += `L${f(cx)},${f(cy)}`;
          break;
        case 'C':
          d += `C${f(n[0] * sx)},${f(n[1] * sy)} ${f(n[2] * sx)},${f(n[3] * sy)} ${f(n[4] * sx)},${f(n[5] * sy)}`;
          cx = n[4] * sx; cy = n[5] * sy;
          break;
        case 'Q':
          d += `Q${f(n[0] * sx)},${f(n[1] * sy)} ${f(n[2] * sx)},${f(n[3] * sy)}`;
          cx = n[2] * sx; cy = n[3] * sy;
          break;
        case 'A': {
          // arcTo: radii, start angle and sweep in 60000ths of a degree, from the current point.
          const rx = n[0] * sx, ry = n[1] * sy;
          const st = (n[2] / 60000) * (Math.PI / 180), sw = (n[3] / 60000) * (Math.PI / 180);
          const ox = cx - rx * Math.cos(st), oy = cy - ry * Math.sin(st);
          const ex = ox + rx * Math.cos(st + sw), ey = oy + ry * Math.sin(st + sw);
          d += `A${f(rx)},${f(ry)} 0 ${Math.abs(sw) > Math.PI ? 1 : 0} ${sw > 0 ? 1 : 0} ${f(ex)},${f(ey)}`;
          cx = ex; cy = ey;
          break;
        }
        case 'Z':
          d += 'Z';
          cx = sx0; cy = sy0;
          break;
      }
    }
    return { d, fill: p.fill, stroke: p.stroke };
  });
}

export function outline(g: Geom | undefined, w: number, h: number): Outline[] {
  if (!g) return preset('rect', w, h);
  if ('paths' in g) return custom(g.paths, w, h);
  return preset(g.prst, w, h, g.av);
}

/** SVG dash patterns for preset dashes, in multiples of the line width. */
export const DASH: Record<string, number[]> = {
  dot: [1, 1],
  sysDot: [1, 1],
  dash: [4, 3],
  sysDash: [3, 1],
  lgDash: [8, 3],
  dashDot: [4, 3, 1, 3],
  sysDashDot: [3, 1, 1, 1],
  lgDashDot: [8, 3, 1, 3],
  lgDashDotDot: [8, 3, 1, 3, 1, 3],
  sysDashDotDot: [3, 1, 1, 1, 1, 1],
};
