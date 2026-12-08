# Roadmap

What works is in the [README](README.md). This file lists what's missing,
roughly in the order people miss it, and notes worth knowing before changing
the areas involved. Update it when you close or find a gap.

## Content kept but not edited

Each is kept intact in files today; none is editable yet.

- **Charts.** Shown as a labelled box; their parts are kept. Charts wrapped
  in `mc:AlternateContent` show their fallback picture. Next: draw the
  chart's cached values, then edit its data.
- **SmartArt.** Drawn from the drawing saved with it; the data isn't edited,
  so changes to the text there aren't possible yet.
- **Animations and transitions** (`p:timing`, `p:transition`): kept on their
  slides, not played in present mode, not edited.
- **Media:** video and audio keep their poster picture and parts; they don't
  play.
- **Comments:** legacy and modern comment parts are kept; not shown.
- **Hyperlinks, actions and fields:** kept and shown as text; slide numbers
  show the text saved in the file, not the live number.

## Editing

- Rotating shapes (rotation is shown and kept, not changed); flipping.
- Copy and paste of shapes between slides; grouping and ungrouping; editing
  text inside groups.
- Tables: inserting tables, rows and columns; merging cells.
- Bullets and numbering on and off, indent levels, line spacing.
- Rich paste (HTML in, formatted runs out); copy keeps text only.
- Formatting a collapsed selection applies only to an empty paragraph's mark
  (what's typed next there), not as pending formatting mid-paragraph.
- Slide size changes don't rescale the shapes.
- Hiding slides, sections (kept and updated when slides move, not shown).

## Files

- Opening a password-protected file says so; pptx-base can't decrypt it.
- Checked against Apache POI's 95 test presentations (2026-11): every file
  opens and round-trips or is refused with an error.
- Duplicating a slide shares its charts' and SmartArt's parts with the
  original; presentation software may prefer each slide to own them.
- Duplicated notes that contain pictures keep picture references the new
  notes slide has no relationships for.
- `docProps/app.xml` keeps the slide count it was saved with.
- Several shapes with the same `cNvPr` id are kept as they are; shapes are
  addressed by position, not id.

## Editor

- Fonts the browser lacks fall back to look-alikes, so line breaks can
  differ from the file's own layout; autofit uses the scale saved in the
  file rather than refitting.
- Rotated groups draw their children unrotated; text in vertical shapes is
  shown but editing it is awkward.
- Zoom, rulers, guides, snapping and gridlines; a presenter view.
- Screen readers: shapes are divs without roles beyond the text.
- Touch: dragging works with a pointer; there are no touch-sized handles.

## Collaboration

Co-editing works when a host shares a presentation (docs/collaboration.md):
operations rebase over each other (`engine/src/rebase.rs`, checked by a
randomized convergence test), the host's session orders them, and
each person's undo is rebased over others' edits. Missing:

- Pictures in shared presentations: their bytes don't travel in
  operations, so inserting one is refused while shared.
- Two people typing in one shape at once: the later edit wins as a whole
  shape (text and all), so the other's typing in that shape goes. Merging
  text inside a shape, as docx-base does in paragraphs, is the next step.
- A viewer role.

## Desktop presentation software checks

Not yet done: open exports with edits (typed text, new slides from layouts,
duplicated and deleted slides, new notes, inserted pictures and shapes) in
desktop presentation software and record here which version opened them
without a repair prompt.
