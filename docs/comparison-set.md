# Comparison set: StitchForge vs professional digitizing

A small set of Tim's own artwork, digitized by a professional, used as the
yardstick for StitchForge's automatic translation. Each piece is kept as the
same SVG that StitchForge reads plus the digitizer's stitch files, so the two
can be laid over each other and measured.

## The set

| # | Level | What it should exercise |
|---|-------|-------------------------|
| 1 | Simple | 2–3 colours, one large fill, block lettering about 10 mm tall, a plain outline |
| 2 | Moderate | 4–6 colours, overlapping shapes, a satin border, lettering at 6–8 mm, a few thin detail lines (around 0.5–1 mm) |
| 3 | Moderate | Organic shapes (an animal or plant), turning satin, fills at different angles, small gaps between colours |
| 4 | Complex | 8+ colours, fine hairlines and pen-and-ink style detail, small text (5 mm caps), shading done with layered colours |
| 5 | Complex | Dense illustration with many small pieces in one colour, long thin strokes, sharp points and narrow columns |
| 6 | Complex (optional) | A piece meant for a cap or for appliqué/twill, so the cap sewing order or appliqué stages can be compared |

Keep each piece to one final size (for example 3.5" / 89 mm wide for a left
chest, 10" / 254 mm for a back) and say it in the brief.

## What goes to the digitizer

- The artwork as **SVG** (and a PNG or PDF for them to look at).
- Final size, fabric (pique polo is a good default) and thread weight (40 wt).
- The colour list in sewing order, with thread codes if you have chosen them.
- A note that they should digitize it the way they would for a paying job,
  with no special effort to match the vector exactly.

## What to ask back

- **PES and DST** for each piece (PES keeps the thread colours; DST is what
  most machines run).
- Their production sheet or colour sequence, if they make one.
- Any notes on choices they made: underlay, pull compensation, which details
  they dropped or changed and why.
- **Their EMB working file** for each piece, plus written permission to
  study it for building StitchForge's EMB importer (files only, under the
  rules in `emb-clean-room.md`). The EMB shows the choices behind the
  stitches: object types, density, underlay and compensation.
- **Written permission** to use the files for internal testing and
  benchmarking of StitchForge. The art is Tim's; the stitch files are the
  digitizer's work, so they are not shipped, published or used as examples
  without a separate OK.

## Folder layout

```
comparison-set/
  01-simple/
    art.svg          the exact file sent to the digitizer
    pro.pes          their files
    pro.dst
    pro.emb          their working file (studied only under the clean-room rules)
    notes.txt        size, fabric, thread, what they said
  02-moderate/
  ...
```

Keep this folder outside the public repository (the digitizer's files are not
ours to publish).

## Running the comparison

```
stitchforge compare comparison-set/01-simple/art.svg comparison-set/01-simple/pro.pes -o reports/01
```

StitchForge translates the SVG at the pro file's width, then writes
`compare.html` with both previews, an overlay picture and these numbers:

- **Size** of each, and how much ours was scaled to line up.
- **Stitches, trims, stops, jumps, thread used** — the production cost.
- **Stitch lengths**: share of very short (<1 mm) and long (>7 mm) stitches.
- **Coverage**: area both sew, area the pro file covers that ours leaves bare,
  area ours sews that the pro file doesn't.
- **Direction**: share of the shared area where the stitches run within 20°
  of the pro file's direction (compared over 1 mm patches).

Overlay colours: grey = both, same direction; red = both, but the stitches
run another way; blue = only the pro file; orange = only StitchForge.

A stitch file can be compared against another stitch file too (for example a
StitchForge export that was edited by hand): pass it in place of the SVG.

## How the results are used

1. Run all pieces after every engine change; keep the reports by version so
   progress shows over time.
2. Look first at blue areas (detail StitchForge dropped) and red areas (fill
   or satin direction the digitizer chose differently), then at trims and
   stitch count (production cost).
3. When the digitizer's notes explain a choice (a hairline sewn as a run, a
   satin split, a detail dropped), turn it into a rule and add a test.
