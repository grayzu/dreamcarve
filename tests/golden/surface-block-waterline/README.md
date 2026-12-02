# Golden case: surface-block-waterline

Captured from PureCutCNC commit `2ebab10e5e17c48281ff96805d5e936af135cb58` with
`tools/parity/capture.ts --case surface-block-waterline --post grblhal`.

- Source: `tools/parity/cases/surface-block-waterline.camj` (PureCutCNC project format v3.2, units mm)
- Post-processor: PureCutCNC builtin `grblhal`
- Operations: `op6792425` (finish_surface)
- Header date frozen to 2026-01-01 by the capture script.
- Tolerance, as tested (`surface_block_waterline` in
  `crates/dc-cam/src/surface/waterline/tests/parity.rs`), by the
  design's open question 2:
  - **Levels, exact.** DreamCarve's level rings are at the model's top,
    17.78 mm, and every 1.27 mm below it to the floor at 0: fifteen
    levels, the three flats (the plate's top at 12.7 mm, the
    rectangular recess's floor at 10.16 mm and the round recess's at
    6.35 mm) among them, and no other height. Every one of
    PureCutCNC's `stepLevels` is one of them. PureCutCNC has none at
    16.51, 15.24 and 13.97 mm: its rings round the boss there are let
    down onto the plate (below).
  - **Corners' neighbourhoods are not compared**, as the rough goldens
    decided (`surface-block-rough`): a point where PureCutCNC's cuts
    turn by more than 20°, its closed rings' starts among them, and
    round it the disc of radius `2.42 · g + 0.05` mm, `g` being how far
    the corner is in plan from DreamCarve's level rings; a corner more
    than 1 mm from them is of a ring none of DreamCarve's level rings
    is the counterpart of (the top's added rings), and has no disc.
    102 corners, the widest disc 2.23 mm. PureCutCNC mitres its rings;
    DreamCarve joins them round.
  - **Each level's ring in plan: every point of DreamCarve's is from
    0.06 to 0.075 mm from PureCutCNC's cuts at or below its level**
    (measured 0.0646 to 0.0693 on 1,619 points), and on the eleven
    levels of walls alone every point of PureCutCNC's cuts there is
    within 0.075 mm of DreamCarve's rings at that level (measured
    0.0656). DreamCarve stands its ring off the section by the end
    mill's radius and about 0.066 mm more (a 0.0372 mm fine cell's
    diagonal, the thinning, the flattening and 0.003 mm), where
    PureCutCNC offsets by the radius alone.
  - **Z.** Every level ring of DreamCarve's is at its level (a flat end
    mill's rim is at its tip). The cut of PureCutCNC's nearest each
    point of it is at the same height (357 points: the plate's outline
    at every level, the boss's at the plate's top) or let down to a
    flat below, exactly (1,262 points): PureCutCNC projects a ring
    with nothing left to the cutter's contact height, which for an end
    mill beside an upright wall is the foot of the wall, so its rings
    round the boss above the plate are on the plate, and its rings in
    the two recesses on their floors. DreamCarve keeps a ring at its
    level (slice 16's rule, `z = max(drop + leave, level − h(R),
    floor)`). DreamCarve's cutter is under the model's own triangles
    nowhere, tested in the same test.
  - **Not compared:** the rings either program adds between levels and
    on the flats and the top, which come from different schemes; the
    order, the direction and the feeds.
- DreamCarve project: `tests/golden/surface-block-waterline/dreamcarve.dcv`,
  the rough case's (`surface-block-rough`: 101.6 × 76.2 × 19.05 mm
  stock, the block model from Z 0 to 17.78 mm in the machine frame,
  its plan transform the identity, the 3.175 mm end mill at 457.2 and
  203.2 mm/min) with a Surface Finish, Waterline, step-down 1.27 mm,
  stepover 0.32, Adaptive, Conventional, nothing left, *Around the
  model*, safe Z 5.08 mm, in place of the rough.
- The `.camj` is the rough case's, which is PureCutCNC's own fixture
  `src/engine/test-fixtures/3d-imported-block-test3.camj` converted to
  millimetres with the `add` feature "Rect 2" removed (that case's
  notes say why), with its one operation the fixture's Waterline
  finish (`op6792425`), its lengths converted to millimetres, in place
  of the rough. Frame of `toolpath.json`: PureCutCNC's internal one,
  millimetres, Y-down with the origin's Y at 76.2 mm: a point maps to
  DreamCarve's project space as `x`, `76.2 − y`, `z`.
- Compared at the toolpath, not the program; DreamCarve's program for
  the case goes through the whole safety pass in `dc-gcode`'s
  `surface_cases_are_written`.

Files: `program.nc` is the emitted G-code; `toolpath.json` is the
key-sorted toolpath per operation in PureCutCNC's internal (Y-down) frame.
