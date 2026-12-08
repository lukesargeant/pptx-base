# pptx-base

A slide editor that opens real `.pptx` files, edits them, and saves them back
with everything it didn't touch left byte-for-byte as it was. Built from
scratch: a Rust presentation engine compiled to WebAssembly and a plain
TypeScript editor.

![pptx-base in the browser: a festival deck with the slide sorter, a title slide and speaker notes](docs/screenshot.png)

**For builders:** if you're making something that needs a slide editor
inside it (an AI workflow that drafts decks, a report generator with a human
in the loop, a domain tool), pptx-base is a starting point that already
handles masters, layouts, placeholders, themes and the file format. No
framework, two Rust dependencies, and tests for what it does.

**For everyone else:** it runs in the browser, free, with no account. Your
presentation stays in your browser.

## What it does

- **Slides:** a sorter to add slides from the file's layouts, duplicate,
  delete and drag to reorder; slide size (16:9, 4:3).
- **Shapes:** text boxes, preset shapes, lines, pictures, groups and tables;
  select, move, resize, bring to front and send to back; fill and outline
  colour and width.
- **Text:** typing, paragraphs and line breaks in shapes and table cells;
  font, size, bold, italic, underline, strikethrough, colour and alignment.
- **Faithful rendering:** placeholders inherit their place and style from
  the layout and master; theme colours and fonts, bullets and numbering,
  autofit, backgrounds, the master's and layout's own shapes, table styles,
  custom geometry, and the saved drawings of SmartArt and fallback pictures.
- **Speaker notes** and **full-screen present mode** with the arrow keys.
- **Faithful `.pptx`:** import follows the package's relationships; export
  rewrites only the slides you changed, and inside them only the shapes and
  paragraphs you edited. Content pptx-base shows but doesn't edit yet
  (charts, animations, transitions, media, comments) is kept as it was. The
  test suite checks unedited files come back identical.
- **Undo for everything:** every edit is a versioned JSON operation with its
  inverse.
- **Co-editing, through a host:** operations rebase over other people's, so
  a page that embeds the editor can share a presentation and run its session;
  concurrent edits merge (see Hosting below).
- **Embeddable:** a host page can load the editor in an iframe and hand it
  files over [`postMessage`](docs/embedding.md).

See [ROADMAP.md](ROADMAP.md) for what's missing.

## Run it

Needs Rust (stable, with the `wasm32-unknown-unknown` target) and Node 22+.

```bash
rustup target add wasm32-unknown-unknown
cd web && npm install && npm run dev
```

The editor opens on http://127.0.0.1:5220. Tests: `npm test` (engine) and
`npm run test:web` (editor) in `web/`.

## Hosting and co-editing

`web/` builds to static files (`npm run build`, then serve `web/dist` with its
`_headers`; Cloudflare Pages and Netlify read that file, other hosts need the
same headers set their way): the editor works on its own, with no server.

Storage, sharing and co-editing belong to a host page that embeds the editor
([docs/embedding.md](docs/embedding.md)) and owns accounts, storage and who
may open what. Embedded (`?embed=1`), the editor hides Open, Save and New,
opens and saves files over `postMessage`, and syncs a shared presentation through
the host (`web/src/embed.ts`, `web/src/sync.ts`); it opens no connections of
its own. The host runs a session per shared presentation that orders everyone's
edits and merges concurrent ones with the engine;
[docs/collaboration.md](docs/collaboration.md) says what it must do.

Only origins listed at build time may embed the editor or talk to it:

```bash
VITE_EMBED_ORIGINS=https://hub.example npm run build
```

The build writes the same list into the `frame-ancestors` of `_headers`.

## Sibling editors

pptx-base is one of three editors built the same way (a Rust engine in
WebAssembly, a plain TypeScript view, and the same embedding protocol), so a
host page can frame all three alike:

- [xlsx-base](https://github.com/lukesargeant/xlsx-base): spreadsheets (`.xlsx`)
- [docx-base](https://github.com/lukesargeant/docx-base): documents (`.docx`)

## License

[Apache License 2.0](LICENSE): use it, change it and sell what you build,
commercially or not, keeping the license and [NOTICE](NOTICE) with it. It
comes with no warranty, and the contributors aren't liable for how it's used.

pptx-base is independent and not affiliated with Microsoft. If you ship or
sell something built on pptx-base, checking that it doesn't infringe anyone's
copyright, trademarks or other rights (including its name and how closely it
resembles other presentation software) is your responsibility. See
[NOTICE](NOTICE).

## Working on it

See [CONTRIBUTING.md](CONTRIBUTING.md) to send a change and
[SECURITY.md](SECURITY.md) to report a vulnerability.
[AGENTS.md](AGENTS.md) is the guide for contributors, human or AI: the layout,
the commands and the rules that keep files faithful.
[docs/operations.md](docs/operations.md) describes the operations and
[docs/collaboration.md](docs/collaboration.md) the co-editing protocol.
