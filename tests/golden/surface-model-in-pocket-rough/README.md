# Golden case: surface-model-in-pocket-rough

Captured from PureCutCNC commit `2ebab10e5e17c48281ff96805d5e936af135cb58` with
`tools/parity/capture.ts --case surface-model-in-pocket-rough --post grblhal`.

- Source: `tools/parity/cases/surface-model-in-pocket-rough.camj` (PureCutCNC project format v3.2, units inch)
- Post-processor: PureCutCNC builtin `grblhal`
- Operations: `op6792441` (rough_surface)
- Header date frozen to 2026-01-01 by the capture script.
- Tolerance, as tested (`surface_model_in_pocket_rough`): the levels
  are the same 5 heights, to 10⁻⁴ mm, down to the Pocket's floor and
  what is left above it (13.716 mm). Every point of PureCutCNC's cuts,
  sampled every 0.25 mm, is within 0.1 mm of a DreamCarve cut at the
  same level. The reverse does not hold, and the strict comparison
  (`surface_model_in_pocket_rough_strict`) is ignored with this
  reason: **DreamCarve clears round the model's whole outline,
  PureCutCNC only round what of the model stands above the pocket's
  floor.** The model is a plate with a boss; the plate's top (7.62 mm)
  is under the floor (12.7 mm). PureCutCNC takes its envelope from the
  model's section at the floor, the boss, and cuts one ring round it:
  about 150 mm a level. DreamCarve takes it from the model's stored
  outline, the plate, and clears the stock over the plate round the
  boss: about 3 960 mm a level, none of it below the floor or into the
  model. An envelope from the section at the floor is PureCutCNC's
  later refinement (its issue #821) and is not in DreamCarve's design;
  it is the maintainer's to settle. The 0.1 mm is what the ring round
  the boss differs by, not yet explained.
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
  frozen. Turned off on the operation, as the Pocket cases turn them
  off, since DreamCarve's clearing has none of them:
  `roundOutsideCorners`, `roundLinkCorners`, `cleanWallCorners`, and the
  slot-feed reduction (`pocketSlotFeedPercent: 100`); `entryStrategy` is
  `plunge`. The file is written compact: it embeds the model's mesh.
- The model in the `.dcv` is the fixture's mesh as PureCutCNC's own
  generators cut it, written by `tools/parity/mesh-export.ts` (Y
  negated, inches to millimetres, the work origin at the stock's
  bottom-left corner) and imported with `dreamcarve init --units mm`;
  its plan transform is the identity and its bottom is at Z 0.
- Frame of `toolpath.json`: PureCutCNC's internal one, inches, Y-down
  with the origin's Y at 3 in. A point maps to DreamCarve's project
  space as `x_mm = 25.4 · x`, `y_mm = 25.4 · (3 − y)`, `z_mm = 25.4 · z`.
- **Compared at the toolpath, not the program.** DreamCarve writes no
  program for a surface operation until phase 7's slice 12 gives the
  safety pass its material, so `crates/dc-cam/tests/surface_golden.rs`
  compares `toolpath.json` with `dc_cam::generate_surface_rough`'s
  toolpath. Slice 12 switches the case to `program.nc` in
  `crates/dc-gcode/tests/golden.rs`, where it is listed in
  `SURFACE_CASES`.

Files: `program.nc` is the emitted G-code; `toolpath.json` is the
key-sorted toolpath per operation in PureCutCNC's internal (Y-down) frame.
