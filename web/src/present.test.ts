import { describe, expect, it } from 'vitest';
import { nextShown } from './present';

describe('present mode', () => {
  it('skips hidden slides and stops at the ends', () => {
    const hidden = [false, true, false, true];
    expect(nextShown(hidden, 0, 1)).toBe(2);
    expect(nextShown(hidden, 2, 1)).toBe(2);
    expect(nextShown(hidden, 2, -1)).toBe(0);
    expect(nextShown(hidden, 0, -1)).toBe(0);
  });
});
