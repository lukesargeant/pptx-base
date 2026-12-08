// Thin wrapper over the Rust engine's WebAssembly exports (engine/src/ffi.rs).

import type { Done, Op, Pos, View } from './types';

interface Exports {
  memory: WebAssembly.Memory;
  pptx_base_alloc(len: number): number;
  pptx_base_dealloc(ptr: number, len: number): void;
  out_ptr(): number;
  out_len(): number;
  open_pptx(ptr: number, len: number): number;
  new_pres(): number;
  view(since: number): number;
  command(ptr: number, len: number): number;
  apply(ptr: number, len: number): number;
  export_pptx(): number;
  image(ptr: number, len: number): number;
  add_media(hptr: number, hlen: number, dptr: number, dlen: number): number;
  text_of(ptr: number, len: number): number;
  rebase_ops(ptr: number, len: number): number;
  snapshot_ops(): number;
  set_site(site: number): number;
}

export type Rebased = { ok: true; mine: Op[]; theirs: Op[] } | { ok: false; error: string };

export class EngineError extends Error {}

export class Engine {
  private enc = new TextEncoder();
  private dec = new TextDecoder();

  private constructor(private x: Exports) {}

  static async load(url: string): Promise<Engine> {
    const { instance } = await WebAssembly.instantiateStreaming(fetch(url), {});
    return new Engine(instance.exports as unknown as Exports);
  }

  /** From a compiled module, where there's no fetch to stream it (tests in Node). */
  static fromModule(module: WebAssembly.Module): Engine {
    return new Engine(new WebAssembly.Instance(module, {}).exports as unknown as Exports);
  }

  /** Open a .pptx; throws with the engine's reason if it can't. */
  open(bytes: Uint8Array) {
    if (!this.withBytes(bytes, (p, n) => this.x.open_pptx(p, n))) throw new EngineError(this.text());
  }

  newPres() {
    if (!this.x.new_pres()) throw new EngineError(this.text());
  }

  /** The view, with the content of slides changed after `since` (0: all). */
  view(since = 0): View {
    if (!this.x.view(since)) throw new EngineError(this.text());
    return JSON.parse(this.text()) as View;
  }

  /** Run an editor command (engine/src/cmd.rs). */
  command(cmd: Record<string, unknown>): Done {
    return JSON.parse(this.call((p, n) => this.x.command(p, n), JSON.stringify(cmd))) as Done;
  }

  /** Apply operations; returns the operations that undo them. */
  apply(ops: Op[]): Op[] {
    return JSON.parse(this.call((p, n) => this.x.apply(p, n), JSON.stringify(ops))) as Op[];
  }

  /** Apply operations, reporting failure instead of throwing (sync's `apply`). */
  applyChecked(ops: Op[]): { ok: true } | { ok: false; error: string } {
    try {
      this.apply(ops);
      return { ok: true };
    } catch (e) {
      return { ok: false, error: e instanceof Error ? e.message : String(e) };
    }
  }

  /**
   * Co-editing (engine/src/rebase.rs): `mine` as they apply after `theirs`
   * (which the session ordered first), and `theirs` as they apply after `mine`.
   */
  rebaseOps(mine: Op[], theirs: Op[]): Rebased {
    try {
      const r = JSON.parse(this.call((p, n) => this.x.rebase_ops(p, n), JSON.stringify({ mine, theirs }))) as { mine: Op[]; theirs: Op[] };
      return { ok: true, mine: r.mine, theirs: r.theirs };
    } catch (e) {
      return { ok: false, error: e instanceof Error ? e.message : String(e) };
    }
  }

  /** Operations that rebuild the presentation from the file it was opened from. */
  snapshotOps(): Op[] {
    if (!this.x.snapshot_ops()) throw new EngineError(this.text());
    return JSON.parse(this.text()) as Op[];
  }

  /** Mint new slide and shape ids from this copy's own range while co-editing (1 to 2^31). */
  setSite(site: number) {
    if (!this.x.set_site(site >>> 0)) throw new EngineError(this.text());
  }

  /** The presentation as .pptx bytes. */
  export(): Uint8Array {
    if (!this.x.export_pptx()) throw new EngineError(this.text());
    return this.bytes();
  }

  /** A picture for a key from the view, or null if it isn't one a browser shows. */
  image(key: string): { mime: string; bytes: Uint8Array } | null {
    const ok = this.withBytes(this.enc.encode(key), (p, n) => this.x.image(p, n));
    if (!ok) return null;
    const all = this.bytes();
    const nl = all.indexOf(10);
    return { mime: this.dec.decode(all.subarray(0, nl)), bytes: all.slice(nl + 1) };
  }

  /** Add a picture's bytes; returns the id the `add_image` command takes. */
  addMedia(ext: string, bytes: Uint8Array): string {
    const head = this.enc.encode(JSON.stringify({ ext }));
    const hp = this.x.pptx_base_alloc(head.length);
    new Uint8Array(this.x.memory.buffer, hp, head.length).set(head);
    try {
      const ok = this.withBytes(bytes, (p, n) => this.x.add_media(hp, head.length, p, n));
      if (!ok) throw new EngineError(this.text());
      return this.text();
    } finally {
      this.x.pptx_base_dealloc(hp, head.length);
    }
  }

  /** Plain text between two positions in a shape (or table cell). */
  textOf(s: string, i: number, cell: [number, number] | undefined, from: Pos, to: Pos): string {
    return this.call((p, n) => this.x.text_of(p, n), JSON.stringify({ s, i, cell, from, to }));
  }

  private call(f: (ptr: number, len: number) => number, input: string): string {
    const ok = this.withBytes(this.enc.encode(input), f);
    const out = this.text();
    if (!ok) throw new EngineError(out);
    return out;
  }

  private withBytes<T>(bytes: Uint8Array, f: (ptr: number, len: number) => T): T {
    const p = this.x.pptx_base_alloc(bytes.length);
    new Uint8Array(this.x.memory.buffer, p, bytes.length).set(bytes);
    try {
      return f(p, bytes.length);
    } finally {
      this.x.pptx_base_dealloc(p, bytes.length);
    }
  }

  private bytes(): Uint8Array {
    // Memory may have grown during the call, so take a fresh view, and copy.
    return new Uint8Array(this.x.memory.buffer, this.x.out_ptr(), this.x.out_len()).slice();
  }

  private text(): string {
    return this.dec.decode(new Uint8Array(this.x.memory.buffer, this.x.out_ptr(), this.x.out_len()));
  }
}
