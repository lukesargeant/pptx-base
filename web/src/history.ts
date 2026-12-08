// Undo and redo over operations. Each entry holds the operations that undo
// it; undoing applies them and keeps what the engine returns as the redo.
// Typing (in a shape or the notes) coalesces into one entry.

import type { Op, Sel } from './types';

export interface Entry {
  undo: Op[];
  redo: Op[];
  before: Sel | null;
  after: Sel | null;
  /** Entries with the same merge key, close in time, become one (typing). */
  key: string | null;
  at: number;
  /** Identifies the presentation state this entry leads to. */
  state: number;
}

export class History {
  private done: Entry[] = [];
  private undone: Entry[] = [];
  private next = 1;
  /** The state id of the saved file (0: as opened). */
  private saved = 0;

  constructor(private merge_ms = 1500) {}

  /** Record an edit: `undo` reverses it. */
  push(undo: Op[], before: Sel | null, after: Sel | null, key: string | null = null, now = Date.now()) {
    if (!undo.length) return;
    this.undone = [];
    const last = this.done[this.done.length - 1];
    if (key && last && last.key === key && now - last.at < this.merge_ms && last.state !== this.saved) {
      // Newest first: this edit's undo runs before the earlier one's.
      last.undo = [...undo, ...last.undo];
      last.after = after;
      last.at = now;
      return;
    }
    this.done.push({ undo, redo: [], before, after, key, at: now, state: this.next++ });
  }

  /** Stop the current typing entry growing (the selection moved, say). */
  seal() {
    const last = this.done[this.done.length - 1];
    if (last) last.key = null;
  }

  /** Undo the newest entry with `apply` (which returns the redo); returns the selection to restore. */
  undo(apply: (ops: Op[]) => Op[]): Sel | null | undefined {
    const e = this.done.pop();
    if (!e) return undefined;
    e.redo = apply(e.undo);
    this.undone.push(e);
    return e.before;
  }

  redo(apply: (ops: Op[]) => Op[]): Sel | null | undefined {
    const e = this.undone.pop();
    if (!e) return undefined;
    e.undo = apply(e.redo);
    e.key = null;
    this.done.push(e);
    return e.after;
  }

  canUndo() {
    return this.done.length > 0;
  }

  canRedo() {
    return this.undone.length > 0;
  }

  private state() {
    return this.done.length ? this.done[this.done.length - 1].state : 0;
  }

  /** Whether the presentation differs from the last save (or from opening). */
  dirty() {
    return this.state() !== this.saved;
  }

  markSaved() {
    this.saved = this.state();
    this.seal();
  }

  /**
   * Someone else's edit landed (co-editing): move every entry's undo past it
   * with `over`, so undo still means the same shapes and slides. An entry
   * that can't be moved (`over` returns null: what it touched went) goes,
   * with everything older, which may depend on it. Redo goes: it was made
   * before their edit.
   */
  rebase(over: (undo: Op[]) => Op[] | null) {
    this.undone = [];
    for (let i = this.done.length - 1; i >= 0; i--) {
      const moved = over(this.done[i].undo);
      if (!moved) {
        this.done.splice(0, i + 1);
        break;
      }
      this.done[i].undo = moved;
      this.done[i].key = null;
    }
  }

  clear() {
    this.done = [];
    this.undone = [];
    this.saved = 0;
  }
}
