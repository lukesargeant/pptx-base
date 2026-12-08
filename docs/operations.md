# Operations

Every change to a presentation is an operation: a JSON object the engine
applies, returning the operations that undo it. The editor's undo stack
holds those; a co-editing session orders them, and `rebase`
(`engine/src/rebase.rs`) moves one person's past another's so every copy
ends up the same. Every operation carries `"v": 2`; an engine refuses
versions it doesn't know.

Slides have ids (`"s3"`) that stay the same while a presentation is open;
operations that add slides carry the new ids, so applying the same
operations to two copies gives the same presentation. Slides are placed
after another slide's id, never at an index. While co-editing, each copy
mints slide ids and new shapes' `cNvPr` ids from its own range
(`set_site`), so two people adding at once never make the same id. Shapes are addressed
by their index among the items of the slide's shape tree (`p:spTree`).
Positions in text are `{ "p": paragraph, "o": offset }`, offsets in UTF-16
code units; a line break, field or other item counts as one.

## The operations

| op       | fields                         | does |
|----------|--------------------------------|------|
| `shape`  | `s`, `i`, `xml`                | replaces shape `i` of slide `s` with one element of XML |
| `shapes` | `s`, `at`, `del`, `ins: xml[]` | replaces `del` shapes at index `at`; each inserted item may start with the whitespace before it |
| `slides` | `after`, `del: id[]`, `ins: Snap[]` | removes slides `del` and puts `ins` right after slide `after` (null: first) |
| `move`   | `s`, `after`, `was`            | moves slide `s` to right after `after`; `was` is the slide it followed (null: first) |
| `notes`  | `s`, `xml`                     | replaces slide `s`'s notes slide (`""` removes it) |
| `size`   | `cx`, `cy`                     | the slide size in EMU |
| `deck`   | `slides: Snap[]`               | snapshots only: every slide, replacing what's there |

A `Snap` is `{ "id", "xml", "layout", "rels": [{ "id", "type", "target", "ext"? }], "notes", "part"? }`:
a slide's XML, its layout's part, its relationships (internal targets must be
parts of the opened file), its notes slide XML, and, when restoring a deleted
slide, the part it came from. Snapshots are parsed exactly as files are, so
they're no more trusted than files; XML restored unchanged writes back byte
for byte.

Applying a list of operations is atomic: if one fails, the ones before it
are undone. A snapshot (`snapshot_ops`) rebuilds a presentation from the
file it was opened from: `size`, then `deck`.

## Concurrent edits

`rebase(mine, theirs)` returns mine as they apply after theirs (which the
session ordered first) and theirs as they apply after mine. A shape is the
unit, as in other presentation software:

- Two edits to one shape at once (typing, moving, formatting): the later in
  the session's order wins, as a whole shape. Edits to different shapes,
  slides or notes all stand.
- Shapes are a list per slide: inserts and deletes shift each other's
  indices, an edit to a shape someone deleted goes, and shapes inserted
  inside a range someone deletes survive.
- Slides are placed after an id. Slides put in one place at once: the
  earlier in order goes first. Something placed after a slide someone moved
  lands where that slide was (`was`). Two moves of one slide: the later
  stands. Removing a slide wins over edits on it.
- Notes and the slide size: the later wins.

`engine/tests/converge.rs` checks this with random edits from two people:
the session's order and each person's must give the same presentation.


## Commands

The editor doesn't build operations itself. It sends commands, and the
engine turns them into operations (`engine/src/cmd.rs`) and returns
`{ ops, undo, sel }`, where `sel` is `{ s, i: [...], cell?, caret? }` or null.

| cmd          | fields |
|--------------|--------|
| `add_slide`  | `at?`, `layout?` (a layout's part) |
| `dup_slide`  | `s` |
| `del_slide`  | `s` (the last slide can't be deleted) |
| `move_slide` | `s`, `to` |
| `xfrm`       | `s`, `items: [{ i, x, y, w, h }]` in EMU |
| `insert`     | `s`, `i`, `cell?: [r, c]`, `from`, `to`, `text` — replaces the range; `\n` starts a paragraph, `\v` is a line break |
| `delete`     | `s`, `i`, `cell?`, `from`, `to` |
| `format`     | `s`, `i` (one, with `from`/`to`) or `i: [...]` (whole shapes), `cell?`, `set`: `b`, `i`, `u`, `s`, `sz` (hundredths of a point), `color`, `font`; null removes |
| `para`       | like `format`, `set`: `algn` (`l`, `ctr`, `r`, `just`) |
| `add_shape`  | `s`, `kind` (`text`, `line` or a preset such as `roundRect`), `x`, `y`, `w`, `h` |
| `add_image`  | `s`, `media` (from `add_media`), `x`, `y`, `w`, `h`, `name?` |
| `del_shapes` | `s`, `i: [...]` |
| `dup_shapes` | `s`, `i: [...]` |
| `style`      | `s`, `i: [...]`, `fill?` (hex or `none`), `line?` (hex or `none`), `lineW?` (EMU) |
| `order`      | `s`, `i`, `to`: `front`, `back`, `forward`, `backward` |
| `notes`      | `s`, `text` |
| `size`       | `cx`, `cy` |
