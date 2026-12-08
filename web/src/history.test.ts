import { describe, expect, it } from 'vitest';
import { History } from './history';
import type { Op } from './types';

const op = (n: number): Op => ({ v: 1, op: 'move', from: n, to: 0 });
const sel = (n: number) => ({ s: 's1', i: [n] });

describe('history', () => {
  it('merges typing with the same key and undoes newest first', () => {
    const h = new History();
    h.push([op(0)], sel(0), sel(0), 's1/0', 0);
    h.push([op(1)], sel(0), sel(0), 's1/0', 100);
    let applied: Op[] = [];
    expect(h.undo((ops) => ((applied = ops), [op(9)]))).toEqual(sel(0));
    expect(applied).toEqual([op(1), op(0)]);
    expect(h.canUndo()).toBe(false);
    expect(h.canRedo()).toBe(true);
  });

  it('starts a new entry after a pause, another key or a seal', () => {
    const h = new History();
    h.push([op(0)], null, null, 'a', 0);
    h.push([op(1)], null, null, 'a', 5000);
    h.push([op(2)], null, null, 'b', 5100);
    h.seal();
    h.push([op(3)], null, null, 'b', 5200);
    h.push([op(4)], null, null, null, 5300);
    let n = 0;
    while (h.undo(() => []) !== undefined) n++;
    expect(n).toBe(5);
  });

  it('tracks dirtiness through undo, redo and saves', () => {
    const h = new History();
    expect(h.dirty()).toBe(false);
    h.push([op(0)], null, null);
    expect(h.dirty()).toBe(true);
    h.undo(() => [op(5)]);
    expect(h.dirty()).toBe(false);
    h.redo(() => [op(0)]);
    expect(h.dirty()).toBe(true);
    h.markSaved();
    expect(h.dirty()).toBe(false);
    h.push([], null, null);
    expect(h.dirty()).toBe(false);
  });
});
