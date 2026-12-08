# Co-editing

How several people edit one presentation at once. It is the sibling
spreadsheet's design (xlsx-base, `docs/collaboration.md`) with this
engine's operations; `docs/operations.md` says how they rebase.

pptx-base runs no server of its own. The host runs the session (one per
shared presentation), checks who may connect, and carries the editor's
messages through the embed protocol's sync tunnel (`docs/embedding.md`), so
the editor itself opens no connections. This doc is what that session must
do.

## The pieces

- **The shared file.** Sharing uploads the presentation's file (`PUT
  …/baseline`); every editor opens that file, and every operation and
  snapshot applies on top of it. Exports keep what nobody edited.
- **The session** (the host's) gives each batch of operations a sequence
  number, rebases a batch over the ones others sent since it was made,
  applies it to its own copy (refusing what doesn't apply), logs it and
  sends it to everyone. The one built with this protocol snapshots every 500
  batches and keeps its log in SQLite and the shared file in object storage.
- **The client** (`web/src/sync.ts`) applies its own edits at once and keeps
  them as pending until the session confirms them. When someone else's
  batch arrives it rebases pending over it and applies the rebased version.
  One batch is in flight at a time; edits typed meanwhile go in the next.
- **Messages** are `web/src/protocol.ts`: hello and welcome (the batches
  missed, or a snapshot), batches, acknowledgements and rejections, presence
  (each person's slide, selected shapes and name), and drift checks.

## Ids

New slides carry their ids in the operations that make them, and new
shapes their `cNvPr` ids. While shared, each copy mints both from its own
range (`setSite`, a random 31-bit number), so two people adding at once
never make the same id.

## Undo

Each person undoes their own edits. Undo entries hold the operations that
reverse them; when someone else's batch lands, every entry is rebased over
it, so an undo still means the same shapes and slides. An entry whose
slide or shape went is dropped with everything older. Undo goes out as a
new batch like any edit.

## Drift

When edits go quiet, and every 50 batches, the session sends a hash of its
presentation's snapshot. A copy at that sequence number with nothing
pending compares its own, and if they differ asks for a snapshot and
starts again from the session's copy. The randomized test finds no case
that needs it, so it's a backstop.
