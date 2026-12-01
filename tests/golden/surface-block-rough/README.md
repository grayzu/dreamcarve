# Golden case: surface-block-rough

Captured from PureCutCNC commit `2ebab10e5e17c48281ff96805d5e936af135cb58` with
`tools/parity/capture.ts --case surface-block-rough --post grblhal`.

- Source: `tools/parity/cases/surface-block-rough.camj` (PureCutCNC project format v3.2, units inch)
- Post-processor: PureCutCNC builtin `grblhal`
- Operations: `op6792423` (rough_surface)
- Header date frozen to 2026-01-01 by the capture script.
- Tolerance, as tested (`surface_block_rough`): the levels are the
  same 19 heights, to 10⁻⁴ mm, the flats' levels among them. At each
  level every point of each program's cuts, sampled every 0.25 mm, is
  within 1.2 mm of the other's, and the lengths cut agree within 2 %.
  That is not the 0.01 mm the design's open question 8 asks of rough
  parity, and the strict comparison (`surface_block_rough_strict`) is
  ignored with this reason: **the ring round the model has round
  corners in DreamCarve and square ones in PureCutCNC.** PureCutCNC
  grows the model's outline with mitred joins, DreamCarve with round
  ones, as every growth in `dc_cam::surface` is (phase 7 design, "The
  boundary, the floor and kept material", as built in slice 8). Round
  a square corner of the envelope, 2.6 mm from the outline, the two
  differ by 2.6 · (√2 − 1) = 1.08 mm, and every ring stepping in from
  it carries the difference. Along the straight sides the rings agree.
  Whether DreamCarve should mitre is the maintainer's to settle.
- DreamCarve project: `tests/golden/surface-block-rough/dreamcarve.dcv`.
  101.6 × 76.2 × 19.05 mm stock (4 × 3 × 0.75 in), origin at the
  bottom-left corner and the stock top; the block model from Z 0 to
  17.78 mm; a 3.175 mm end mill at 457.2 and 203.2 mm/min; a Surface
  Rough around the model, offset, conventional, by area, step-down
  1.27 mm, step-over 0.32, 1.016 mm left across and down, plunge
  entry, safe Z 5.08 mm.
- Removed from the fixture: the `add` feature "Rect 2", a rotated
  rectangle of full stock height that crosses a corner of the model's
  outline. DreamCarve has no add features, and its keep-out shapes come
  only with *Inside shapes*, which would change the boundary the case
  is about.
- The `.camj` is PureCutCNC's own fixture
  `src/engine/test-fixtures/3d-imported-block-test3.camj` with every operation but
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
