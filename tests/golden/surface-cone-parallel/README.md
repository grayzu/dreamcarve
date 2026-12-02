# Golden case: surface-cone-parallel

Captured from PureCutCNC commit `2ebab10e5e17c48281ff96805d5e936af135cb58` with
`tools/parity/capture.ts --case surface-cone-parallel --post grblhal`.

- Source: `tools/parity/cases/surface-cone-parallel.camj` (PureCutCNC project format v3.2, units inch)
- Post-processor: PureCutCNC builtin `grblhal`
- Operations: `op0925` (finish_surface)
- Header date frozen to 2026-01-01 by the capture script.
- Tolerance, as tested (`surface_cone_parallel` in
  `crates/dc-cam/tests/surface_golden.rs`), by the design's open
  question 2: the layout of the passes exactly, and Z within a stated
  bound.
  - **Layout, exact.** 189 passes 0.402 mm apart. Each pass's Y, the X
    it starts at and the X it ends at are PureCutCNC's within 0.01 mm
    (they agree to 10⁻⁶ mm), in the same order, each cut from the same
    end; and of the 188 links between them the same 162 stay down and
    the same 26 lift, at the two ends of the model, where the ends of
    neighbouring passes are more than two spacings apart.
  - **Z: never below PureCutCNC, and at most 0.08 mm above it.**
    Measured: 0.000 mm below, and 0.075 mm above at the most, at
    (51.22, 46.12) mm, 0.4 mm from the cone's apex; a millimetre and
    more from the apex, 0.066 mm at the most (bound 0.07). The model is
    a cylinder with a 24-sided cone on it, whose faces rise 0.506 mm a
    millimetre (19.05 mm over 37.97 mm, a face's middle being nearer
    the axis than its corners). DreamCarve's cutter is never under the
    true contact height and at most `0.506 × (√2 × 0.0393 + 0.03) =
    0.043 mm` above it on the faces: the rise across the diagonal of a
    fine cell, 0.0393 mm here, and across one 0.03 mm step of the pass
    (design, "Sampling" and "Surface Finish: Parallel"), with at most
    0.004 mm more from the merging of points. The rest of the
    difference is PureCutCNC's. It reads the centres of cells 0.201 mm
    across (`min(R / 3, stepover / 2)` = 0.0079 in), which on a flat
    face puts a 3 mm ball at most 0.005 mm under the true contact
    height, and by the apex, where no cell's centre is as high as the
    point between them, more. That DreamCarve's cutter is not in the
    cone anywhere is tested against the model's own triangles
    (`the_golden_models_are_never_cut_into` in
    `crates/dc-cam/src/surface/parallel/tests.rs`). The bound was
    0.09 mm, 0.079 measured on the cone's side, while DreamCarve rode a
    0.1005 mm cell's diagonal of rise above the contact height.
- **Units.** The fixture is in inches, and PureCutCNC's constants are
  in project units. None that a parallel finish reads binds here, so
  the case stays in inches: the cell is `min(R / 3, stepover / 2)` =
  0.0079 in, scale-free; the link's cushion `max(cell / 2, 0.001)` is
  0.004 in, its first term; the cliff tolerance `max(10⁻⁶, cell / 4)`
  is 0.002 in, its second; the least stepover `max(·, 0.001)` is below
  0.0158 in.
- DreamCarve project: `tests/golden/surface-cone-parallel/dreamcarve.dcv`.
  101.6 × 92.2 × 50.8 mm stock; the model from Z 0 to 44.45 mm; a 6 mm
  ball nose at 600 and 220 mm/min; a Surface Finish, Parallel, at 0°,
  both ways, stepover 0.067, nothing left, safe Z 5.08 mm, inside the
  shape `Boundary`.
- **The stock is 8 mm wider each side in Y than the fixture's**
  (4 × 3 × 2 in is 101.6 × 76.2 × 50.8 mm). The fixture's model reaches
  within 0.13 mm of its stock's edges, so the first and last seven of
  PureCutCNC's passes have the ball's edge off the stock. DreamCarve
  keeps the cutter on the stock, as every operation of it is held, and
  on the fixture's stock cuts the other 175, each on PureCutCNC's line.
  With the seven gone its first pass is one PureCutCNC cuts on its way
  back, so every pass would be cut from the other end and the links
  would join the other ends: nothing to compare one for one. PureCutCNC's
  finish does not read the stock.
- **The model is placed mirrored in Y**, so that the project's space is
  PureCutCNC's own frame in millimetres, moved by the 8 mm: a point of
  `toolpath.json` maps as `x_mm = 25.4 · x`, `y_mm = 25.4 · y + 8`,
  `z_mm = 25.4 · z`. A parallel finish starts at its lowest Y in both
  programs (the survey's M12), and PureCutCNC's lowest Y is the far
  edge on the machine: in the machine frame every pass of one would
  lie between two of the other. The mirror image is the same toolpath
  mirrored: a parallel finish cut both ways has no hand. The model in
  the `.dcv` is the fixture's mesh as PureCutCNC's own generators cut
  it, written by `tools/parity/mesh-export.ts` in the machine frame
  (94 triangles) and imported with `dreamcarve init --units mm`, with
  the instance transform `[1, 0, 0, −1, 0, 84.2]`.
- **The boundary is the shape PureCutCNC cuts within**: its model's
  stored outline, 136 points on a circle of radius 37.97 mm, which is
  not the mesh's own 24-sided outline. PureCutCNC keeps the cutter's
  centre inside it; DreamCarve's *Around the model* reaches the
  cutter's radius past the model's outline (functional 145). So the
  operation cuts *Inside shapes*, within that outline with every side
  moved out by the cutter's radius, 3 mm, which leaves the cutter's
  centre the outline exactly.
- The `.camj` is PureCutCNC's own fixture
  `src/engine/test-fixtures/issue-401-cone-finish.camj` with the
  waterline finish removed and `meta.created` and `meta.modified`
  frozen, written compact: it embeds the model's mesh.
- PureCutCNC ignores the cut direction of a parallel finish and cuts
  both ways; the project asks for *Both ways*.
- Feeds are not compared: DreamCarve slows a descending move so that it
  falls no faster than the plunge rate (S26), which on the cone's side
  PureCutCNC cuts at the cutting feed.
- DreamCarve's toolpath has fewer points: about 30 a pass where
  PureCutCNC has up to 190, one a sample, since points in a line are
  merged.
- **Compared at the toolpath, not the program.** A finish's program
  cannot match PureCutCNC's text, since its heights differ within the
  bound above; `program.nc` is kept as the record of what PureCutCNC
  wrote. DreamCarve's own program for the case is written through the
  whole safety pass (S23 to S25 among its rules) by
  `crates/dc-gcode/tests/golden.rs`, `surface_cases_are_written`.

Files: `program.nc` is the emitted G-code; `toolpath.json` is the
key-sorted toolpath per operation in PureCutCNC's internal (Y-down) frame.
