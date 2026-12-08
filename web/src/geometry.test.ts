import { describe, expect, it } from 'vitest';
import { custom, outline, preset } from './geometry';

describe('geometry', () => {
  it('draws presets in the box', () => {
    expect(preset('rect', 10, 20)[0].d).toBe('M0,0H10V20H0Z');
    expect(preset('triangle', 10, 20)[0].d).toBe('M5,0L10,20L0,20Z');
    expect(preset('line', 10, 0)[0].fill).toBe(false);
    expect(preset('roundRect', 100, 50, { adj: 50000 })[0].d).toContain('A25,25');
    // Unknown presets fall back to a rectangle; nothing from the name reaches the path.
    expect(preset('url(x)', 10, 10)[0].d).toBe('M0,0H10V10H0Z');
  });

  it('points arrows the way their names say', () => {
    const right = preset('rightArrow', 100, 50)[0].d;
    const left = preset('leftArrow', 100, 50)[0].d;
    expect(right).toContain('L100,25');
    expect(left).toContain('L0,25');
    expect(preset('downArrow', 50, 100)[0].d).toContain('L25,100');
  });

  it('scales custom paths and ignores non-numbers', () => {
    const [o] = custom([{ w: 10, h: 10, fill: true, stroke: false, cmds: [['M', 0, 0], ['L', 10, 0], ['L', 'x' as unknown as number, 10], ['Z']] }], 100, 50);
    expect(o.d).toBe('M0,0L100,0L0,50Z');
    expect(o.stroke).toBe(false);
    expect(outline(undefined, 1, 1)[0].d).toBe('M0,0H1V1H0Z');
  });
});
