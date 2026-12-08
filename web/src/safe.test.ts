import { describe, expect, it } from 'vitest';
import { color, fontStack, num, oneOf } from './safe';

describe('safe values', () => {
  it('accepts only hex colours', () => {
    expect(color('FF0000')).toBe('#FF0000');
    expect(color('FF0000', 0.5)).toBe('rgba(255, 0, 0, 0.5)');
    expect(color('red')).toBeNull();
    expect(color('FF0000;background:url(x)')).toBeNull();
    expect(color(undefined)).toBeNull();
  });

  it('quotes plain font names and drops the rest', () => {
    expect(fontStack('Georgia')).toMatch(/^"Georgia", .*serif$/);
    expect(fontStack('Courier New')).toContain('monospace');
    expect(fontStack('x"; color: red')).not.toContain('color');
    expect(fontStack(undefined)).toContain('sans-serif');
  });

  it('bounds numbers and picks known values', () => {
    expect(num(5, 0, 10, 1)).toBe(5);
    expect(num(Infinity, 0, 10, 1)).toBe(1);
    expect(num('5', 0, 10, 1)).toBe(1);
    expect(oneOf('ctr', ['l', 'ctr'] as const, 'l')).toBe('ctr');
    expect(oneOf('x;y', ['l', 'ctr'] as const, 'l')).toBe('l');
  });
});
