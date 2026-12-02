# Golden case: surface-block-parallel

Captured from PureCutCNC commit `2ebab10e5e17c48281ff96805d5e936af135cb58` with
`tools/parity/capture.ts --case surface-block-parallel --post grblhal`.

- Source: `tools/parity/cases/surface-block-parallel.camj` (PureCutCNC project format v3.2, units inch)
- Post-processor: PureCutCNC builtin `grblhal`
- Operations: `op6792424` (finish_surface)
- Header date frozen to 2026-01-01 by the capture script.
- Tolerance, as tested (`surface_block_parallel` in
  `crates/dc-cam/tests/surface_golden.rs`), by the design's open
  question 2: the layout of the passes exactly, and Z within a stated
  bound.
  - **Layout, exact.** 44 passes 1.016 mm apart. Each pass's Y, the X
    it starts at and the X it ends at are PureCutCNC's within 0.01 mm
    (they agree to 10⁻⁶ mm), in the same order, each cut from the same
    end, and all 43 links between them stay down in both programs.
  - **Z.** On the 19 passes that cross no wall the two are the same
    height, to 10⁻⁶ mm. On 24 of the 25 that cross a wall, the two
    profiles are within 0.8 mm of each other as curves in the pass's
    upright plane; the most measured is 0.745 mm. The model is flats
    and upright walls, so its steepest slope gives no bound in Z alone:
    where a wall is, a height differs by the wall. The bound is on where
    each program puts the wall. PureCutCNC reads its cells' centres,
    0.508 mm apart (`min(R / 3, stepover / 2)` = 0.02 in), and crosses a
    wall on a slanted move up to a cell and a half long. DreamCarve
    keeps the cutter's whole footprint off the wall and no more than
    0.083 mm further than it must: the diagonal of a fine cell,
    0.053 mm, and one step of the pass, 0.03 mm (design, "Sampling" and
    "Surface Finish: Parallel"). So the difference is PureCutCNC's
    placing of the wall. The bound was 1.3 mm, 1.244 measured, while
    DreamCarve placed a wall to within the diagonal of a 0.198 mm cell.
  - **One pass does not hold, and its assertion is ignored**
    (`surface_block_parallel_strict`). On the pass at Y = 42.926 mm
    (1.69 in) the cutter's edge is 0.06 mm inside the boss. DreamCarve
    climbs the boss, 5.08 mm. PureCutCNC passes it at the plate's
    level: it reads cell centres and so cuts 0.06 mm into the boss. The
    two profiles are 5.08 mm apart there. Both drop 6.35 mm into the
    round recess on that pass, which is just wide enough for the cutter
    there; DreamCarve stayed out of it while it placed a wall to within
    0.28 mm, and the two were then 6.35 mm apart. That DreamCarve's
    cutter is in the model nowhere along any pass is tested against
    the model's own triangles (`the_golden_models_are_never_cut_into`
    in `crates/dc-cam/src/surface/parallel/tests.rs`). Whether the
    comparison should leave such a pass out by rule is the maintainer's
    to settle.
- **Units.** The fixture is in inches, and PureCutCNC's constants are
  in project units. None that a parallel finish reads binds here, so
  the case stays in inches: the cell is `min(R / 3, stepover / 2)` =
  0.02 in, scale-free; the link's cushion `max(cell / 2, 0.001)` is
  0.01 in, its first term; the cliff tolerance `max(10⁻⁶, cell / 4)`
  is 0.005 in, its second; the least stepover `max(·, 0.001)` is far
  below 0.04 in.
- DreamCarve project: `tests/golden/surface-block-parallel/dreamcarve.dcv`.
  101.6 × 76.2 × 19.05 mm stock (4 × 3 × 0.75 in); the block model from
  Z 0 to 17.78 mm; a 3.175 mm end mill at 457.2 and 203.2 mm/min; a
  Surface Finish, Parallel, at 0°, both ways, stepover 0.32, nothing
  left, safe Z 5.08 mm, inside the shape `Boundary`.
- **The model is placed mirrored in Y**, so that the project's space is
  PureCutCNC's own frame in millimetres and not its machine frame: a
  point of `toolpath.json` maps as `x_mm = 25.4 · x`, `y_mm = 25.4 · y`,
  `z_mm = 25.4 · z`. A parallel finish starts at its lowest Y in both
  programs (the survey's M12), and PureCutCNC's lowest Y is the far
  edge on the machine. In the machine frame, `y_mm = 25.4 · (3 − y)`,
  DreamCarve's first pass would be at the other edge of the model and,
  the model being 43.75 spacings across, every pass 0.25 of a spacing,
  0.254 mm, from PureCutCNC's. The mirror image is the same toolpath
  mirrored: a parallel finish cut both ways has no hand. The model in
  the `.dcv` is the rough case's, written by
  `tools/parity/mesh-export.ts` in the machine frame, with the instance
  transform `[1, 0, 0, −1, 0, 76.2]`.
- **The boundary is the shape PureCutCNC cuts within.** PureCutCNC's
  parallel finish keeps the cutter's centre inside the model's stored
  outline; DreamCarve's *Around the model* reaches the cutter's radius
  past it (functional 145), which would put its first pass 1.5875 mm
  lower and, the radius being 1.5625 spacings, every pass 0.5625 of a
  spacing from PureCutCNC's. So the operation cuts *Inside shapes*,
  within a rectangle the cutter's radius larger than the outline all
  round, which leaves the cutter's centre the outline exactly.
- Removed from the fixture, as from the rough case: the `add` feature
  "Rect 2", which PureCutCNC keeps out of with mitred corners and
  DreamCarve has no like of; and every operation but the parallel
  finish. `meta.created` and `meta.modified` are frozen. The `.camj` is
  PureCutCNC's own fixture
  `src/engine/test-fixtures/3d-imported-block-test3.camj` otherwise,
  written compact: it embeds the model's mesh.
- PureCutCNC ignores the cut direction of a parallel finish and cuts
  both ways; the project asks for *Both ways*.
- Feeds are not compared: DreamCarve slows a descending move so that it
  falls no faster than the plunge rate (S26), and squares each wall
  into a move straight up or down, which PureCutCNC crosses at the
  cutting feed.
- **Compared at the toolpath, not the program.** A finish's program
  cannot match PureCutCNC's text, since its heights differ within the
  bound above; `program.nc` is kept as the record of what PureCutCNC
  wrote. DreamCarve's own program for the case is written through the
  whole safety pass (S23 to S25 among its rules) by
  `crates/dc-gcode/tests/golden.rs`, `surface_cases_are_written`.

Files: `program.nc` is the emitted G-code; `toolpath.json` is the
key-sorted toolpath per operation in PureCutCNC's internal (Y-down) frame.
