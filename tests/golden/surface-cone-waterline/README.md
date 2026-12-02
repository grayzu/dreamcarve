# Golden case: surface-cone-waterline

Captured from PureCutCNC commit `2ebab10e5e17c48281ff96805d5e936af135cb58` with
`tools/parity/capture.ts --case surface-cone-waterline --post grblhal`.

- Source: `tools/parity/cases/surface-cone-waterline.camj` (PureCutCNC project format v3.2, units inch)
- Post-processor: PureCutCNC builtin `grblhal`
- Operations: `op0927` (finish_surface)
- Header date frozen to 2026-01-01 by the capture script.
- Tolerance, as tested (`surface_cone_waterline` in
  `crates/dc-cam/src/surface/waterline/tests/parity.rs`), by the
  design's open question 2:
  - **Levels, exact.** The step levels, 0.6 mm apart from the model's
    top at 44.45 mm down to the floor at 0, are DreamCarve's levels and
    its only ones; every one of PureCutCNC's `stepLevels` on that
    lattice is one of them. Where the ball's rings of several levels
    lie on the floor (levels 3 mm or less, the ball's rim height),
    DreamCarve cuts that ring once.
  - **Each level's ring in plan: 0.035 to 0.075 mm outside
    PureCutCNC's** (measured 0.0398 to 0.0718 on 70 rings). DreamCarve
    stands its ring off the section by the ball's radius and about
    0.068 mm more (a 0.0372 mm fine cell's diagonal, the thinning, the
    flattening and 0.003 mm), where PureCutCNC offsets by the radius
    alone; its mitres on the 24-sided cone take back up to 0.03 mm.
    Round joins here, as decided for the rough cases.
  - **Z: PureCutCNC at most 0.005 mm above DreamCarve and at most
    0.015 mm below** (measured 0.0046 and 0.0145), at the point of its
    ring nearest each of ours, off the floor. Both project each ring to
    the ball's contact height; DreamCarve's is 0.068 mm farther out on
    a face rising 0.506 mm a millimetre (0.034 mm lower), and rides
    over the fine cells and the 0.03 mm steps (up to 0.043 mm higher).
    DreamCarve's cutter is under the model's own triangles nowhere,
    tested in the same test.
  - **Not compared:** the two levels within a millimetre of the apex,
    where PureCutCNC replaces its rings with a tip stack, which is not
    built in DreamCarve (a top is filled by its band rings instead);
    the level at 25.85 mm, whose ball rides the crease where the cone
    meets the cylinder and PureCutCNC's cell centres miss it (measured
    0.031 mm under DreamCarve and 0.110 mm over); and the rings either
    program adds between levels, which come from different schemes.
- DreamCarve project: `tests/golden/surface-cone-waterline/dreamcarve.dcv`,
  the Parallel case's (`surface-cone-parallel`: the same stock 8 mm
  wider each side in Y, the model mirrored in Y, the 6 mm ball) with a
  Surface Finish, Waterline, stepdown 0.6 mm, stepover 0.067 (the
  added rings' spacing, 0.402 mm, which is PureCutCNC's
  `waterlineMicroStepover`), Adaptive, Conventional, nothing left,
  *Around the model*: PureCutCNC's Waterline does not clip its rings to
  the model's outline as its Parallel does. A point of `toolpath.json`
  maps as `x_mm = 25.4 · x`, `y_mm = 25.4 · y + 8`, `z_mm = 25.4 · z`.
- The `.camj` is PureCutCNC's own fixture
  `src/engine/test-fixtures/issue-401-cone-finish.camj` with the
  parallel finish removed and `meta.created` and `meta.modified`
  frozen, written compact.
- Compared at the toolpath, not the program; DreamCarve's program goes
  through the whole safety pass in `dc-gcode`'s Waterline fixtures.
- Not captured: the Waterline of `3d-imported-block-test3.camj`. Its
  case is the slice's open work.

Files: `program.nc` is the emitted G-code; `toolpath.json` is the
key-sorted toolpath per operation in PureCutCNC's internal (Y-down) frame.
