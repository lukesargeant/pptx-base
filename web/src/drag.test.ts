import { describe, expect, it } from 'vitest';
import { dropIndex, move, resize } from './drag';

const b = { x: 100, y: 100, w: 200, h: 100 };

describe('drag', () => {
  it('resizes from each handle', () => {
    expect(resize(b, 'se', 10, 20)).toEqual({ x: 100, y: 100, w: 210, h: 120 });
    expect(resize(b, 'nw', 10, 20)).toEqual({ x: 110, y: 120, w: 190, h: 80 });
    expect(resize(b, 'e', 10, 99)).toEqual({ x: 100, y: 100, w: 210, h: 100 });
    expect(resize(b, 'n', 99, -10)).toEqual({ x: 100, y: 90, w: 200, h: 110 });
  });

  it('keeps the aspect ratio from corners and a minimum size', () => {
    expect(resize(b, 'se', 200, 0, true)).toEqual({ x: 100, y: 100, w: 400, h: 200 });
    expect(resize(b, 'nw', -200, 0, true)).toEqual({ x: -100, y: 0, w: 400, h: 200 });
    expect(resize(b, 'e', -500, 0, false, 10)).toEqual({ x: 100, y: 100, w: 10, h: 100 });
  });

  it('moves and places dropped slides', () => {
    expect(move(b, 5.4, -5.6)).toEqual({ x: 105, y: 94, w: 200, h: 100 });
    const tops = [0, 100, 200, 300], hs = [90, 90, 90, 90];
    expect(dropIndex(tops, hs, 10, 3)).toBe(0);
    expect(dropIndex(tops, hs, 250, 0)).toBe(2);
    expect(dropIndex(tops, hs, 1000, 0)).toBe(3);
  });
});
