// The last check before file values reach CSS, SVG or the DOM: the engine
// already limits them (view.rs), and these limit them again, so a bug in
// one layer doesn't become markup or style injection.

const HEX = /^[0-9A-Fa-f]{6}$/;
const FONT = /^[A-Za-z0-9 ._-]{1,64}$/;

/** `#RRGGBB`, or `rgba(…)` when partly transparent; null for anything else. */
export function color(v: string | undefined, a?: number): string | null {
  if (!v || !HEX.test(v)) return null;
  if (typeof a === 'number' && Number.isFinite(a) && a >= 0 && a < 1) {
    const n = parseInt(v, 16);
    return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${Math.round(a * 1000) / 1000})`;
  }
  return `#${v}`;
}

const SERIF = /times|cambria|georgia|garamond|book|palatino|minion|serif|baskerville|didot|constantia/i;
const MONO = /courier|consol|mono|menlo|code/i;

/** A CSS font stack for a font name from the file: the name, if it's plain, then look-alikes. */
export function fontStack(name: string | undefined): string {
  const generic = name && MONO.test(name) ? 'ui-monospace, Menlo, monospace' : name && SERIF.test(name) ? 'Georgia, "Times New Roman", serif' : 'system-ui, -apple-system, "Segoe UI", Helvetica, Arial, sans-serif';
  const metric = name === 'Calibri' ? '"Carlito", ' : name === 'Cambria' ? '"Caladea", ' : '';
  return name && FONT.test(name) ? `"${name}", ${metric}${generic}` : generic;
}

/** A finite number within bounds, else the fallback. */
export function num(v: unknown, lo: number, hi: number, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) && v >= lo && v <= hi ? v : fallback;
}

/** One of the known values, else the fallback. */
export function oneOf<T extends string>(v: unknown, allowed: readonly T[], fallback: T): T {
  return typeof v === 'string' && (allowed as readonly string[]).includes(v) ? (v as T) : fallback;
}

/** MIME types a picture may be shown as. */
export const IMAGE_MIME = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/bmp']);

/** EMU per CSS pixel at 96 dpi. */
export const EMU = 9525;
