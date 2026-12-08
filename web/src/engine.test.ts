// The WebAssembly build through the wrapper the editor uses (npm run test:web
// builds it first).
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { Engine, EngineError } from './engine';

const fixture = (name: string) => new Uint8Array(readFileSync(resolve(__dirname, '../../engine/tests/fixtures', name)));
let engine: Engine;

beforeAll(() => {
  engine = Engine.fromModule(new WebAssembly.Module(readFileSync(resolve(__dirname, '../public/pptx_base_engine.wasm'))));
});

describe('engine over WebAssembly', () => {
  it('opens, shows and exports an unedited file unchanged', () => {
    const src = fixture('rich.pptx');
    engine.open(src);
    const v = engine.view();
    expect(v.slides.length).toBe(4);
    expect(v.layouts.map((l) => l.name)).toContain('Title and Content');
    expect(engine.export()).toEqual(src);
  });

  it('runs commands, undoes them, and keeps the file intact', () => {
    const src = fixture('rich.pptx');
    engine.open(src);
    const v = engine.view();
    const s = v.slides[0].id;
    const done = engine.command({ cmd: 'insert', s, i: 0, from: { p: 0, o: 0 }, to: { p: 0, o: 0 }, text: 'The ' });
    expect(done.sel?.caret).toEqual({ p: 0, o: 4 });
    const v2 = engine.view(v.rev);
    expect(v2.data[s].shapes[0].text?.paras[0].runs[0].t).toBe('The Harbour Lights Festival');
    expect(engine.export()).not.toEqual(src);
    const redo = engine.apply(done.undo);
    expect(engine.export()).toEqual(src);
    engine.apply(redo);
    expect(engine.textOf(s, 0, undefined, { p: 0, o: 0 }, { p: 0, o: 11 })).toBe('The Harbour');
  });

  it('serves pictures, adds them, and refuses bad input with reasons', () => {
    engine.open(fixture('rich.pptx'));
    const v = engine.view();
    const pic = v.data[v.slides[1].id].shapes.find((x) => x.kind === 'pic')!;
    expect(engine.image(pic.img!)?.mime).toBe('image/png');
    expect(engine.image('nope#rId1')).toBeNull();
    const media = engine.addMedia('png', engine.image(pic.img!)!.bytes);
    expect(engine.command({ cmd: 'add_image', s: v.slides[0].id, media, x: 0, y: 0, w: 914400, h: 914400 }).ops.length).toBe(1);
    expect(() => engine.open(new Uint8Array([1, 2, 3]))).toThrow(EngineError);
    expect(() => engine.command({ cmd: 'nope' })).toThrow(/unknown command/);
    expect(() => engine.addMedia('exe', new Uint8Array([1]))).toThrow(/isn't supported/);
    // The presentation is still the one that was open.
    expect(engine.view().slides.length).toBe(4);
  });

  it('starts blank presentations', () => {
    engine.newPres();
    const v = engine.view();
    expect(v.slides.length).toBe(1);
    expect(v.layouts.length).toBe(6);
    expect(v.data[v.slides[0].id].shapes[0].text?.prompt).toBe('Click to add title');
  });
});
