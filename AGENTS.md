# Working on pptx-base

pptx-base is a slide editor that opens real `.pptx` files, edits them, and
saves them with everything unedited intact. This file is the guide for anyone
changing it, human or agent. [ROADMAP.md](ROADMAP.md) lists what's missing;
update it when you finish or find something.

## Layout

```
engine/            Rust (stable, edition 2021). Deps: miniz_oxide, quick-xml only.
  src/xml.rs         Element tree with byte spans, escaping, relationships
  src/zip.rs         Zip reader/writer; copies unchanged entries' compressed bytes verbatim
  src/package.rs     Adding, replacing and dropping parts with their relationships and content types
  src/el.rs          One element's attributes and children, set in the schema's order
  src/color.rs       Theme colours, the colour map, colour modifiers
  src/text.rs        Text bodies: paragraphs, runs, breaks, fields; edits; unedited paragraphs kept
  src/shape.rs       Shape-tree items; position, fill and outline edits
  src/pres.rs        Import (follows relationships; never assumes part names), export, notes
  src/ops.rs         Every change as versioned JSON with its undo, snapshots (docs/operations.md)
  src/rebase.rs      Moving one person's operations past another's, for co-editing
  src/cmd.rs         Editor commands (typing, formatting, shapes, slides, notes) built from ops
  src/view.rs        The JSON the editor draws: inheritance, styles and colours resolved
  src/template.rs    The blank presentation, new slides and notes
  src/ffi.rs         WebAssembly interface (hand-rolled bytes + JSON, no wasm-bindgen)
  tests/             One file per area; fixtures/ holds .pptx files and make_fixtures.py
web/               TypeScript + Vite, no framework
  src/main.ts        Sorter, canvas (select, move, resize, edit text), ribbon, notes, undo, open/save
  src/engine.ts      Wrapper over the WebAssembly exports
  src/render.ts      View JSON → DOM; src/geometry.ts preset and custom shape outlines
  src/caret.ts       DOM ↔ text positions; src/drag.ts move and resize arithmetic
  src/present.ts     Present mode; src/history.ts undo stack; src/embed.ts the embedding protocol and sync tunnel
  src/sync.ts        Co-editing client (protocol.ts messages), over a transport the host gives
  src/safe.ts        The last check on file values reaching CSS, SVG or the DOM
  public/_headers    Security headers for the deployed editor (strict CSP)
docs/embedding.md  The host protocol (identical in every base editor; change all copies together)
docs/operations.md Operations, commands and how concurrent operations rebase
docs/collaboration.md  Co-editing: the session, the client, ids, undo, drift
```

## Commands

From `web/`:

```bash
npm run dev       # builds the engine to WebAssembly, serves http://127.0.0.1:5220
npm test          # Rust tests
npm run test:web  # TypeScript unit tests (Vitest; builds the engine first)
npm run build     # type-check and build web/dist
```

pptx-base deploys nothing itself: `web/dist` is static files. Sharing, storage
and the co-editing session are the host's
([docs/collaboration.md](docs/collaboration.md) says what the session does).

From `engine/`: `cargo clippy --all-targets -- -D warnings` must pass.
`engine/tests/converge.rs` makes random concurrent edits from two people
and requires every order to give the same presentation; `SEEDS=6000 MAXN=10`
(with `LIST=1`, `SEED=n`) runs it harder. Run it after changing operations,
commands or `rebase.rs`.
`PPTX_BASE_FILES=<folder> cargo test --release --test external -- --ignored --nocapture`
runs every `.pptx` in a folder and reports each one: refused with an
error, or opened, saved unchanged, edited, reopened and undone. Panics,
hangs and anything else fail the run. Apache POI's `test-data/slideshow`
(Apache-2.0, includes fuzzed files) is a good collection; run it before
changing import or export. CI (`.github/workflows/ci.yml`) runs clippy, the Rust
tests, Vitest and the build; actions are pinned to commits and Dependabot
keeps them current.

## Rules

- **Every feature lands with tests.** Engine behaviour in Rust; anything that
  touches files gets fixture tests that re-import what was written.
- **Fidelity is the product.** Export returns the source bytes when nothing
  changed and rewrites only changed parts. Slides are kept as XML text that
  operations splice, so untouched shapes and paragraphs are written as read;
  `exporting_an_unedited_file_returns_it_unchanged` and
  `editing_then_undoing_returns_the_file_unchanged` must always pass.
  Content the engine doesn't model stays as opaque XML, never dropped.
- **Follow relationships**, never part names or the `p:`/`a:` prefixes.
- **Every edit is an operation** (`ops.rs`): JSON with a version, applied with
  its undo returned, carrying any ids it creates so every copy agrees. New
  editing features are commands (`cmd.rs`) built from operations; add an
  operation only when none fits, with JSON, apply, undo and rebase rules
  (`rebase.rs`), and a place in `random_command` in `tests/converge.rs`.
- **Untrusted input:** files, operations and embedding messages are hostile
  until checked. Snapshots in operations go through the same parser as
  files. Strings reach the DOM only as text; colours, fonts, numbers and
  names are checked in the engine (`view.rs`) and again in the editor
  (`safe.ts`). Don't add inline scripts: the deployed CSP forbids them.
- **Dependencies:** keep the toolchain and packages current; add new ones
  only when they earn their place.
- Comments say why, not what. Write for a reader new to the code.

## Checking in a browser

The editor keeps the open presentation in IndexedDB (`pptx-base`, store
`docs`); use a separate browser profile or origin for tests, or expect it
replaced. The dev server serves the engine's fixtures at
`/__fixtures/<name>.pptx`: open one by setting `#picker`'s files from a
`DataTransfer` and dispatching `change`. Avoid real downloads in automated
checks: intercept `HTMLAnchorElement.prototype.click`. Dev builds expose
`window.pptxBase` (engine, view, selection). Text editing listens for key
and `beforeinput` events, so drive it with real key presses, not inserted text.

## Fixtures

`engine/tests/fixtures/make_fixtures.py` (standard library only) writes the
`.pptx` fixtures in the XML shapes presentation software writes. Zip
timestamps are fixed, so regenerating changes only what the script changed.
