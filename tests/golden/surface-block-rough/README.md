# Golden case: surface-block-rough

Captured from PureCutCNC commit `2ebab10e5e17c48281ff96805d5e936af135cb58` with
`tools/parity/capture.ts --case surface-block-rough --post grblhal`.

- Source: `tools/parity/cases/surface-block-rough.camj` (PureCutCNC project format v3.2, units mm)
- Post-processor: PureCutCNC builtin `grblhal`
- Operations: `op6792423` (rough_surface)
- Header date frozen to 2026-01-01 by the capture script.
- Tolerance, as tested (`surface_block_rough`; the maintainer's
  decision of 2026-12-02: DreamCarve's rings keep their round corners,
  the true offset of the model, and corners are not compared):
  - The levels are the same 19 heights, to 10⁻⁴ mm.
  - **A corner's neighbourhood** is defined from the two toolpaths: a
    point of PureCutCNC's cuts where consecutive cuts turn by more than
    20°, and round it the disc of radius `2.42 · g + 0.05` mm, `g`
    being how far that corner is from DreamCarve's cuts at the level.
    A mitred corner of a ring offset `d` from the model stands
    `(√2 − 1) · d` off the round one and the two rings part `d` before
    it, so the disc is `d` wide: 2.7 mm at most here, and 0.05 mm where
    both programs turn a sharp corner alike.
  - On the six levels where only the ring along the model's wall is cut
    (6.35 mm and below), outside those neighbourhoods every point of
    each program's cuts, sampled every 0.25 mm, is within **0.01 mm** of
    the other's (measured: 0.0000). Inside one, DreamCarve's ring is
    never farther from the model's outline than PureCutCNC's corner: it
    only ever stays closer.
  - On the thirteen levels that clear the inside of the envelope, the
    same comparison holds within **0.8 mm** (measured 0.753), and the
    lengths cut agree within 2.5 %. The ring along the envelope's edge
    agrees to 0.0001 mm; inside it the rings do not: round rings
    stepping out from the model meet the rings stepping in from the
    wall elsewhere than mitred ones do, which is not confined to a
    corner, and DreamCarve's ring tree thins a ring that has been
    through a boolean and steps half the flatten tolerance further to
    cover it (0.0074, 0.005 and 0.005 mm on the first three steps here),
    which moves where the innermost ring falls. Differences of exactly
    half a step-over (0.508 mm) are common. The comparison at 0.01 mm
    on these levels (`surface_block_rough_strict`) is ignored with this
    reason: it is not matched as decided and is the maintainer's to
    settle.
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
- **Compared at the toolpath, not the program.** DreamCarve writes no
  program for a surface operation until phase 7's slice 12 gives the
  safety pass its material, so `crates/dc-cam/tests/surface_golden.rs`
  compares `toolpath.json` with `dc_cam::generate_surface_rough`'s
  toolpath. Slice 12 switches the case to `program.nc` in
  `crates/dc-gcode/tests/golden.rs`, where it is listed in
  `SURFACE_CASES`.

Files: `program.nc` is the emitted G-code; `toolpath.json` is the
key-sorted toolpath per operation in PureCutCNC's internal (Y-down) frame.
