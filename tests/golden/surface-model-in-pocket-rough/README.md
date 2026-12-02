# Golden case: surface-model-in-pocket-rough

Captured from PureCutCNC commit `2ebab10e5e17c48281ff96805d5e936af135cb58` with
`tools/parity/capture.ts --case surface-model-in-pocket-rough --post grblhal`.

- Source: `tools/parity/cases/surface-model-in-pocket-rough.camj` (PureCutCNC project format v3.2, units mm)
- Post-processor: PureCutCNC builtin `grblhal`
- Operations: `op6792441` (rough_surface)
- Header date frozen to 2026-01-01 by the capture script.
- Tolerance, as tested (`surface_model_in_pocket_rough`): the levels
  are the same 5 heights, to 10⁻⁴ mm, down to the Pocket's floor and
  what is left above it (13.716 mm). At each, both programs cut one
  ring round the boss that stands above the floor (DreamCarve's
  envelope under a Pocket is the model's section at the floor, as
  PureCutCNC's is). Every point of PureCutCNC's cuts, sampled every
  0.25 mm, is within **0.02 mm** of DreamCarve's ring (measured
  0.0188): each program rings its own thinned section of the boss, and
  thinning may move a section 0.0159 mm for this cutter, which each
  pays for by standing off; the bound is twice that, rounded down to
  what was measured. PureCutCNC cuts the ring in twelve pieces with
  gaps between them, 120 to 146 mm of path a level: the band it cuts in
  is 0.001 mm wide and breaks up. DreamCarve cuts the whole ring
  (192 mm, out and back), so its cuts are within **2.2 mm** of
  PureCutCNC's along the ring (measured 2.129, half the widest gap),
  and nowhere off it.
- DreamCarve project:
  `tests/golden/surface-model-in-pocket-rough/dreamcarve.dcv`. The
  stock, tool and Surface Rough of `surface-block-rough`; the model
  from Z 0 to 19.05 mm. The fixture's `subtract` feature "Rect 3"
  (0.25 to 3.75 × 0.25 to 2.75 in, from the top down to 0.5 in) is a
  Pocket 6.35 mm deep on a rectangle of that size, which contains the
  model and so raises the rough's floor to 12.7 mm (phase 7 design,
  "The boundary, the floor and kept material"). The Pocket is in the
  project for that; only the rough is compared. The `add` feature
  "Rect 2", which holds the model at full stock height, is simply
  stock.
- The `.camj` is PureCutCNC's own fixture
  `src/engine/test-fixtures/model-in-pocket.camj` with every operation but
  the Surface Rough removed and `meta.created` and `meta.modified`
  frozen, **converted to millimetres** (every length × 25.4, the
  tool and the operation's values with it, `stl.scale` 25.4): upstream's
  thinning tolerance and its 0.001 margins are in project units, so in
  the inch fixture they were 25.4 times DreamCarve's, which moved its
  wall ring 0.058 mm; in millimetres the wall rings agree to 0.0001 mm.
  Turned off on the operation, as the Pocket cases turn them
  off, since DreamCarve's clearing has none of them:
  `roundOutsideCorners`, `roundLinkCorners`, `cleanWallCorners`, and the
  slot-feed reduction (`pocketSlotFeedPercent: 100`); `entryStrategy` is
  `plunge`. The file is written compact: it embeds the model's mesh.
- The model in the `.dcv` is the fixture's mesh as PureCutCNC's own
  generators cut it, written by `tools/parity/mesh-export.ts` (Y
  negated, the work origin at the stock's
  bottom-left corner) and imported with `dreamcarve init --units mm`;
  its plan transform is the identity and its bottom is at Z 0.
- Frame of `toolpath.json`: PureCutCNC's internal one, millimetres,
  Y-down with the origin's Y at 76.2 mm. A point maps to DreamCarve's
  project space as `x`, `76.2 − y`, `z`.
- **Compared at the toolpath, and the levels at the program.**
  `crates/dc-cam/tests/surface_golden.rs` compares `toolpath.json` with
  `dc_cam::generate_surface_rough`'s toolpath, with what is and is not
  matched above. `crates/dc-gcode/tests/golden.rs` writes DreamCarve's
  own program for the case through the whole safety pass (S23 to S25
  among its rules) and holds it to `program.nc` in what the two share
  exactly, the levels cut at
  (`surface_rough_cases_cut_at_the_golden_levels`).

Files: `program.nc` is the emitted G-code; `toolpath.json` is the
key-sorted toolpath per operation in PureCutCNC's internal (Y-down) frame.
