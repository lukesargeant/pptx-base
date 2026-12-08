// The view JSON the engine sends (engine/src/view.rs) and the operations it
// takes (docs/operations.md). Every value here came from a file, so the
// renderer checks each again before it reaches the DOM (safe.ts).

export interface Op {
  v: number;
  op: string;
  [k: string]: unknown;
}

export interface Sel {
  s: string;
  i: number[];
  cell?: [number, number];
  caret?: Pos;
}

export interface Pos {
  p: number;
  o: number;
}

export interface Done {
  ops: Op[];
  undo: Op[];
  sel: Sel | null;
}

export type Fill = { t: 'solid'; c: string; a?: number } | { t: 'grad'; ang: number; radial: boolean; stops: [number, { c: string; a?: number }][] } | { t: 'img'; key: string } | null;

export interface Line {
  c: string;
  w: number;
  a?: number;
  dash?: string;
  head?: string;
  tail?: string;
}

export interface Path {
  w: number;
  h: number;
  fill: boolean;
  stroke: boolean;
  cmds: (string | number)[][];
}

export type Geom = { prst: string; av: Record<string, number> } | { paths: Path[] };

export interface Run {
  k: 'r' | 'br' | 'fld' | 'x';
  t?: string;
  sz: number;
  b?: boolean;
  i?: boolean;
  u?: boolean;
  s?: boolean;
  caps?: boolean;
  c?: string;
  a?: number;
  font?: string;
  base?: number;
}

export interface Spacing {
  pct?: number;
  pt?: number;
}

export interface Para {
  algn: string;
  marL: number;
  ind: number;
  lvl: number;
  lnSpc?: Spacing;
  spcBef?: Spacing;
  spcAft?: Spacing;
  bu?: { t: string; c?: string; size: number; font?: string };
  runs: Run[];
  end: Run;
}

export interface Text {
  anchor: string;
  ins: [number, number, number, number];
  wrap: boolean;
  vert: string;
  autofit: boolean;
  prompt?: string;
  paras: Para[];
}

export interface Cell {
  r: number;
  c: number;
  cs?: number;
  rs?: number;
  merged?: boolean;
  fill?: Fill;
  bdr: ({ c: string; w: number } | null)[];
  text?: Text;
}

export interface Table {
  cols: number[];
  rows: { h: number; cells: Cell[] }[];
}

export interface Shape {
  i?: number;
  kind: 'sp' | 'pic' | 'grp' | 'cxn' | 'frame' | 'tbl' | 'alt' | 'other' | 'hidden';
  name?: string;
  x?: number;
  y?: number;
  w?: number;
  h?: number;
  rot?: number;
  fh?: boolean;
  fv?: boolean;
  geom?: Geom;
  fill?: Fill;
  line?: Line | null;
  img?: string;
  crop?: [number, number, number, number];
  text?: Text;
  ph?: string;
  txbox?: boolean;
  kids?: Shape[];
  tbl?: Table;
  what?: string;
}

export interface SlideData {
  bg: Fill;
  behind: Shape[];
  shapes: Shape[];
  notes: string;
  layout: string;
  hidden: boolean;
}

export interface View {
  rev: number;
  size: [number, number];
  slides: { id: string; rev: number }[];
  layouts: { path: string; name: string; master: number }[];
  data: Record<string, SlideData>;
}
