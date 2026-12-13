# Phase 7 worklog

The local record of phase 7 (mesh machining), planned on 2026-11-30
while phase 6 waited for its tag. It stands in for GitHub issues and
slice pull requests, as `docs/phase-6-worklog.md` did for phase 6. One
line per slice; details live in the commits and in
`docs/specs/phase-7/`.

## Process

The phase 5 and 6 local process, taken up again at the maintainer's
word on 2026-12-01 ("go ahead and get started on the implementation; no
need to wait for the specs to be merged"). If the maintainer wants
issues and a pull request a slice instead, the slices of the design
spec are ready to become them.

- All work is on the branch `grayzu/Phase-7`, cut from `main` at
  `d59d3e76`. What `main` gains from phase 6's last changes is merged
  into this branch.
- The specs have their own pull request to `main`, from the branch
  `phase-7/specs`, which holds this branch's first commit. Slices do
  not wait for it.
- Test first. A slice's first commit adds its tests from the design
  spec's test plan, failing; ported PureCutCNC and SolidCraft tests
  keep the upstream header. The gate before a slice is recorded as
  done, on macOS: `cargo fmt --all -- --check`, `cargo clippy
  --all-targets --all-features -- -D warnings`, `cargo nextest run
  --workspace` with `cargo test --workspace --doc`, and `cargo run -p
  check-headers`.
- A spec changes in the commit that changes what it describes.
- Windows and Linux are tested by CI when the branch reaches `main`.
- The workspace version stays at phase 6's until the maintainer tags
  `v0.6.0`; it becomes `0.7.0-alpha.1` then.
- The maintainer's own steps wait for them: the review of the build,
  the two test parts and the round trip's timing, and the tags.

Reference checkouts: `../purecutcnc` at `2ebab10e`, surveyed in
`docs/research/purecutcnc-surface-digest.md`; SolidCraft
(`tangency-labs/solidcraft`) for the STL and 3MF readers, at the commit
slice 3 records.

## Decisions

Settled by the maintainer on 2026-11-30 and 2026-12-01; each is in the
spec it belongs to.

- **The linked file is the only modeller integration** this phase
  (functional 2–4): no send-to hand-over, no conversion of a modeller's
  design file, no live connection to SolidCraft.
- **ADR-0003 stands**: kept material is outlines and heights.
- **SolidCore is not a dependency.** SolidCraft's `solidcraft-io` is the
  reference the STL and 3MF readers are ported from (design 12).
- **Conservative sampling on a finer grid**, with finish parity held on
  pass layout and a stated bound in Z (design 2).
- **Rough clears through the Pocket code, a level at a time** (design
  8).
- **TIFF with 32-bit float**, by the `tiff` crate (design 11).

### Decisions made while building

- Slice 1, `dc-geometry`. **A cell holds exactly the highest the model
  reaches over it**, found by clipping each triangle to the row and the
  cell, where the design's draft took the triangle's plane at the
  cell's highest corner: the same bound, tight in the cells a triangle
  only partly covers, with no division by a triangle's area, so a wall
  is its own top edge. A triangle is over a cell when it reaches more
  than a billionth of a cell into it, so a wall on a cell line does
  not raise the cells beyond it.
- **`contours` marches the cells' corners, not their centres**, a
  corner as high as the highest cell at it. An outline then contains
  every cell at or above the level, so a section taken from a grid is
  never inside the model, and a flat exactly at a level is inside its
  own outline. The price is an outline up to a cell wide of the cells,
  and a gap under two cells that closes. A cell with no surface is
  below every level. The constant scallop field (slice 17) has cells
  that take no part and open chains, so it shares the walk of one
  square and not this function.
- **An overhang is a face that looks down from above the mesh's lowest
  level** (more than a twentieth of a degree, so a wall tipped by a
  file's rounding is a wall). The design's "over another's shadow" did
  not say it: nothing is under a mushroom's cap beside its stem.
- **Errors, not panics, and three additions**: `TriMesh::new` and `map`
  and every grid constructor return `Result`; `mask` and `contours` do
  too, for a walk that does not close, which is a defect.
  `TriMesh::body_count` is the count `bodies` hides over 64, for the
  note; `TriMesh::concat` joins meshes; `MAX_GRID_CELLS` (2²⁴) stops a
  slip in a cell size. A mesh's size is not bounded here but where its
  file is read.
- **Outlines from a grid skip the self-intersection test**: along cell
  edges an outline can touch itself where two cells meet at a corner.
  Whoever offsets or unions one must expect that.
- **The exact shapes are faceted, and so are their closed forms.**
  `dc_geometry::mesh::shapes` (the new `test-support` feature) turns
  the cone, the dome, the mesa and the mushroom in flat faces and gives
  the height of those faces, so mesh and closed form agree to rounding
  at any coarseness. A test against the smooth solid adds the chord
  error itself.
- **`Digest` lives in `dc-geometry`** and `dc-sim` exports the same
  type, so nothing above it changed.
- Slice 9, the Pocket split. **The flat-cutter test stays in
  `Setup::of`**, not in `generate_pocket` as the design had it:
  `generate_pocket` and V-Carve's clearing share it, and moving it
  would change the order errors are found in. The level code tests no
  cutter, which is all rough needs. It was built in its own worktree
  beside slice 1 and rebased onto it.
- Slice 2, format 33. **A payload keeps what is worked out from it
  once**: `MeshData` and `PictureData` have private fields and a memo
  of their key and of whether they can be read, so validation, which
  runs on every load, save and edit, decodes a large mesh once. They
  are `Eq`, so two snapshots' `Arc`s of one payload compare by pointer.
- **A model that cannot be read is a validation error
  (`model_unreadable`), not a failure to load**, and its mesh is held
  to `MAX_TRIANGLES` by the length of its text before it is decoded.
- **`HeightSamples` for the design's `Heights16`**: `f64` fractions of
  the model's height with the footprint, and `at` for a point. The
  curve is brightness to the power `gamma`, then `1 − height` when
  white is not high; the smoothing is a Gaussian of standard deviation
  `smoothing_px`, clamped at the edges.
- **`Boundary` is tagged externally**, as the Rust guidelines have an
  enum with unit variants (`"around_model"`, `{ "shapes": … }`), and
  **a Surface Rough has no `raster_angle_deg`**: its
  `ClearanceStrategy::Raster` holds the angle.
- **`model_in_shape_command` is, in a project, a model's definition
  that holds a `shape`**; the commands of slice 7 refuse with the same
  problem. **`duplicate_model_id`** was added.
- **Nothing is exported for a surface operation yet**: the two
  generators return `CamError::SurfaceNotBuilt`, the safety pass's
  material for them is unresolved, and the app lists them by name with
  no editor and does not offer them in the Add menu.
- **`dc-import` gained `model: None` in its two definition literals**
  (`svg.rs`, `dxf.rs`): a new field of `FeatureDefinition` does not
  compile without it. Nothing else of the crate was touched.
- **A heightmap's smoothing and curve have limits** (a security
  review's finding, fixed in the slice): `smoothing_px` 0 to 50
  (`MAX_SMOOTHING_PX`) and `gamma` 0.1 to 10, held by validation
  (`heightmap_smoothing_range`, `heightmap_gamma_range`) and again by
  `local_heights`, so the blur is at most 301 taps a pixel a pass
  whatever a file says. Functional 132 says 0 to 50.
- **`Affine3::rotate_x` and `rotate_y` take a turn that is not a number
  for a quarter turn**, so `Model::local_mesh` refuses one itself.
  Slice 1's function is as it was.

- Slices 3 and 4, the readers, built in the second worktree and merged.
  **SolidCraft's `crates/io` is MIT OR Apache-2.0**, copyright
  "SolidCraft contributors" (its `LICENSE-MIT` and `NOTICE`; its source
  files carry no header). **The readers are strict**: a binary STL of
  the wrong length, a text STL that is not closed and a 3MF with no
  start part are refused. **A 3MF's model part may be 192 MB at most**
  (96 bytes a triangle of `MAX_TRIANGLES`), checked from the entry's
  stated size before it is inflated; XML nested deeper than 128
  elements or with more than 96 attributes on one is refused before it
  is parsed, since `roxmltree` recurses without a bound and compares
  attributes pairwise; at most 64 extension namespaces and 64 required
  prefixes. **A required extension the reader does not know is refused**,
  as the specification says (the maintainer's decision of 2026-12-02;
  it was a note until then; see the bullet at the end). `MeshUnits` is declared in `dc_import::model` as well
  as in `dc-project`; slice 6 joins them. Not read yet: a file written
  by a real modelling program (slice 14). To look at outside the
  slices: SVG import reads through the same XML library and may
  overflow the stack on deeply nested input the same way.

- Slice 8, the surface. **The drop is held between two bounds, proved
  in `surface/drop.rs` and tested on the six exact shapes with the four
  cutters**: never below the cutter's contact height on the model
  (tested to 10⁻⁶ mm), and no higher than the contact height of the
  same cutter made a cell's diagonal wider, which over a slope `m` is
  `m · √2 · cell` and beside a wall is a stand-off of up to a cell's
  diagonal. Each cell is taken two billionths of a cell nearer than it
  measures, to cover `HeightGrid`'s own overlap rule.
  **A heightmap's cell is the exact highest of its blend over the
  cell**, where the design took corners, middle and pixel middles: a
  ridge between a cell's corners was missed. **A section is asked of
  `Surface::sections(cell)`**, with the budget an argument and its
  warnings in the `Section`; a heightmap's contour is taken the same
  hair above the level as a mesh's slice. **The slicer gives the piece
  of a triangle with a corner exactly on the level**, which upstream
  drops (it takes that corner twice), opening the ring; it keeps no
  cache and stitches at most 2 000 open chains. **The cutter may come
  within 0.002 mm of touching kept material**
  (`KEPT_CONTACT_TOLERANCE_MM`), or a pass along the domain's edge
  would break all along it; the kept test takes no stock to leave.
  **A tab's footprint** is its stretch of the outline, the Profile's
  kerf wide on the kerf's side, grown by the cutter's radius; **a
  Pocket that cuts round the model as an island does not raise the
  floor.** **A rough's surface has a flat tip** and takes an end mill
  or a ball nose only. The three warnings name their operation and are
  in the book's Warnings chapter, which a test requires; errors added
  beyond the design's two are `SurfaceCutter`, `SurfaceRoughCutter`,
  `SurfaceNoTargets`, `SurfaceTarget` and `SurfaceLeave`. `dc-cam`'s
  tests now use `proptest` and `dc-geometry`'s `test-support` (a line
  each in its manifest, one in `Cargo.lock`; the workspace's list is
  untouched). `mesh-export.ts` was run with PureCutCNC's own `tsx` on
  the three fixtures that hold a model (twice each, byte-identical,
  every mesh wound outwards); no file of theirs is committed until
  slices 10 and 11 make their cases. Not built here: the cache of
  grids (the generators ask once), and the warnings and errors only a
  generator raises (`surface_below_stock`, `surface_beyond_flute`,
  `surface_floor_collapsed`, `SurfaceNoLevels`, the slope and
  refinement ones).

- Slice 5, pictures and the outline. **The reader walks a TIFF's first
  directory itself** before the `tiff` crate sees the file, since the
  crate reads it before a limit can be set; a float or signed TIFF
  stored white-is-zero is refused, and a 16-bit RGB one over about 44
  megapixels (a 256 MiB decoding limit). `tiff` was already in the lock
  file, under the app's clipboard. A mesh of over 200,000 triangles has
  a stair-stepped outline from a grid. Not read yet: a GeoTIFF from a
  data portal.
- Slice 6, placing. **A stock with no thickness refuses a model**; a
  flat mesh is refused; the bodies of one file keep their heights
  relative to each other, the highest at the stock top; `init` takes a
  PNG or JPEG as a model only with `--white-at` or `--black-at`, and
  writes no tool and no operation. `top_view` went to slice 7 and
  `source_lines` to slice 13.

- Slice 10, Surface Rough. **Levels start at the stock top**, where the
  design had the lower of it and the model's top: that left the stock
  over a model under the stock top uncut. **A level is cut from what
  the cutter's whole body may be over, not from `Surface::domain`**,
  which is where its centre may be and would have been inset twice;
  every point cut is inside the domain. **The cutter's edge stops at
  the stock's edge** for every boundary, the off-stock rule every
  operation is held to (S9's neighbour in the safety pass), so *The
  whole stock* is not grown by `R`. A neighbour is kept out of by its
  whole outline at every level; a flat's level counts faces that look
  up; at most 10 000 levels, the flats' included, or
  `SurfaceTooManyLevels` (a security review's finding, fixed in the
  slice). Links are the sequencer's, capped at a step-over and a half;
  each level is checked as a Pocket's passes are. S24 is tested by
  cutting each exact shape's toolpath into a 0.25 mm grid with a flat
  cutter: no grid point below the model grown by the leave, with
  0.001 mm of slack in plan and 10⁻⁶ mm in height. **A Surface Rough is
  generated and not exported**: `check` and `export` stop at the safety
  pass's "takes operation's tool outside the material it may cut" until
  slice 12, which must also give the two rough cases their test on
  `program.nc` (`SURFACE_CASES` in `dc-gcode`'s `golden.rs`) and take
  the `surface-` filter out of `dreamcarve`'s `pipeline_move.rs`.
  **Parity: the levels of both fixtures match; the rings do not within
  0.01 mm.** Upstream mitres the envelope's corners (round here, up to
  1.08 mm apart on the block), and under a pocket takes the envelope
  from the model's section at the floor (the stored outline here, so
  the model-in-pocket case clears round the whole plate). The strict
  comparisons are ignored with those reasons; both wait for the
  maintainer. Capture ran with PureCutCNC's own `tsx`, twice,
  byte-identical. The fixture's `add` that crosses the block's outline
  was taken out of the case. Not built: `surface_beyond_flute` (no
  roughing cutter records a flute length), the Operations panel's
  editor (slice 12).

- Slice 13, update, built in the second worktree and merged. **A
  recorded source path is untrusted**: `dc_job::model::classify`
  decides from its text alone, on every platform alike, and `locate`
  is the only code that makes a path from one. A network or device
  path, and a relative one that would leave the project's folder, is
  never followed by itself; only a regular file is opened, without
  blocking, under the size limit. `model update <name> --from <file>`
  is the user's own way round. Trusted as they are: a symlink inside
  the project's folder, and a local path on a mounted share. Nothing of
  it has run on Windows. **`generation::digest` now covers models**: a
  changed model did not make its toolpaths out of date before. Ignoring
  an offer hides it and leaves S27's warning. Acceptance 170's toolpath
  half is an ignored test until slice 12.
- After the merges of slices 10 and 13: 4,290 pass, 53 ignored, the one
  known failure.

- Slice 11, Surface Finish, Parallel. **A straight move is held to the
  heights the grid asks along it, not to its two ends.** Upstream lets
  a move run a quarter of a cell under the surface between two samples
  (0.06 mm for a 6 mm tool) and looks only at moves whose ends differ in
  height; S24 allows 0.01 mm. Here the height is read every half cell
  along every move, closer where three in a row are not in a line, and
  what still jumps a sixteenth of a cell apart is squared: a wall is
  crossed by a move straight up or down. Points are then merged by
  height, 0.002 mm under and 0.004 mm over, where the design had
  0.001 mm from the line. A cutting move is at most 0.006 mm under the
  grid's heights; on the dome, the cone and the wedge with all four
  cutters, put down every 0.2 mm and measured at 289 points of the
  underside, no point of a cutter is under the shape at all. **A link
  that stays down follows the surface** and stays in the domain: the
  design's cushion alone allowed a link half a cell under the surface,
  and round a kept shape a straight link cut the corner. **The depth
  limit breaks a pass only where the floor is a Pocket's or the
  stock's bottom**; where it is the models' own bottom the cutter
  beside a model stands on it, which is how *Around the model* finishes
  a model's sides to their foot. **The cutter stays on the stock**, its
  centre a radius inside the edges, with the passes laid out over the
  domain as if the stock were larger. **A scallop height that does not
  set the spacing is said** (`surface_scallop_not_used`, a warning the
  design did not list): an end mill and a V-bit have no ball, and a
  tapered ball nose's ends where its taper begins. A finish's work has
  three limits, each `SurfaceTooFine` before the work is done: 100 000
  passes, 10 million heights read, 10¹¹ cells of the grid read.
  **Parity: both fixtures' layouts are PureCutCNC's exactly**, every
  pass's line, the end it is cut from, and every link staying down or
  lifting. For that the model is placed mirrored in Y, since both
  programs start at their lowest Y and PureCutCNC's is the machine's
  far edge, and the boundary is *Inside shapes* with the shape
  PureCutCNC cuts within, its stored outline, where *Around the model*
  reaches a radius past it; the cone's stock is 8 mm wider each side,
  since its model reaches the fixture's stock edges. The cone's heights
  are never below PureCutCNC's and at most 0.079 mm above (bound 0.09,
  a cell's diagonal of rise). The block is flats and walls: equal on
  the flats, within 1.3 mm as curves at the walls on 43 of 44 passes,
  and 6.35 mm apart on the one that grazes a boss and a recess, where
  PureCutCNC cuts into both; that strict comparison is ignored and
  waits for the maintainer. The fixtures are in inches; no constant a
  parallel finish reads in project units binds in either. **A Surface
  Finish is generated and not exported**, as a rough is: `check` and
  `export` stop at the safety pass's "takes operation's tool outside
  the material it may cut" until slice 12. Not built: the ridge heights
  of acceptance 179 through the simulation (slice 19), the Operations
  panel's editor (slice 12). A finish *Around the model* in a Pocket
  not much wider than the model reaches a cutter's radius past the
  outline whatever the Pocket's walls: nothing here knows them, and
  `surface_finish_outside_rough` (slice 12) is what will say so. To
  look at in slice 21: a height reads every cell under the cutter, so
  the cone's 189 passes take about five seconds in the tests' build.
- Slice 10, parity (the maintainer's decisions of 2026-12-02). **The
  two rough fixtures are compared in millimetres**: upstream's 0.001
  margins and its thinning tolerance are in project units, 25.4 times
  ours in the inch fixtures, which put its wall ring 0.058 mm farther
  out; converted, the wall rings agree to 0.0001 mm on the block.
  **Round corners stay and corners are not compared**: a corner's
  neighbourhood is the disc of `2.42 · g + 0.05` mm round a turn of
  upstream's of more than 20°, `g` its distance from our cuts (2.7 mm
  at most on the block). Asserted: levels exactly; on the block's six
  wall-only levels both ways within 0.01 mm outside corners (measured
  0.0000) and our ring never farther from the model inside one.
  **Under a Pocket the ring follows the model at the floor**
  (upstream's `useModelFloorEnvelope`): for a user, where a model
  stands in a recess a Pocket cut, the rough rings what of the model
  stands above the recess floor and no longer clears again over the
  parts of the model the floor buries; the model-in-pocket case went
  from 3,960 mm of path a level to 192 mm, and upstream's cuts are
  within 0.02 mm of ours (0.0188: each rings its own thinned section,
  tolerance 0.0159 mm). Upstream cuts that ring in twelve pieces with
  gaps; ours is whole. **Not matched as decided, and open:** on the
  block's thirteen levels that clear inside the envelope the rings
  differ by up to 0.753 mm away from any corner, often by exactly half
  a step-over. Two causes: round rings from the model meet the rings
  from the wall elsewhere than mitred ones, and `pocket::rings`' step
  thins a ring that came through a boolean and steps half the flatten
  tolerance further (0.0074, 0.005, 0.005 mm on the first three
  steps), which moves the innermost ring. Held at 0.8 mm; the 0.01 mm
  comparison there stays ignored. **The 0.1 mm ceiling on a finish's
  cell was tried and not kept**: it brings the dome's ride down (ball
  0.55 to 0.30 mm, tapered 1.08 to 0.29, flat 0.61 to 0.21, V 0.65 to
  0.21) but the flat cutter on the cone then rides 0.326 mm where the
  sweep's own bound for a 0.1 mm cell is 0.171, so something other
  than the cell holds it up there; two more of slice 11's tests moved.
  It waits on that being found.
- Slice 11, accuracy (after the sweep's 0.14 to 1.08 mm).
  **What held the cutter up was found before anything was changed**
  (`where_the_ride_comes_from`, a diagnostic in the strategy's tests).
  At the worst place of a 6.35 mm end mill on the cone, 0.47 mm
  straight up: 0.27 from the grid's 0.397 mm cell (0.16 a cell holding
  its highest, 0.11 measuring to its nearest point), 0.09 from straight
  moves between heights half a cell apart on a surface that is steps,
  0.11 from squaring those steps, nothing from merging, the leave or
  the floor; a 3.175 mm ball on the dome, 0.52, all of it the cell. And
  the sweep itself: its 289 probes miss a cone's apex under a flat
  cutter by 0.30 mm, which is what put the 0.1 mm trial at 0.326
  against a bound of 0.171; the generator was at 0.06 there. **A finish
  now drops its cutter on fine cells of 0.04 mm or less, made only
  where a cutter comes near touching** (`surface::refined`, tiles of
  64 × 64 cells under the highest of every four, at most 2 048 held),
  **and asks the drop over each 0.03 mm step of a pass, not at its
  points**: a point is as high as its two steps ask, so no move is
  under the surface anywhere along it, with no rule for a cliff
  (`cliffs.rs` is gone) and nothing assumed between two heights. One
  code path for meshes and heightmaps; exact triangle drops were
  weighed and left, since four cutters' contact with an edge is four
  derivations and a heightmap would still need the grid. **Merging no
  longer lets a move under a point** (it allowed 0.002 mm): moves pass
  at most 0.004 mm over, end on a point where one holds them up and
  over the last point otherwise, and never above the pass's highest
  point. **The sweep measures along the surface's normal** and
  straight up, at 0°, 30° and 90°: under the shape nowhere (10⁻⁶ mm
  allowed, where it was 0.01); off it, normal and straight up at 45°
  or less, mm: dome flat 0.069 and 0.072, ball 0.073 and 0.071, V
  0.065 and 0.068, tapered 0.074 and 0.072; cone 0.056 and 0.073,
  0.055 and 0.072, 0.053 and 0.069, 0.056 and 0.073; wedge 0.024 to
  0.026 and 0.025 to 0.028 (0.10 allowed; before: up to 0.49 and
  0.49). Straight up over the dome's lowest band, 10 mm a millimetre,
  is up to 0.16 mm and is not a measure of what is left. A wedge as a
  mesh and as a 16-bit picture: 0.0054 mm apart at most (0.01
  allowed; 0.009 before). **Parity:** both layouts exact as before.
  The cone is never below PureCutCNC and at most 0.075 mm above (bound
  0.08, from 0.09), now by the apex, where PureCutCNC's cell centres
  are under the cone; the block's walls within 0.745 mm (bound 0.8,
  from 1.3), and on the grazing pass DreamCarve now drops into the
  recess as PureCutCNC does, the recess being wide enough, and still
  climbs the boss PureCutCNC cuts 0.06 mm into: 5.08 mm apart, from
  6.35, its strict test still ignored. Both cases are swept against
  their own triangles. **Time**, in the tests' build, before and
  after: the cone case 5.6 and 3.5 s, the block 0.07 and 0.16 s, a
  150 × 100 mm relief with the 3.175 mm ball at a scallop of 0.05 mm
  0.8 and 3.7 s (39 s unoptimised), 300 × 200 mm at four million cells
  12.7 and 24 s; moves 4 386 and 5 537, 248 and 252, 74 720 and
  64 478, 365 906 and 425 889. Heights along the passes are now
  bounded at 40 million (`MAX_HEIGHTS`), moves still at 10 million.
  Changed in tests that are not S23 to S26: the work-bound case's
  third fraction and second name, `merged`'s last point, and how the
  floor test adds up what is under 7.9 mm (a ramp is now one move).
  For slice 12: the safety pass holds a finish to `Refined::drop_mm +
  leave − 0.001`, on `Surface::refined`, not to `drop_tip_mm` on the
  grid, which is above the generator's heights. For slice 21: an
  unoptimised build is ten times slower, so `dc-cam` wants the
  optimised dev profile `cavalier_contours` has; a heightmap's fine
  cell is `highest_over`, exact and not quick; the points on a steep
  slope are 0.03 mm apart where the fine cells' steps do not merge.
- Slice 10, coverage. **The block's ignored strict
  comparison is replaced by what is cleared**
  (`surface_block_rough_coverage`): the plan swept by the cutter along
  each program's cuts, DreamCarve's arcs along their curves, every
  0.05 mm, on the thirteen clearing levels. PureCutCNC alone clears
  the tips of the envelope's four corners (12.5 to 13.6 mm² a level,
  1.08 mm deep, the mitre) and nothing else farther than 0.0074 mm
  from what DreamCarve clears. DreamCarve alone clears 0.91 mm²
  beside the model's corners up to the plate's top, 0.0023 mm away
  from corners. **One place does not agree and is asserted as it is:**
  on the five levels above the plate DreamCarve clears 1.9 mm² beside
  the boss that PureCutCNC leaves, up to 0.38 mm deep at (39.15,
  25.4) and 0.32 mm at (24.4, 25.9), the second outside any corner's
  neighbourhood: PureCutCNC's innermost ring there runs in an ear up
  to 0.9 mm outside the boss's offset. DreamCarve's cuts are 2.6035 mm
  from the model's section at the nearest, the radius and the leave
  exactly. The rough tests read an arc as its chord; the coverage test
  does not.
- Slice 12, the safety pass. **A finish is held to the surface its
  generator used, at the generator's own step**: every cutting block
  is read at its ends and every 0.03 mm between against
  `Refined::drop_within_mm + leave` on `Surface::refined` of
  `surface_finish_cell_mm`, the floor (`floor_at`), the domain
  (`domain_holds`) and the kept material (`clear_within`). **The
  tolerance is the program's rounding and no more**: half a unit in
  the last place, measured at 0.000500 mm in millimetres and
  0.001268 mm in inches on all six post-processors; so 0.0005 mm and
  0.00127 mm in height, and the same on X and Y, which the drop and
  the kept test are given as slack in plan, because a flat cutter's
  edge rounded across a fine cell's side reads a cell the generator
  did not (found by the first test of it: the drop jumps). Capped at
  S24's 0.01 mm: a post-processor writing inches to three places is
  refused. **A rough is held to its levels' areas, not to
  `Surface::domain`**, which for a rough is wider than anything it
  cuts: `surface_rough_areas` gives, from the project and before any
  path is laid, what each level clears, and a block passes when it is
  in a level's area at or below its height as a Pocket's is in its
  region (S9's slack, no arc-fit tolerance). `rough.rs` was split for
  it (`level_areas`, then the cutting), the goldens unchanged.
  **A finish *Around the model* in a recess now keeps the recess's
  walls** (`boundary::recess`, `within_walls`): its domain is the
  cutter's radius inside the deepest containing Pockets' area, and
  outside that area is kept as outside *Inside shapes*; a rough,
  *The whole stock* and *Inside shapes* are as they were. Functional
  145 says so. **No arc is fitted to either kind**; a rough's own arcs
  (the Pocket code's corners, a helix) are kept and held as its lines
  are; the pass reads a surface span with arc fitting off, so an arc
  there is the toolpath's own or S6 refuses it. Three errors,
  `BelowSurfaceFloor`, `InsideModel`, `InKeptMaterial`, each with the
  operation, the line and the point; rule 17 in the book's Safety
  chapter. **Export is open**: `check`, `export` and the window's
  export write both kinds on all six post-processors and both splits.
  Acceptance 190's four projects (the relief example with a rough and
  a finish before its cut-out, the same 2 mm up and 2 mm down, and a
  lake bed from a 32 × 24 picture) are built by
  `dc-job`'s `tests/surface_programs.rs`, with the relief's own end
  mill and a ball nose of its rates, and held to 66 committed programs
  in `crates/dc-job/tests/expected/surface/` (2.1 MB; `DC_BLESS=1`
  writes them). The four PureCutCNC cases are written through the pass
  in `dc-gcode`'s `golden.rs`, and each rough's program is held to
  `program.nc` in its levels, to 0.001 mm; where the rings run stays
  compared at the toolpath in `dc-cam`, since a program-level
  comparison would be the same one again. S26 on written programs is
  S10 of the pass, and a test on every fixture and post-processor;
  a tool with no spindle speed writes no program for either kind.
  **Open, found here and not closed:** a rough protects what its
  levels' sections show, so a model widest between two levels under an
  overhang (a ball on a stem) is cut into by the bulge between them,
  `step² / (8 r)`, when it leaves nothing beside the model; generator
  and check share it. And `Surface::domain` of a rough is still the
  wide one, which `surface_finish_outside_rough` (the second worktree)
  should not take as what a rough clears: `surface_rough_areas` is.
  Nothing of this has been cut on a machine. For slices 15 to 18: the
  check knows no strategy. Any finish is held at every 0.03 mm to
  `drop_within_mm` on the surface of `surface_finish_cell_mm`, so a
  new strategy must put every point of every move at or above
  `Refined::drop_mm + leave` there (a Waterline's rings from sections
  will not be, without being dropped onto it), keep its points in
  `Surface::domain`, and write straight moves; `Held::of_finish` is
  unresolved until `surface_finish_cell_mm` answers for the strategy,
  which is where one is let in. A slope range narrows the domain in
  `Surface`, and the check follows it there.
- Slice 12, joined (the second worktree's panel, warning and gouges
  merged into the safety pass's branch; one conflict, in `dc-job`'s
  `tests/build.rs`, where both sides had rewritten the two export
  tests: the safety pass's are kept, export being open, with the
  panel side's four tests of the warning). **`export_closed` is gone**
  with its call in `emit`, its sentence, the window test that held it
  (now `the_export_step_says_a_surface_operation_is_ready`) and its
  review picture (`h15`, made again: *Ready to export*, two programs).
  **`simulating_changes_no_program_of_a_surface_operation` runs**: on
  each split the programs, or the refusal, are the same with the
  simulation built, stopped and never opened; the relief on GRBL
  writes four programs over two splits and is refused one program
  with tool changes, as any two-tool project on GRBL is.
  **What "cleared" means in `surface_finish_outside_rough` now.** A
  point of the stock is cleared by a Surface Rough (enabled, before
  the finish, sharing a target) when, at one of the rough's levels at
  or above the finish's floor, a disc of the rough's cutter's radius
  can be over the point while wholly inside that level's `bounds` as
  `surface_rough_areas` gives them (the rough's boundary at the level,
  less the models it does not name, and in a recess only the Pockets
  whose floor the level is at or above), the stock's own edge not
  being a bound. So it is no longer read from the rough's
  `Surface::domain`. Not counted against a rough: its radial leave
  (the finish's to take); anything it left because of a model it
  names, over it, beside it or in a corner of it (rest material, the
  gouge check's uncut material to show, and a warning on nearly every
  relief if it were counted); the corners its round cutter leaves at
  the stock's own corners (no boundary can be widened to reach them).
  Counted: every other edge, whose inside corners the rough leaves
  round by its radius, so a smaller finish cutter inside the same
  shapes, beside a neighbour or in a recess is told by how much,
  `(R_rough − R_finish)·(√2 − 1)`. A rough with no level that clears
  anything at or above the finish's floor clears nothing; a rough
  that stops above the finish's floor is counted by the levels it
  has, and the layer under them is not weighed. A Pocket counts as
  before. **A finish in a tight recess is no longer warned of for
  passing the walls**, which it now keeps: the case of slice 12's
  fourth test went from 1.175 mm and more to nothing with the
  Pocket's own cutter, and to 0.66 mm with the 3.175 mm ball, the
  recess's corners the Pocket's 6.35 mm cutter left round. Cost: the
  warning now makes each counted rough's level areas again (its
  sections, not its paths) whenever `project_checks` runs.
- Slice 12, the rough's overhang gap, closed. **A level keeps out of
  everything the models have at or above it, not only their sections
  at the levels**: `protected(z)` is the section at `z`, what was
  protected above, and the plan of every down-looking face of the
  meshes between `z` and the level above (`surface::shadow`). A flat
  cutter is a cylinder from its tip up, so what it must stay `R` from
  is the plan of the model at or above its tip; a point of that plan
  in no section is under a face that looks down between two levels,
  so those faces' plans are all that was missing, exactly, with no
  slicing between levels and no tolerance. **This departs from
  PureCutCNC**, which protects its levels' sections alone
  (`protectedAbove`) and cuts into a model that is wider between two
  levels than at either; S24 says the cutter stays out of the model.
  Measured on a ball of radius 10 mm with 6 mm levels either side of
  its equator, leaving nothing: 0.4805 mm inside the ball before
  (`r − √(r² − (step/2)²)` = 0.4606 predicted for a round ball,
  `step²/(8r)` = 0.45; the rest is the ball's facets), and nowhere
  inside it after, swept every 0.05 mm against its own triangles;
  with 0.5 and 0.3 mm left, the leave is whole round the equator
  (0.378 mm of it was gone). The sweep counts what of the model is
  more than 0.000025 mm above the tip: a section is taken a millionth
  of the model's height above its level, which on a shallow face was
  0.000013 mm of plan on this ball, as it is on every shape and was
  before. **The flaw was narrower than reported**: upstream's solid
  floor takes a section over 95 % of the outline as the whole outline
  below, so the equator was kept whenever the level above it was
  within 0.2236 r; the first ball tried, with 4 mm levels, showed
  nothing. **A file's winding is not trusted blind**: only a part of
  a mesh that is closed, wound one way throughout and of positive
  volume gives its down-looking faces alone; any other gives every
  face that is not a wall. A heightmap has no such faces and its
  levels are its grid's contours as before. **Nothing else moved**:
  a model with no face that looks down above its foot has none of
  these plans, so both PureCutCNC rough cases, the mesa and the
  mushroom, and acceptance 190's 66 committed programs are
  unchanged, and the two golden cases take 1.75 s and 0.04 s as
  before. **The safety pass no longer shares the flaw**:
  `surface_rough_areas` is the same corrected areas, and a block of
  the ball's program moved to where the old rule ran (0.46 mm nearer
  the axis, and 0.046 mm) is refused as `InsideModel`; the pass's own
  slack there is the program's rounding and the flatten tolerance,
  0.011 mm. New: `dc_geometry`'s exact shape `ball` (not one of
  `all()`). Not done: the cost on a dense mesh with many undersides
  (a bust) is not measured, and its level's corners count against the
  same 50 000 budget, so such a level may now be refused as too dense
  where it was cut; nothing of this has been cut on a machine.
- Slice 22, the book, first part. **The quick starts' files are
  DreamCarve's own, built from code** (`dc-job`'s
  `tests/book_fixtures.rs`, into `tests/fixtures/book/`): the relief
  example's mesh as an STL; a 120 × 90 depth chart of a made-up lake
  with an island, from a polynomial; and two exports of the tray
  (pocket 6 mm, then 9 mm) standing in for a modeller's, so the round
  trip is run in the tests with no modeller. Nothing was downloaded.
  **The chapter runner gained two steps**: `prints`, the last command's
  output compared line for line (used only where it does not hold a
  path or a time), and `copy FROM TO`, the re-export; `paste` now
  replaces an empty `"operations": [],` on one line. **What the build
  does that the chapters say plainly**: *Around the model* round a
  heightmap whose edge is at the stock top cuts the margin outside the
  picture down to the model's bottom (the lake chapter cuts it out with
  the cut-out); a finish keeps above a tab wherever it could touch it,
  so `simulate` lists uncut material beside each tab of the relief; the
  slope range is checked and refused by name, not cut, and has no rows
  in the editor. The modeller recipes are marked *Not yet verified*
  with each program, none being installed. One generator,
  `book::models_screenshots`, writes the eleven pictures, and is
  ignored as the other generators are (55 ignored).
- Review fixes. **A marked control has one tooltip**: its problems,
  with no help stacked under them (`g5`, `h7`); the help stays on the
  label's hover, the help line and the description. `experience.md`
  said to stack them and is amended; every field changes, the Stock
  step's included, since all draw `widgets::problem::hover`.
  **The model sheet's preview stands a model's lowest point 0.01 mm
  above the bottom**, which the renderer draws as cut through (the
  lake's black hole); **no height is exaggerated**: the relief looks
  flat because it is shallow (2 to 8 mm on 60 mm), as on the Simulate
  step, and the spec has the preview show the model as it stands.
  **The model sheet's File row is unchanged**: it is the path cut at
  its start with the whole as its tooltip (`row::path`), exactly as the
  drawing and picture sheets and `experience.md`'s "Sheets" have it.

- Slice 15, the slope range, built in the second worktree and merged
  (recorded here by the coordinator; the slice's agent was told to
  leave the worklog alone). **The slope is measured on the operation's
  own coarse grid**, one cutter-location height a cell, the larger
  one-sided difference per axis, with upstream's centre-distance kernel:
  the conservative kernel pushed the meeting of two ranges out to 1.9
  cells, and the fine cells would add noise at the edge and build every
  tile. On the hemisphere 0–45° and 45–90° have no gap and no overlap on
  any pass and meet within a cell and a half of the 45° circle
  (acceptance 182 amended from "a cell"). Passes keep the unfiltered
  layout and are clipped half-open at cell edges; links must stay
  inside the domain. An invalid or too complex range is an error. The
  safety pass checks `Surface::domain`, which holds the slope domain;
  slice 16 confirmed a slope-limited Parallel exports on all six
  post-processors.
- Slice 16, Waterline, built in the second worktree and merged. **A ring
  is held at `max(drop + leave, level − h(R), floor)`**: every ring is
  projected to contact, also with a stock to leave (upstream projects
  only with none), and never falls below the height where the cutter's
  rim is at its level. Rings stand about 0.07 mm off the section beyond
  `R + leave`, so a ring beside a wall is not held up by the wall's top;
  Around the model reaches that much further. **Adaptive is one simpler
  scheme** than upstream's bands, tip stacks and caps: each level's band
  filled inwards a spacing apart, a top touched at its middle; no coarse
  ring is suppressed; rings are cut depth-first by containment. *Both
  ways* is refused (`SurfaceRingDirection`) and hidden. Sweep: never
  into the wedge, cone or dome for the four cutters, at most 0.077 mm
  off. Cone parity: levels exact, the 70 level rings 0.040–0.072 mm
  outside upstream's. The tests went in with the code, not first.
  Found by the book's writer afterwards, to fix: rings on flats and
  tops come only with Adaptive on, where functional 144 has them
  always; a Both-ways Parallel switched to Waterline is left with no
  Direction and refused; the Step-down field shows the tool's value
  while a scallop height sets it; a scallop height with Slope from 0
  gives a step-down of 0.

- SVG import and deep input (the maintainer's decision of 2026-12-02,
  "fix it now"). **Confirmed first**: an SVG nested 100,000 groups deep
  overflowed the stack and aborted the process, on a 256 KiB thread and
  on an 8 MiB one alike; an element of 60,000 attributes imported in
  7.8 s (5,000 in 0.05 s, 20,000 in 0.73 s: pairwise); ten DTD entities
  each holding 50 groups and a reference to the next made a file 51
  deep in its text and 500 deep parsed, and it imported. The deep cases
  run in a child process (the test binary run again on one test), so a
  stack overflow is a failed test and not a lost run. **Fixed with one
  scan before every parse of an SVG's bytes** (`svg::within_xml_limits`,
  run by `import_svg`, image prep's `walk` and `inspect_root`; the
  3MF reader's `over_limits`, moved to `xml_limits.rs` and shared,
  which never recurses): elements nested more than 256 deep
  (`MAX_SVG_DEPTH`, the root and every element that holds others) and
  an element of more than 256 attributes (`MAX_SVG_ATTRIBUTES`) are
  refused as `SvgTooDeep` and `SvgTooManyAttributes`; every SVG in the
  repository is 4 deep at most with 9 attributes at most, Inkscape's
  `sodipodi:namedview` about twenty. **The scan fails closed** (after a
  security review found that a quoted `>` in a DTD let it resync in the
  wrong place and hide depth): **an internal DTD subset, and any
  `<!ENTITY`, `<!ATTLIST`, `<!ELEMENT` or `<!NOTATION` anywhere, is
  refused** (`SvgDeclarations`); a plain DOCTYPE is stepped over to its
  first `>` outside a quoted literal; comments, CDATA and processing
  instructions end at their exact terminators; and an unterminated one,
  a `<` inside a tag outside a value, or anything else after a `<` is
  refused where it starts (`SvgMalformed`, with the byte offset). Why it
  matters: `usvg` parses with `allow_dtd: true`, and `roxmltree` expands
  an internal entity's markup into elements, ten references deep and
  255 references under each, with no bound on references at the top
  level, so a DTD can make a file far deeper and larger than its text;
  it loads no external entity. No SVG in the repository has a DOCTYPE
  or an entity. Older Illustrator saves that declare their namespaces as
  entities in an internal subset are refused now; Inkscape writes no
  DOCTYPE. A property test holds the scan's depth to the depth 5,000
  generated documents were built with, with comments, CDATA, processing
  instructions and quoted `>` among them. `malformed_svg_is_an_error`
  now expects the scan's `SvgMalformed` for `<svg`, and usvg's error
  for XML the scan reads and the parser refuses. The 3MF reader shares
  the scan and refuses the same (as unreadable, naming the byte).
  **SVGZ is refused by name**
  (`SvgCompressed`) before anything inflates it: it was never read (the
  root was read as UTF-8 after usvg had inflated and parsed it), no
  sheet or filter offers it, and the decision not to support it needs
  no inflation limit. Nothing else parses XML from a user's file: DXF
  is text of its own, the tool library is Fusion's JSON (`serde_json`, which stops at 128 levels), and the 3MF
  reader has its own limits (128 deep, 96 attributes). `CHANGELOG.md`
  says it under Fixed.
- A 3MF that requires an extension (the maintainer's decision of
  2026-12-02). **Refused, as the specification says** (3.4):
  `MeshExtensionRequired` names each required extension by its
  published name, namespace and the prefix the file lists. The core is
  the one namespace the reader supports; it reads nothing of the
  Production, Beam Lattice, Slice or Materials extensions, so none is
  listed as supported (a prefix of the core namespace itself, listed as
  required, reads). A listed prefix the model never declares makes the
  file invalid and is refused first (`MeshRequiredPrefixUndeclared`).
  An extension only declared is still a note, `MeshExtensionIgnored`,
  which lost its `required` field. The limits stand (64 namespaces, 64
  prefixes). `tests/fixtures/models/extension.3mf`, which requires the
  production extension, is now the refused file; its old role went to a
  new fixture, `extensions-declared.3mf`, the same file with nothing
  required, which the app's sheet test and the review's `b5` picture
  use (`b5` not taken again here).
- Waterline, flats and tops with Adaptive off (the book's writer's
  finding). **Tops and the areas at a flat's height are filled whether
  Adaptive is on or off**, as functional 144 says; only the other bands
  between levels are Adaptive's. Upstream fills tops and bands only
  with its refinement on, so this departs from it where the spec does.
  The work bound that may space added rings wider now counts the
  filled tops and flats with Adaptive off. Four tests that counted every
  ring as a level's (`one_boss_is_finished_before_the_next`,
  `a_ring_is_not_cut_twice`, `the_leave_is_left_beside_and_above`, and
  the cone's acceptance 180) now count the levels' own rings; the boss's
  flat top is filled as well. The cone golden (`surface-cone-waterline`)
  and every Waterline in the book have Adaptive on and are unchanged.
- Waterline, a scallop height with *Slope from* 0 (the book's writer's
  finding, confirmed: `spacing · sin 0° = 0`, refused as an invalid
  step-down). **A least slope of 0° is taken as none: the step-down is
  reckoned at 30°.** Upstream (`scallopHeight.ts`,
  `finishScallopWaterlineStepdown`: `finishSlopeMin ?? 30`) takes 0 as
  it is and comes to 0, then falls back to the operation's step-down
  only for a null; a range from 0° is every slope, which is what no
  range means, and Waterline fills flats with rings of its own, so no
  slope of 0 is a reason to space levels. Any other least slope is its
  own. **A step-down under 0.01 mm (`MIN_WATERLINE_STEP_DOWN_MM`),
  typed or from a scallop height at a degree or so, is refused** as
  `SurfaceStepDownTooSmall`, naming the step-down and the least; one
  that is not a positive number is `InvalidStepDown` as before.
  `surface::scallop_step_down_mm` is the one place the step-down a
  scallop height sets is worked out: the generator cuts with it and the
  editor's Step-down field shows it. The design spec also takes the
  book's finding that the scallop height is empty by default (the
  stepover spaces the passes), where functional 144's table said "from
  the tool's stepover".
- Waterline, switching from a *Both ways* Parallel (the book's
  writer's finding). **Choosing Waterline for a finish set to Both ways
  sets Direction to Conventional**, the default, in the same command
  and undo step (`editor::surface::with_a_ring_direction`, from
  `editor::choose`); Climb and Conventional are kept. Tested through the
  command (`dc-app`'s `surface_waterline.rs`) and the window's
  accessibility tree (`surface_ops.rs`, a hunk of its own).
- Waterline, the Step-down field while a scallop height sets it (the
  book's writer's finding: it showed `tool's: 1.5 mm` while 0.36 mm
  was cut). **The field shows what is cut with**: read-only, with
  `scallop height's: 0.3552 mm` in its place and the reason as its
  tooltip (*Set by the Scallop height: … the spacing it gives times the
  sine of Slope from …*), a value the file holds greyed and kept for
  when the height is cleared. The value is `dc_job::scallop_step_down_mm`,
  the generator's own (`surface::scallop_step_down_mm`), in the field's
  own precision (four places in millimetres). The review's Waterline
  pictures (`h8` to `h10`) were not taken again.
- The floor round a heightmap (the maintainer's decision of
  2026-12-02). **Outside a heightmap's rectangle the surface continues
  flat at the picture's edge height**: each point takes the height of
  its nearest point of the rectangle's border, a corner's pixel beyond
  a corner (`HeightSamples::nearest` and `at_nearest`, the one rule).
  Meshes are as they were. Every reader has it: `Picture::highest_over`
  adds, for the part of a cell off the footprint, the highest over the
  box its corners' nearest points span (never below the continued
  surface, at most the rise across the cell above it), so the
  strategies' grids and fine cells see it; a heightmap's sections are
  taken over its rectangle and all of `Surface::area`, so a rough's and
  a Waterline's levels keep above it; `Surface::floor_at` rises to it
  off the rectangle, capped at the stock top; the safety pass makes the
  same `Surface`; the simulation keeps it (`world_surface`,
  `Design::keep_unless_asked_lower`) where a Surface Finish of the
  heightmap reaches (its domain and its cutter's radius), except in a
  cell an operation asks lower on purpose. Kept everywhere, the lake's
  cut-out was a 38.9 mm² gouge, 12 mm deep, at its leads, which cut
  stock beyond the asked trench; so the kept margin is where a finish
  follows it, and farther out it is stock, as beside a mesh (`dreamcarve
  simulate` of the whole lake: no gouges, a test now). Nothing is material above the stock top: the grid is capped
  there as before, `floor_at` and the kept surface too. A heightmap
  whose rectangle is partly off the stock continues the same way, and
  no operation cuts off the stock. **A by-area rough of several
  targets** now keeps each part above all the targets' sections
  (`whole_of`): the block's part of the relief had cut the terrain's
  margin, which no outline holds. **The lake quick start**, rough and
  finish without the cut-out: uncut material from 166.2 mm², up to
  5.644 mm, to none; the margin 0.3 to 1.2 mm outside the picture was
  cut to 6.3 mm (5.7 mm under the shore) and is now at the shore,
  within 0.0000 mm, over 7,282 cells. **Committed outputs**: the twelve
  lake-bed programs of acceptance 190 were made again (`DC_BLESS=1`;
  the finish's lowest point in the margin went from 2.583 mm under the
  stock top to the stock top, and the rough is one level of 170 mm² of
  the hollow, 35 mm of path, so the test's floor of 100 mm a program is
  30 mm); the relief's programs are unchanged (its model is a mesh).
  Tests changed with it: acceptance 189 compares the wedge as mesh and
  as picture where the cutter is wholly over the picture, within 0.01
  mm and a fine cell's step (the flat cutter 0.0114 mm, the passes
  being read from a different end once they run on past the edge);
  the finish-past-rough message reads 46.47 mm, from 46.5; the
  heightmap-cell property test holds an off-footprint cell to the
  continued surface.
- Slice 17, Constant scallop, built in the second worktree and merged
  (recorded here by the merger; the slice's agent was told to leave the
  worklog alone). `surface/{field.rs, constant_scallop.rs}`. **A
  geodesic field on the surface's grid**, at `min(R/8, spacing/2)`, its
  curves a spacing apart lifted to the fine cells. Acceptance 181's
  ratios: wedge 1.08 (Parallel 4.09), hemisphere 0.88 (Parallel 2.42);
  never below any shape, at most 0.066 mm off. The block's Waterline
  parity was captured with it (`tests/golden/surface-block-waterline`,
  the case in mm): 15 levels exact, rings 0.0646–0.0693 mm outside
  upstream's away from corners. *Both ways* is refused
  (`SurfaceScallopDirection`), a spacing finer than the cell is
  `ScallopSpacingTooFine`; open passes keep their direction; a slope
  range's own edge is not cut. Named limits: 4 M field cells, 100,000
  curves, 10 M points, 40 M heights, 10 M moves. 5.0 s and 200,716
  moves on the 150 × 100 relief, against Parallel's 3.9 s and 64,478.
  Point merging moved from `waterline.rs` to a shared function.
- Slice 18, the cleanup after roughing, built in the second worktree
  and merged (recorded here by the merger). `surface/cleanup.rs`.
  **The levels are the nearest enabled rough's before the finish that
  shares a target**, else the finish's own step-down. Walls are one
  pass at `R + leave` from the section grown from the rough's protected
  area (the walls of a recess and of the boundary are not cleaned);
  floors are concentric rings it lays itself, not a Pocket's (a Pocket
  writes arcs, which a finish may not). An end mill cleans walls and
  floors, a ball nose walls only, other cutters are refused
  (`SurfaceCleanupCutter`). Acceptance 185 holds on the mesa; every
  cleanup point passes the safety pass's finish check; a floor lowered
  0.05 mm is refused. It reuses five helpers of `waterline.rs`
  (`stand_off_mm`, `clipped`, `spaced`, `leaf_points`,
  `entered_nearest`), and its domain's formula is
  `waterline::beyond_mm`'s exactly (a test holds them equal): a finish
  with a cleanup reaches as far past its model as a Waterline. *Both
  ways* cuts the cleanup conventional. The tapered ball nose's scallop
  rule was found already applied in Parallel and Constant scallop, and
  held there by a test.
- The merge of slices 17 and 18 with the 2026-12-02 decisions
  (`5831ea06`, textually clean). **It did not compile**: slice 18's
  `rough::terraces` called `level_areas` without the by-area fix's
  fourth argument; it now passes `whole_of`'s surface, as the rough
  and `surface_rough_areas` do, so a cleanup cleans the terraces a
  by-area rough really leaves. **Semantic interactions checked**:
  choosing Constant scallop for a *Both ways* finish left no Direction
  (the decisions' switch to Conventional knew only Waterline); now
  every strategy but Parallel gets it. `leaf_points`, which Cleanup and
  Constant scallop share, lifts every point to `Surface::floor_at`,
  which since the heightmap decision rises to the continued edge
  height off a picture's rectangle, so both keep above it; Constant
  scallop's field reads the same grid and `Surface::of_finish`'s
  domain, which with a cleanup includes `cleanup::beyond_mm`, and the
  simulation keeps the continued surface over that same domain. The
  Waterline flats-and-tops change is inside `waterline::finish` and
  touches none of the helpers Cleanup uses; after a rough, a
  Waterline's filled flat and the cleanup's floor rings both cut a
  flat, once each. The Step-down field's scallop value is Waterline's
  only (Constant scallop has no Step-down row); a cleanup with no rough
  before it takes the typed or the tool's step-down, not that value
  (left as slice 18 built it). The safety pass builds the same
  `Surface` and passed every surface test unchanged. Follow-ups done
  with the merge: a tapered ball nose's scallop height sets a
  Waterline's step-down while the ridge is inside the ball, else the
  field's with `surface_scallop_not_used`; Waterline's unreachable
  refusal of the cleanup removed (`SurfaceOptionNotBuilt` stays,
  unused); the Direction help is each strategy's own
  (`editor::surface::help_of`); Adaptive's help no longer claims the
  flats and tops; the Step-down placeholder reads `scallop's: 0.3552
  mm`, which fits the field where `scallop height's:` was cut to
  `0.355…`.
- Fixes after the merge, 2026-12-02. **A Waterline ring falls at most
  the cutter's radius below its level**: `z = max(drop + leave, level −
  min(h(R), R), floor)`. Held to `level − h(R)`, the fine tapered ball
  nose `t4` (rim 18.374 mm above its tip) on the 10 mm boss put every
  level's ring, at `R` + 0.07 mm off the vertical wall where it touches
  nothing, on the floor at 5 mm: eleven identical rings, ten skipped as
  already cut (`done`), one piece; on the dome its rings of levels 9
  to 5 fell to the floor the same way. Upstream's `ring.z − R` for a
  ball is now the most any cutter falls, so the ball, the flat end and
  the 90° V-bit are unchanged and so are every golden. A cutter taller
  than it is wide stands where its flank, its tip that far down,
  clears the sections above (each grown by the cutter's radius at its
  height, built level by level along the straight flank): `t4` is
  1.39 mm plus the stand-off off the section at its level, and its
  rings on the boss are 11.825, 10.825 … 5.825 mm, then the floor; on
  the cone 1 mm apart within 0.001 mm; on the dome 1.15 to 1.27 mm
  apart from 48° down to 71°. The cone's apex gets no added ring with `t4`
  now: its own ring is 1.46 mm from the apex, within the 1.59 mm
  spacing.
- **A ball nose is not offered the cleanup's Floors** (the review's
  `h9`: *After roughing* on with the 3 mm ball nose asked for walls and
  floors, the generator refused the finish at once and no field said
  why). Chosen per `experience.md` and the design's "absent, not
  disabled", as a Scallop height is absent without a ball: Floors is
  absent with a ball nose and *After roughing* absent with a V-bit or
  a tapered ball nose (they clean neither); switching it on writes the
  passes the tool cuts, and choosing a tool turns off a pass it cannot
  cut in the same `UpdateOperation` (`editor::set_tool` and
  `Slot::set_tool` now take the project; *Add from library* does the
  same). A file still asking a ball nose for floors shows Floors, so
  it can be cleared, with the refusal on the operation, not on the
  field (no validation problem locates it).
- **The target-editing bar's refusal is drawn as an error** (`h12`):
  `viewport::target_bar` drew a refused click's sentence on the
  `accent.soft` wash, with the `accent` rule and `target` glyph, the
  same tokens as its instruction; the accent is the brand's green,
  which reads as success. While a refusal stands the bar now takes
  `status.error`'s tint, rule and text and the `circle-x` glyph. The
  other bars and strips phase 7 added were checked by their tokens:
  the offer strip is `status.info`, the model sheet's source state
  uses success only for *the same*, the gouge tint is the error's.
- **`SurfaceOptionNotBuilt` removed**: unused since the merge took
  Waterline's refusal of the cleanup out. Nothing else was only its:
  no string, book row, warning page or test named it (`warnings.md`
  and `surface_problems.rs` list neither it nor its message). Removed
  without a failing test first: there is no behaviour to test, and the
  build is the check that nothing raised it.
- Slice 22, the book, second part. **Surface Finish has Constant
  scallop and After roughing**, each with a picture from
  `book::models_screenshots` (`surface-finish-constant-scallop`, the
  relief from the top; `surface-finish-cleanup`, the tray's finish
  editor with Walls and Floors); Waterline gained the ring rule for
  tall cutters; the phase's pages, `CONTEXT.md` and `CHANGELOG.md` were
  checked against the build (heightmap floor, by-area rough, 3MF
  required extensions, the SVG scan). No time is written for Constant
  scallop: `<!-- slice 21: time -->` marks the two places. Left for the
  exit: slice 21's figures in the book (those two places, and the
  estimates the relief and lake quick starts and the strategy pictures
  already quote); the exit-criteria audit; the test parts' table.
- Slice 21, size and speed, built in its own worktree and merged at
  `b4972c66` (recorded here after the merge: its agent was told to
  leave the worklog alone; the measurements and the reasons are in
  `docs/research/surface-size-and-speed.md`). **Same output, faster**:
  `Region::contains_point` leaves out contours whose bounds are out of
  reach (the mushrooms' cleanup 72 → 6 s), a heightmap's fine cells
  are made without allocating and the drop sorts its four cells by
  insertion (the lake's Parallel 18.5 → 8.0 s, acceptance 188
  38.5 → 28.2 s), and the engine's crates are `opt-level = 2` in the
  dev profile too (a relief's finish 47 → 3.9 s in a plain build); the
  committed programs, goldens and sweeps byte for byte. **Smaller**:
  Constant scallop cuts its field curves as chords within 0.002 mm
  (87 to 91 % fewer moves). Parallel's merge left as it is (no more
  than 15 % of its points within 0.005 mm of a line). The preview
  marks a finish's start where it comes down from a rapid. Found and
  left: the mushrooms' cleaned finish refused at export, and the
  benchmark two moves apart in the two builds (both below).
- After slice 21: **a finish's link is held to its domain all along**.
  The benchmark's refused cleanup was a Parallel link on the floor,
  tried against the domain every half cell (0.099 mm there), that
  crossed a tenth-of-a-millimetre inside corner of the domain's edge
  (the mushrooms' outline corners, kept sharp by the outward offset)
  0.0063 mm outside, between two tries; the safety pass reads every
  0.03 mm. `Surface::domain_holds_along` holds a straight move to the
  safety pass's own `domain_holds` everywhere along it (the distance to
  the edge is 1-Lipschitz, so a stretch is halved until its middle's
  distance settles it) and `Cut::link` asks it, so the two agree by
  construction; the safety pass is unchanged. The smallest refused
  field found is ten of the 48 mushrooms in their places
  (`surface_links.rs`: it exports, and every point every 0.002 mm is in
  the domain within the link's 0.005 mm). The full field's cleaned
  finish now exports in 19.1 s. No committed program changed.
- After slice 21: **the benchmark's two builds were given different
  meshes.** The tests' build computed a mushroom's `f32` sine and
  cosine of one angle together (`__sincosf_stret`), the plain build
  apart; 158 of each mushroom's numbers were a unit of the last place
  apart, each a value near half-way between two `f32`s (the cosine of
  0.811578 rad, 0.68835458093, came out 0.68835455179 and
  0.68835461140). The engine is built alike in both profiles since
  slice 21. The parts are now made from series of additions and
  multiplications (`dc-job/tests/parts/`), held to their digests by a
  test that runs, and the plain and the tests' builds write the same
  programs byte for byte. Across platforms the engine's own `sin`,
  `cos`, `hypot` and `atan2` are the platform's and may differ in their
  last bit; CI's byte-for-byte comparisons on three platforms have not
  shown it, and nothing here was changed for it.
- After slice 21: **Waterline's rings are cut as chords** within
  0.002 mm in plan, as Constant scallop's curves, their arcs flattened
  to 0.003 mm so the two stay within the stand-off's 0.005 mm. Moves
  −24 % (relief), −17 % (lake), −23 % (mushrooms); the rest are the
  0.03 mm steps up a slope. No committed Waterline program changed;
  the relief quick start's simulated uncut place by a tab is 0.911 mm
  (was 0.900 mm).
- 2026-12-05: **`main` (0.6.0, `a5e6a34e`) and the file dialogs fix
  (#735, `040a057c`, still open) merged in**, as two merge commits
  (`62e44e68`, `d230de17`), for the maintainer to test the build with
  both. Format: main's 32 (depth passes, tool numbers) is released, so
  it stays; phase 7's v32 → v33 follows it unchanged and no number
  moved. Phase 7's format 33 fixtures and goldens gained format 32's
  keys at their upgrade values (`as_numbered`, `full_steps_first`), so
  no committed program changed; `relief.dcv` and `coaster.dcv` were
  blessed by their tests (new projects' `even` and `in_cut_order`, the
  version and `models`). Copies: a pasted model carries its model and
  joins the operations that cut it (its Surface Rough and Finish) in
  the project it came from, none in another; a linked paste shares the
  definition only when it names the same model; linked copies of a
  model share its Top, as linked copies share top and bottom. The
  modify groups and the Shape menu's Repair Outline are off on a model,
  with the reason; Array, Mirror and Trim are not. Simulation keeps the
  Model layer, the gouges and Stock opacity, which veils the models
  too. A model's Properties are headed *Model*. Every phase 7 file
  dialog (Add model, New from model, the model sheet's Choose,
  Relink, Update from file) asks through `Shell::ask`. The workspace
  version stays main's `0.6.0`.
- 2026-12-06: **the boundary *To the model's edge*, the default** (the
  maintainer's decision, after testing the build: a rough *Around the
  model* cut the maintainer's flat ratchet part, 6.35 mm thick in 6.35 mm stock, free
  all round with no tabs; "3D roughing should not cut the perimeter,
  the profile should do that", and of the new boundary "that sounds
  perfect … it should be the default"). **The rule**: outside the
  targets' united outline the surface continues at the meshes' rim, the
  height they have, seen from above, at the nearest point of the
  outline; the plan is *Around the model*'s. **One definition**,
  `surface/rim.rs` (`Rim::at`, `Rim::highest_over`), read through
  `Surface` by everything: the strategies' grid and fine tiles
  (`models_from`), the sections' grid (the rough's levels,
  `surface_rough_areas`, Waterline, the cleanup's terraces),
  `floor_at`, and `Surface::continued_at`, which the simulation keeps
  where a finish reaches (`finished_to_edge`); the safety pass makes
  the same `Surface` and needed no change. The old boundary is *Around
  the model, down to its base* and keeps `"around_model"`; every sample
  operation, golden and committed program uses it and is byte for
  byte as it was. **Format 33 is unreleased** (`main` writes 32 and no
  tag holds 33), so `"to_model_edge"` joins it with no migration.
  Measured on the tests' shapes: round a 12 mm block in 20 mm stock the
  rough's lowest cut anywhere is 12.000 mm and no finish (Parallel,
  Waterline, Constant scallop, a cleanup) has a point below it outside
  the outline; round a ball of radius 10 on the stock's bottom none is
  below 10.000 mm (the rim reads at most 0.05 mm above it: the facets), each
  finish comes down to within 0.15 mm of it, and the simulated stock is
  nowhere under the rim outside the outline; a block as thick as its
  stock gives a rough `SurfaceNoLevels`, whose message now says why. A
  program lowered 0.05 mm (finish) or 0.5 mm (rough) under the rim
  outside the outline is refused. **Not what the words "no through
  cut" promise in one case**: a model widest at its very foot (a cone,
  a drafted wall) has its rim at its bottom and is still cut round to
  its base; the spec and the book say so. `surface_finish_outside_rough`
  counts a rough to the edge as clearing only the outline for a finish
  with another boundary. The panel's Boundary has the four choices, the
  default first, and one help text that says how deep each cuts outside
  the outline. **Three defects it uncovered, each fixed test-first**:
  (1) `HeightGrid::of_mesh` gave a cell a triangle's highest corner when
  the triangle hung off the grid and its part on the grid was one cell
  (the single-cell shortcut ran on the range already held to the grid);
  a fine tile's corner cell then stood above every coarse cell over it,
  `Refined`'s bounds were wrong, and a drop along a 0.03 mm step came
  out 0.41 mm lower than the drop at its own end: the relief quick
  start's finish, laid out from a different first sample, was refused
  by the safety pass (0.203 mm into its own surface). It failed
  closed; nothing was ever written lower. No golden and none of the 66
  committed programs changed with the fix. (2) What a tab is raised in
  reaches past the tab the cutter leaves, so a continued surface kept
  there, lower than the tab's top, made the cut-out's trench a gouge at
  both ends of every tab (the relief: 8 places, 2.0 mm): a cell raised
  to a tab is cut on purpose and keeps no continued surface
  (`Design::keep_unless_asked_lower`). (3) The rough's "a section over
  95 % of the outline is the whole outline below" counted the margin
  at the rim as section, so a tray as thick as its stock had its pocket
  cut one level deep; it weighs the models' own section now
  (`Section::models_mm2`). **To look at, not changed**: a heightmap's
  sections have held its continued margin since 2026-12-02 and are
  weighed the same way, which may be why the lake's rough became "one
  level of the hollow" then; changing it would change the twelve
  committed lake programs. **The book**: the relief and the tray quick
  starts use the new default with their Profile and tabs (relief: the
  rough 4.000 mm deep at most where it was 7.700, the finish 6.000
  where it was 7.251, 11 min 16 s where it was 11 min 57 s, the split
  finish 17 min 24 s from 23 min 26 s since no Waterline ring goes
  round the tile's upright edge below its rim; the tray's rough only
  hollows the pocket, 1 min 36 s from 3 min 3 s, and its arc warning
  is gone with the ring); the lake's is unchanged but for the name. The
  pictures that show *Boundary Around the model* were not taken again.
- 2026-12-06: **five units for an STL or an OBJ** (the maintainer's
  decision: a spoon modelled in metres, a purchased model that is not
  in the repository, read 0.321 × 0.075 × 0.026 mm): millimetres, centimetres, metres, inches and feet, by
  exactly 1, 10, 1000, 25.4 and 304.8 (`MeshUnits::mm_per_unit`, the
  one place). Five choices are a dropdown, as `experience.md` has it
  for more than four, with nothing chosen and the error's outline until
  one is. The sheet says when the size comes to under 1 mm or over
  10 m; it is a hint and does not stop the model being added.
  `--units mm|cm|m|inch|ft`; `init` shows a project made from a mesh in
  inches or feet in inches, and refuses cm, m and ft for a drawing or a
  picture. The sheet outlines the dropdown and writes
  the reason under it; a model over 6 m from the origin is still
  refused when it is added, by the limit there was.
- **A model is drawn as its own mesh (2026-12-06).** The maintainer
  imported a spoon and saw it with a flat bottom: the sheet's preview
  and the Model layer drew `Design::kept`, the model's heights from
  above, through the stock's renderer. Now a mesh pass in that
  renderer draws a model's own triangles (`sim/renderer.rs`
  `set_mesh`/`set_models`, `overlay.wgsl` `vs_model`): one vertex
  buffer a model in its own space, kept by `Model::key`, and one
  instance row a visible instance (`dc_app::sim::{drawn_models,
  model_place, normal_map}`), so copies share triangles and a move
  sends a matrix. Nothing is culled; a face is lit from the side it is
  seen from. A heightmap is the solid under its surface
  (`heights_mesh`). **The Model layer draws the models with the stock,
  not in place of it** (design open question 10, superseded): the
  models first, then the stock, opaque or as Stock opacity's veil, so
  the stock hides what it covers and a model shows where the cut has
  reached it; a model is drawn a cell and a half toward the eye so a
  finished surface does not flicker between the two. The tints, the
  tool and the read-out are the stock's as without the layer. With no
  run the stock is its outline. **The eye may go under the bed** while
  a model is shown (`OrbitCamera::orbit_free`, `hold_above`), where
  the bed is not drawn and the stock has an underside (`vs_bottom`).
  The sheet's preview of a mesh is the same pass with no stock
  (`ModelImport::preview_mesh`); a heightmap's, and the no-GPU
  picture, are as they were. `Design::kept` is unchanged and still
  what the checks compare; `SimView` no longer builds a heightfield of
  it. ADR-0003 has a second amendment; functional 133 and 134, design
  "Seeing a model", the book's Models and Simulation and the changelog
  say so. Tests: `dreamcarve-app/tests/model_mesh.rs` (rendered
  frames), `dc-app` `sim::model`, `sim::camera`, the renderer's unit
  tests; review pictures `i1` to `i8`, with `b1` to `b5`, `e1`, `e2`,
  `e4`, `e6` and `g4` taken again. Not done, and said in the review
  README: a *Bottom* view preset; triangles are made on the window's
  thread when a model is first shown (about a tenth of a second for
  a spoon of some tens of thousands of triangles, more for a file at
  the 2 000 000 cap).
- 2026-12-06, **the two lines joined** (`d238a2ec`: the boundary and
  the units on one side, the mesh display on the other). The first
  gate on the merged tree: fmt, clippy, the headers (707 files),
  `mdbook build` and `cargo doc -D warnings` clean; 4,779 tests passed,
  1 failed, 59 ignored. The one failure was the join's:
  `model_mesh::the_sheets_preview_turns_a_mesh_over` clicked a
  *Millimetres* radio button where Units is now a dropdown of five, and
  `review::phase7_review` (ignored, so not counted) did the same for
  `i1`; both use `common::choose_units`. Checked where the two meet and
  found nothing else to change: the sheet's preview draws a mesh scaled
  to its box, so a unit changes the facts line and not the picture; the
  Model layer keeps a model's triangles by `Model::key`, which holds
  the units, and `Model::local_mesh` applies them (a test now:
  `a_models_triangles_follow_its_units`); what is *kept* for the checks
  continues at the rim outside a model's outline where a finish *To the
  model's edge* reaches, and what is *drawn* is the mesh alone, which
  has nothing there, so with the stock veiled a gouge in that margin is
  tinted on stock with no model under it: said here, not changed.
- 2026-12-06, the maintainer's corrections, each test-first.
  **`surface_frees_model`** (a warning): a surface operation whose cut
  round a model reaches the stock's bottom along the model's whole
  outline frees it with nothing holding it. `surface/held.rs`,
  `Surface::frees`, from the surface alone (S22): round the outer edge
  of each piece of the targets' united outline, every 0.5 mm, at the
  point where the cutter's centre runs, off the stock nothing joins the
  model, where `domain_holds` is false the stock holds it, and else the
  lowest the tip may be is the floor, a tab's top and the continued rim
  (with a rough's leave above); under 0.2 mm of stock holds nothing
  (`FREE_SKIN_MM`: the project's own through-cut measure is exact, and
  a rim read from facets never is; **for the maintainer to confirm**).
  The cone on the stock's bottom warns to the model's edge, raised 1 mm
  it does not, nor a block or a ball; *down to its base* a block, a
  ball and a cone on the bottom all do; a tab of an enabled Profile
  holds a model. Eight tests that listed a fixture's exact warnings now
  set this one aside (`but_freed`): their shapes stand on the stock's
  bottom and are cut to their base, as upstream's are.
  **`surface_no_room`** replaces the error `SurfaceNoLevels`: the
  maintainer's flat ratchet part (6.35 mm in 6.35 mm stock, teeth 3 mm
  deep on a 12 mm pitch) had its export stopped by a rough with
  nothing to cut. The level logic misses nothing: a valley is 4 mm
  wide at the first 2 mm level, narrower than the 6.35 mm end mill,
  and a 3.175 mm cutter clears every valley at every level it fits
  (a test on the generated bar, `shapes::toothed_bar`). Nothing to cut
  is now a warning that says which (nothing above the models inside
  their outline wide enough for the tool), as `pocket_no_room` is, and
  the other operations export on all six post-processors. Left as it
  is: the rough's tool still gets a program of its own with no cut in
  it, and a rough that fits nowhere still counts as having cleared its
  bounds for `surface_finish_outside_rough`.
  **A finish is told how deep it really cuts**: the depth in
  `surface_finish_outside_rough` was the stock top above the floor
  (6.35 mm for the ratchet); it is the deepest the finish's own tool
  goes over what is not cleared, dropped on `Surface::grid` and again
  on `Surface::refined` round the lowest place. The bar: 2.54 mm, the
  ball resting between a tooth's wall and the next one's slope
  (2.554 by geometry), the generator's own deepest move within
  0.05 mm. Three older expectations were overstatements too: the
  relief's 4 mm is 3 mm (the surface continues at the terrain's edge
  over the whole stock) and a tight recess's 2 mm is 0.1 mm (the ball
  rests on the block's corner).
  **The lake's rough was cut short, and is not now.** The solid-floor
  rule weighed a heightmap's section with the margin that continues at
  its edge, so the first level of a hollow was "the whole outline" and
  nothing below it was cut. It weighs what of the section is inside
  the outline. The lake quick start (6 mm deep, 2 mm steps, 0.3 mm
  left): levels 2 mm alone before, 2 and 4 mm after (the third, 5.7 mm,
  is a point and has no room); material left for the finish, the rough
  alone against the finished bed at 0.098 mm cells, at most 4.000 mm
  before and 3.178 mm after (at X 65.8, Y 51.5, where the end mill does
  not fit lower), more than 2.3 mm over 1,628 mm² before and 362 mm²
  after, 2.26 mm on average before and 1.48 after; the rough 30 s and
  4.44 cm³ before, 47 s and 6.97 cm³ after (1,868 lines). **The twelve
  committed lake-bed programs are unchanged**: their end mill steps
  down 4 mm, where one level is all there is, so the suspicion was
  right of the quick start and wrong of them (the first red test said
  otherwise and was corrected, `f2fe2dbf`).
  **The Model layer's hint**: on, with the stock drawn at 100 %, the
  row says *The stock hides the model where it has not been cut: lower
  Stock opacity to see through it* (`sim.layers.model_hidden`); absent
  off, below 100 %, and with no run. The layer itself is unchanged,
  pending the maintainer's decision.
  **The size hint's bound is 3 m**, not 10 m, which no model that can
  be added reaches (over 6 m is refused): longer than a full sheet of
  plywood, half of what a project holds.
  **A large mesh's triangles are made off the window's thread**
  (`sim/mesh_worker.rs`): over 20 000 triangles, on a thread of its
  own, sent when they land; smaller meshes and heightmaps as before,
  so the tests' models (9 120 triangles at most) are drawn in the
  frame that asks. The sheet's preview still makes its own on the
  window's thread. The renderer's unit tests that landed green are as
  they were.
  **Pictures**: `phase7_review` and `book::models_screenshots` run
  again; 102 of the 128 review pictures and 15 of the book's changed
  and are committed (the review README lists which and why).
  **No private file is named**: the worklog, the review README and
  ADR-0003 named a purchased spoon model, and the worklog and two test
  headers the maintainer's ratchet by its file; none does now, no
  picture was made from either (`i1` to `i8` are `common::spoon`), and
  the fixtures are generated.
- 2026-12-06, **the maintainer's decisions on two-sided machining**
  (sub-phase 7.7; `docs/specs/phase-7/two-sided.md` and
  `two-sided-design.md`). The design addendum's main decisions are
  agreed: a side is not a board, and the code's name for it is `Face`;
  one mirror, applied once through a side view of the project; the
  stock as two heightfields; format 33 kept, unreleased, with every
  new field absent at its default; the never-loose check from the
  project alone, with the design's thresholds; slices 23 to 36.
  Four corrections to the functional spec, which is amended to say
  them: the order warning of capability 165 is raised from the order
  of the operations list, since with one turn a bottom rough can never
  run before a top finish; a tab on a model belongs to the model, not
  to a side, a bridge both sides leave (155 against 163); the switch
  back to One side is refused while the project has a bottom-side
  operation, a bottom-side tab, a model tab or a *Past the edge line*
  that is not 0; a Photo V-Carve is refused on the bottom side, a
  bitmap having no mirrored form, and every other kind works on either
  side. **Open, and not settled here:** how the edge line is defined
  where a model's edge is upright, a vertical wall being a band of
  heights and not a line. The maintainer has asked what that means and
  has not decided; the design keeps what it takes (the middle of the
  band) and its row 7 stays open. No slice before 28 reads it.
- 2026-12-06, two decisions of the same day on what was built before:
  **the Model layer does not lower Stock opacity itself**: the user
  adjusts it, and the row's hint (`sim.layers.model_hidden`) stays.
  **A skin under 0.2 mm holds nothing** for the cut-loose warning:
  `FREE_SKIN_MM` stands, confirmed.
- 2026-12-06, **slice 23, the project format for sides.** Decided while
  building it, each in `two-sided-design.md` where it departs from the
  draft.
  **The field is `face`.** A Profile has `side` (inside, outside, on
  the line), and a file cannot hold two keys of one name, so an
  operation's and a tab's side is the field and the key `face`, read by
  `Operation::face()` and changed by `Operation::with_face`, which
  consumes and returns the operation (no `&mut` to a caller's data).
  **Format 33, checked again:** `git tag --contains` of the commit that
  set `CURRENT_VERSION` to 33 lists nothing, and `origin/main` reads
  `CURRENT_VERSION: u32 = 32`. No migration step.
  **A one-sided project's bytes, proved three ways:** the fixtures'
  own tests (`version_33_fixtures_load`,
  `relief_v33_loads_and_saves_the_same` and the migration tests, all
  red in the test-first commit while the fields were still written and
  green once they were left out at their defaults);
  `side::tests::every_committed_project_file_saves_what_it_saved`, over
  every `.dcv` the repository commits (none of the new keys in what is
  saved, the same bytes again on a second save, and the very bytes of
  the file for the seven of the current version that `save` wrote); and,
  once, outside the suite, `dc-project` at `ba1daed4` and at this slice
  each loading and saving all 197 committed files: `diff -r` of the two
  sets of output is empty. Thirteen current-version files of the golden
  corpus and the CLI's fixtures are laid out by hand or by another
  writer (a list on one line) and never were their own bytes; they are
  held to the other two.
  **The fixture's ball has six corners**: an octahedron of radius 10 mm
  in 60 × 60 × 26 mm stock, whole numbers, so `two-sided.dcv` is the
  same bytes everywhere and `dc-project` takes nothing from
  `dc-geometry`'s test-support, which slice 24 is changing.
  **Eight `Problem`s** (119 codes): `bottom_side_in_one_sided` (one
  finding, naming the first in file order as a `TwoSidedOnly`: an
  operation on the bottom, a *Past the edge line*, a Profile's tab on
  the bottom, a model tab; these are the file states the switch back
  to One will be refused for), `two_sided_needs_thickness`,
  `model_outside_stock` (an error in place of the two warnings),
  `past_edge_needs_model_edge`, `past_edge_out_of_range`,
  `model_tab_not_on_model` (a missing instance too:
  `dangling_instance` names an operation), `model_tab_size`,
  `photo_on_bottom_side`; and `duplicate_tab_id` over both lists of
  tabs. All errors. A model tab's point is not held to its outline: the
  tab stands at the outline's nearest point, as a Profile's does.
  **Nothing cuts two sides yet, by name.** No generator has the mirror,
  so each refuses a project whose stock has two sides, its top
  operations too (their programs would lack the side's name and header,
  S28), and any operation on the bottom side. The refusals, and the
  slice that takes each away:
  `dc_cam::context::one_sided` (`context.rs:51`), asked first by
  `profile.rs:205`, `pocket.rs:120`, `drill.rs:141`, `bore.rs:101`,
  `engrave.rs:63`, `vcarve.rs:804`, `inlay.rs:924`
  (`generate_inlay_board`, and so `generate_inlay`) and `photo.rs:277`
  (slice 26), and by `surface/mod.rs:114` and `:184` (slice 28), as
  `CamError::SidesNotBuilt`;
  `dc_gcode::safety::one_sided` (`safety.rs:150`, called at
  `safety.rs:191`) on every written program, as
  `ExportError::SidesNotBuilt` (slice 26, which puts S28 there);
  `Model::seen_from_above` (`model_data.rs:857`, asked at `:769` and
  `:791`), as `ModelError::SeenFromBelowNotBuilt` (slice 25, with
  `Model::key`). The refusal is in the generators and the safety pass,
  not in `dc_job::build` as the draft had it: a generator's entry is
  below every caller, and `build` reports it on the operation as any
  other error.
  **Where the top side is still assumed**, for the slices that follow:
  a new operation and a new placed tab are on the top
  (`dc-app/src/operations.rs:486` to `:619`,
  `dc-app/src/viewport/tabs.rs:167`, `dc-job/src/project_from.rs:291`
  and `:590`; slice 27 adds to the side shown); a V-Carve's clearing
  Pocket (`dc-cam/src/vcarve/clearing.rs:246`) is written as the top's
  whatever its carve's side, which a side view makes true (slice 25);
  an Inlay's cut-out Profile on the male board
  (`dc-cam/src/inlay.rs:1313`, `dc-gcode/src/material.rs:1676`) is the
  top's and stays so, a male board having one side
  (`MaleBoard::stock`). Tabs a Profile's request places take the
  Profile's side, a cleanup's terraces their finish's, and a deleted
  model takes its model tabs with it. No command sets Sides, moves an
  operation or places a model tab yet (slices 27 and 34), and the app
  shows a two-sided file's refusals in its Warnings as any error.
- 2026-12-06, **slice 25, the mirror.** `dc_project::Turn`
  (`side/turn.rs`) is the one place the two formulas are written, left
  to right `(W − x, y, T − z)` and front to back `(x, H − y, T − z)`;
  `Project::turned` the one function that applies them to a project,
  and `Project::on_side` the view each reader of a side is given (S30).
  Decided while building it, each in `two-sided-design.md` where it
  departs from the draft.
  **The frame is the table's.** The stock goes back on the same
  rectangle, so the bottom view has the same stock, the same work zero
  (a corner is the machine's corner on both sides, the centre is on
  both flip lines, a custom zero is a table point and is not
  mirrored), the same heights, and Z from the bed with the old bottom
  face up. Nothing of the setup is mapped.
  **A view's operations are all on its top**: `turned` swaps every
  face and `on_side` keeps the top's, so a generator reads a view as a
  one-sided project's list and never an operation of the other face.
  The view's stock keeps its two sides, for the edge line (slice 28).
  **`Turn::of` returns the reason** (`SideError::OneSided`,
  `NoThickness`, `StockSize`), not an `Option`.
  **Twice is exact but for `W − (W − x)`**: an instance's translation
  and heights, a bitmap's corner and the points inside a Profile and
  an Engrave come back within 2 × 10⁻¹² mm (two roundings of numbers
  under 12 000 mm; the tests hold 10⁻⁹), everything else to the bit,
  and a project of whole numbers to the bit throughout.
  **A model seen from below** is `z → h − z` in `Model::local_mesh`,
  exact, with the winding reversed by `TriMesh::map`; with the
  instance's plan mirror it is a half turn, and all three placers
  (`dc_cam::surface::boundary::target_of`, `dc_job::model::world_mesh`,
  `dc_app::sim::model_place`) build the same `scale · translate ·
  from_plan`, so each places it turned over. Every model flips, placed
  or not. Seen from above again it is the very mesh it was.
  `Model::key` digests the face only for the bottom, so every key of a
  one-sided project is what it was. `SeenFromBelowNotBuilt` is gone.
  **A heightmap on a two-sided project is its flat base from below**
  (design, open question 6, settled): every height 1 over the same
  footprint and the same pixel counts, at `T − z_bottom_mm`, the
  picture not decoded. Nothing is refused and validation is unchanged.
  **A Profile tab's height is above the bed with its own face up**, so
  no tab is mapped; `PlacedTab::height_mm` says so now.
  **`dc_job::sides::to_project`** brings a toolpath back (points by
  `Turn::point3`, G2 and G3 swapped) and is its own inverse.
  **`dc-geometry` is not touched**: the plan mirror is its six
  coefficients in `Turn`, equal to `mirror_x_about(W/2)` to the bit, so
  the design's `mirror_y_about` is not needed and slice 24's files are
  left alone. The tests use the eight shapes that exist; the lens and
  the spoon join `dc_job` `tests/sides.rs`
  `a_turned_shape_is_the_same_solid_with_its_underside_up` and
  `a_shapes_own_mesh_seen_from_below_is_wound_outward` when slice 24
  is in, with `under_mm` as the closed form of the face that becomes
  the top.
  **Handedness** is written out with a worked example for each flip in
  `side/turn.rs`'s rustdoc and in the design ("A worked example, for
  slice 26"), and `the_mirror_reverses_every_sense_seen_from_project_
  space` holds the winding, the bulges, left and right and an angle.
  No generator is changed.
  **Found, for slice 26** (design, open question 15): validation reads
  the project and not a view, so a Pocket's `rest_of` may name a Pocket
  of the other side and `cleared_start_plane` may count a floor cleared
  from the other face; the generators, given a view, will not. Also to
  check there: what a closed outline's "first vertex as drawn" is once
  `Contour::new` has reversed a mirrored outline (`StartAt::FirstVertex`,
  tabs a request spaces from the start), which a mirrored instance
  already meets on one side.
  **Still refused:** every generator and the safety pass
  (`CamError::SidesNotBuilt`, `ExportError::SidesNotBuilt`), so nothing
  is cut for a bottom face yet.
  **The gate:** fmt, clippy, the headers, the book and the rustdoc
  clean; 4,845 tests pass (21 new), 0 fail, 59 are ignored.
- **Slice 24 and two fixes, joined 2026-12-06** (built beside slices 23
  and 25 in the second worktree; merge `1d89ab33`, no conflict).
  **The shapes** (`dc-geometry` `mesh/shapes/two_faced.rs`): `lens`,
  `ball_at` and `ball_in_block`, `spoon` and `two_sided_spoon`, each a
  `TwoFaced` with `top_mm`, `under_mm`, `span_mm`, `outline`,
  `edge_line` and `edge_mm` in closed form, and `span_over`, the
  triangle sampler the tests check them against. Each mesh is within
  1 % of its smooth solid's volume; `TriMesh::key()` is pinned for all
  three. `spoon` takes a `wall_mm` the design's signature lacked.
  `Transform::mirror_y_about` was added as the design listed; slice 25
  did not need it. **To do:** give slice 25's two shape tests in
  `dc-job` `tests/sides.rs` the lens and the spoon.
  **No empty tool-change program:** a tool run in which nothing cuts is
  dropped (`dc_gcode::written_runs`). The rule is per tool run, not per
  operation: an empty operation that shares a run with a cutting one
  stays as its comment, because dropping it renumbered the migration
  corpora. When nothing cuts at all, export fails with
  `ExportError::NothingCut` (it used to write a tool-only program). No
  committed program changed. The *Program Details* line
  (`Ready::left_out`) has no UI test.
  **A rough that cut nothing clears nothing:** a rough whose cutter
  fits at no level at or above the finish's floor no longer counts as
  roughing before it. The rule is per rough, not per level; per level
  the relief fixture itself would warn.
  **The gate on the merged tree:** fmt, clippy, the headers (721
  files), the book and the rustdoc clean; 4,860 tests pass, 0 fail, 59
  are ignored.
- **Slice 26, programs a side for the 2.5D operations, joined
  2026-12-06** (merge `4b3b534f`; red `a74631b4`, green `6b0b5f00`,
  follow-up `5dda816c`). `dc_job::build` runs each face on its side
  view; no generator needed a change, and each matches the top
  operation of the hand-mirrored drawing within 1e-6 mm on both flips.
  A 2.5D generator given an operation still marked bottom refuses it
  (`CamError::NotASideView`).
  **Programs:** setups in order top, bottom, male board; names
  `<stem>-top-<k>-T<n>` and `<stem>-bottom-<k>-T<n>` (with an Inlay,
  `-top-female-`, `-bottom-female-`, `-male-`); `export --side
  top|bottom`. The safety pass checks each program against the view
  the emitter makes with `on_side` (S30). The turn's instruction:
  "Turn the stock over, left to right, and put it back in the same
  place. Keep X and Y zero; set Z zero again."
  **The start of a closed outline** (slice 25's leftover):
  `first_vertex`, `near` and placed tabs keep their physical place on
  the bottom; an automatic start, and tabs a request spaces from it,
  do not, as on any mirrored instance. Tested and in the design.
  **Still refused, typed:** surface operations of a two-sided project
  on either side (slice 28); Photo V-Carve on the bottom; a rest
  Pocket whose `rest_of` is on the other side (`dc_job` reports it,
  validation alone does not); `simulate` of a two-sided project
  (`SimError::TwoSidesNotBuilt`, slice 31).
  **Departures from the design:** `ToolRun` has no face; a male run
  carries its Inlay's side; `cleared_start_plane` counts only
  same-side floors; the `--preview` SVG maps bottom runs in plan and
  keeps their Z.
  **For slice 27:** the canvas draws bottom toolpaths in the bottom
  frame until it calls `sides::in_project_space`; Program Details'
  headings are wrong for a two-sided project with an Inlay.
  **Unverified:** the setup sheet's turn line and the carve facts of a
  bottom-side Inlay have no test.
  **One-sided invariance:** no committed golden or `.dcv` changed; a
  new test holds 817 digests (52 projects, six posts, three splits)
  written by the code before the slice.
  **The gate** (on `5dda816c`; the merge adds only this worklog):
  clean; 4,885 tests pass, 0 fail, 59 are ignored.
- **Slice 27, the window's sides, 2026-12-06** (built beside slice 28;
  each "as built" is in `two-sided-design.md`, "Visual design").
  **The mirror is in the camera.** The design had the Scene hold the
  bottom view. Every Viewport tool reads the project and the Scene
  together and writes commands in project space, so the Scene stays in
  project space and `Camera::turned` draws it mirrored about the
  pane's centre (`to_screen`, `to_world`, `pan`, the fit, and a
  `mirror` in the two shaders' camera uniform). The stock stays on the
  same rectangle of the pane, and drawing, moving, node editing and
  tabs work on the bottom with the commands they have. What is made or
  read in the bottom's frame goes through `Turn`: a bottom run is
  `to_project` in plan with its Z as cut, and the read-out, the origin
  and park marks, the axes, the grid and the grid snap are the
  machine's for the side.
  **Two commands**, each one undo step: `SetSides` (One refused by
  name, `CommandError::KeepsTwoSides`, for the four cases settled
  2026-12-06) and `MoveOperationToSide`, which takes a Profile's own
  placed tabs with it (those no other Profile of the side it leaves
  cuts round).
  **`App::face`** is session state: the list, the Scene's operations
  and Profile tabs, a new operation and a new tab are the side
  shown's; the editor closes on an operation of the other side, and
  opening one shows its side.
  **Program Details** is `Ready::setups`: heading by setup (a side, a
  board, or *Top side, female board, …* with an Inlay), each counted
  from 1, the turn a row before the bottom's first program; the export
  result's Files the same.
  **One-sided invariance:** `a_one_sided_project_is_shown_as_it_was`
  (every checked project: one Scene for either face, every row, no
  switch, no chip, the camera not turned, the headings as they were)
  and `a_one_sided_project_shows_no_sides` in the window. The one new
  thing a one-sided project shows is the Stock step's **Sides** row,
  reading *One*. No committed picture was taken again: any picture of
  the Stock step is now without that row until slice 36 retakes them.
  **The mesh pass under a mirror** (left open by slice 25):
  `a_mirrored_model_is_sent_with_its_faces_looking_outward` sends the
  fixture's model as placed, under a plan mirror, and as the bottom
  view has it; every face's direction through `normal_map` looks
  outward, the winding as placed is reversed exactly where the
  placement mirrors, and the pass culls nothing. The Model layer still
  draws the project's models (design, "The renderer"); on the 2D
  Viewport a model's picture is of the model seen from the side shown.
  **Departures, for the maintainer:** `T` and `B` are not bound to the
  switch (`T` is the Tab tool, `B` breaks a path); the Viewport's
  switch and chip are a pill at the bottom right, not the top left,
  and show on every step with the 2D Viewport; the flip line has no
  turn glyph; the switch does not scroll Program Details.
  **Not checked by anyone's eye but one dumped frame:** how the pill,
  the flip diagrams and the turn row look in both themes; the pointer
  shapes on the handles and the sign of a rotation read-out on the
  mirrored view; a model's picture from below on a real mesh.
  **Still refused, and shown:** surface operations of a two-sided
  project on their rows (slice 28); the Simulate step's refusal
  (slices 31, 32).
- **Slice 31, the stock from both faces, 2026-12-06** (built beside
  slice 28; each "as built" is in `two-sided-design.md`, "dc-sim,
  dc-job, dc-app", "The stock from both faces" and the test plan).
  **Two fields, nothing mapped.** Each side's runs are cut as
  `dc_job::build` made them, in that side's view, into a field of that
  side's own. `dc_sim::Solid` reads the pair; the only mirror in the
  simulation is `Solid::under`, which is `Turn::point` (S30).
  **`Solid` takes the `Turn`,** where the design gave it a flip of its
  own: `dc-sim` already knew `dc-project`, and a second writing of the
  two formulas is what S30 forbids. `SimError::TwoSidesNotBuilt` is
  gone; `SimError::FacesDiffer` is new.
  **Open, and the volume counted once.** A cell's web is `H_t − (T −
  H_b)`; it is open under `OPEN_MM` (0.01 mm), whether the cuts meet,
  pass each other or one side goes through alone. A cell gives the
  volume removed `T − web`, or `T` when open, so no cell gives more
  than its column: the two faces' own volumes added up count the
  overlap twice, `SolidFacts::removed_mm3` does not, and with the
  bottom uncut it is the top's own figure bit for bit (each held by a
  test). Pieces are joined edge to edge and in height.
  **The plan:** `BoardPlan::turn` (the number of top runs),
  `PlannedRun::face`, and `on_face(face)`, the plan of one face, which
  the facts, the gouges and the report read as a one-sided plan. Each
  side's written runs are found apart, as the emitter's setups are.
  `design` is the top's and `design_on` takes the face (the side's
  view; an operation still numbered by its place in the project's
  list).
  **`dreamcarve simulate`:** the stock, the top side, the turn's
  instruction, the bottom side, then *Both sides together* (open area,
  thinnest left, volume counted once). `--out part.png` writes
  `part-top.png` and `part-bottom.png`, each face as the machine sees
  it; `--side top|bottom` reports and writes one, with the bytes of
  the whole run. In the book's command reference.
  **Outside the slice's files:** `dc-app` `sim/job.rs` refuses a plan
  with a turn (nine lines), so the window never cuts a bottom run into
  the top face until slice 32; `dc-job` `tests/sides/programs.rs`
  loses the six lines that held the old refusal. `dc-job` `build*`,
  `dc-cam` and `dc-gcode` are not touched.
  **One-sided invariance:** no committed report, picture, golden or
  `.dcv` changed; `a_one_sided_project_plans_and_is_asked_as_before`
  holds the plan and the design, and the committed reports and
  pictures of `tests/cli/simulate.rs` hold the rest.
  **Waiting for slice 28:** `the_ball_stands_within_tolerance_on_both_
  faces`, `a_band_left_is_uncut_on_both_faces` (acceptance 199: the
  design already asks a finish to the edge line at least, which
  nothing can test until *Past the edge line* is read), and the ball
  and the spoon in `the_bottom_programs_cut_the_underside_of_turned_
  stock`, which runs now on a Pocket and a Drill. **Waiting for slice
  29:** `the_cut_round_the_ball_is_open_except_at_its_tabs` and a
  model tab's body in `Solid::pieces`. None is written as ignored.
  **For slice 32:** two `Playback`s played in turn end where the build
  ends (tested); `simulate::bounds_turned` brings a bottom place's box
  to project space; a bottom run's key differs from the same run on
  the top.
  **For the maintainer:** with `--side`, the picture keeps its side's
  name (`part-bottom.png`), not the name given; a file `part.png` that
  is not a heightmap still refuses a two-sided run, though it is never
  written. Is a piece count wanted in the report (design, open
  question 8)? It is computed (`Solid::pieces`) and not printed.
  **Unverified:** `--side` with `--board male` (refused by one line,
  no test: no two-sided Inlay fixture); cost at Fine on a large stock
  (`pieces` is not called by the CLI).
  **The gate** (on the slice's last commit): clean; 4,926 tests pass,
  0 fail, 59 are ignored.
- **Slice 28, surfaces from below and the edge line, joined 2026-12-06**
  (red `f3e5aeff`, green `2db4ca07`, follow-up `fb7da010`; built in the
  second worktree beside slices 27 and 31). Surface Rough and every
  Surface Finish strategy run on a side view. **The rule:** outside the
  outline a side stops at `clamp(edge − past_edge_mm, floor, stock
  top)`, `edge = edge_of_band(highest, lowest)` of the nearest stretch
  of outline. The band choice (the middle) is only in
  `dc_cam::surface::rim::edge_of_band`; **open question 7 is still the
  maintainer's**. A one-sided project reads no lowest and no committed
  golden, program or `.dcv` changed. The other boundary choices do on
  two sides what they do on one; none is refused.
  **Measured, 3.175 mm ball nose:** fin at the line with past 0: lens
  0.043 mm, ball 0.76 mm, spoon 0.43 mm; past needed a side for no
  fin: ball 1.62 mm, spoon 1.82 mm (the lens is through at 1.62 mm, a
  smaller value untried). Finish gouge ≤ 1e-6 mm (spoon 1e-4).
  **Departures:** `ModelTabsNotBuilt` refuses a two-sided project with
  model tabs until slice 29; Parallel and Constant scallop do not
  break a pass where the edge line changes (`floor_step_at`, two-sided
  only); ties between stretches take the middle; the dc-gcode tests
  are in `safety/tests/surface/sides.rs`.
  **Found:** (1) nothing says a part is loose until slice 30: a
  tab-less two-sided job exports and frees the part; (2) a one-sided
  fault, untouched: on a rim that is not level, *To the model's edge*
  Parallel passes are split wherever the rim height changes (the
  spoon: 85 mm cut beside the model against 527 mm two-sided); (3)
  Parallel leaves up to 1.5 mm at an upright edge whatever the past
  value; (4) a rough's ring stops up to a step-down above the line.
  **Unverified:** a flat end mill's fin; the spoon in inches on the
  posts; the spoon's rough front to back. The new tests add about
  245 s. **The gate** on `fb7da010`: clean; 4,904 pass, 0 fail, 59
  ignored. The tree joined with slices 27 and 31 is gated by slice 32.
- **The joined tree, and slice 31's deferred tests, 2026-12-06.** The
  merge of slices 27, 31 and 28 (`daa75d2f`) was gated whole before
  anything was added: `fmt`, `clippy -D warnings`, `check-headers`,
  `mdbook` and the workspace's tests, 4,945 passed, 0 failed, 59
  ignored. **Nothing broke in the joining**; no file was changed for
  it.
  Then the three tests slice 31 left for slice 28, in `dc-job`
  `tests/two_faces.rs`, on the ball in its block (and the spoon)
  without model tabs, since `ModelTabsNotBuilt` stands until slice 29.
  The ball fixture moved to `tests/common` (`two_faced_project`,
  `ball_in_block`, `spoon_in_block`) so `tests/sides/surfaces.rs` and
  these share it.
  `the_ball_stands_within_tolerance_on_both_faces` (acceptance 203):
  each face against its own design has no gouge and no uncut material
  on the ball; by the closed form, over the ball less its last
  millimetre, a cell stands at most 0.136 mm above the sphere and
  0.015 mm below it, the same on both faces and both flips (bounds:
  `UNCUT_MM` 0.3 and `GOUGE_MM` 0.1 with the facets' 0.045).
  `a_band_left_is_uncut_on_both_faces` (acceptance 199): with −1 mm
  the thinnest left between the faces is 2.000 mm, nothing is open,
  and each face lists one place all round the ball by its own finish,
  58 mm², up to 1.40 mm (the millimetre, and the ball nose's fillet
  against the ball). **The clamp in `design_on` now has an effect, and
  is held:** the heights asked at −1 are those asked at 0, cell for
  cell; beside the ball the design asks 13.0 where the stock stands at
  14.0; at +1 it asks 12.0. Cut to the line, the same check lists the
  fillet alone: 6 places, up to 0.80 mm (slice 28's 0.76 mm fin, a
  face). That is reported as uncut material on a job that did what was
  asked; whether the fillet beside an upright edge should be listed is
  the maintainer's (it is what a Parallel pass leaves; a Waterline
  finishes it).
  `the_bottom_programs_cut_the_underside_of_turned_stock` gains the
  ball (grbl left to right, linuxcnc front to back) and the spoon
  (mach3), a program a tool: read back and cut into turned stock, no
  cell of the bottom face differs from the plan's by more than
  0.01 mm (0 of 14,280 cells on the ball, 0 of 40,960 on the spoon;
  0.008 mm at most), and under the model the stock's underside is
  never above the model's own and at most 0.010 mm below it.
  **No fault found in slice 28 or 31**, in `dc-cam`, `dc-sim` or
  `dc-job`. One thing seen and left: with *Past the edge line*
  negative, what a finish *keeps* beside the model is its own stop
  (14), while what it is *asked* is the line (13); the check is right,
  since asked is the lower.
  **Gate after these tests:** `fmt`, `clippy` and every test of
  `dc-job` again (the only crate touched, and only its tests).
- **Slice 32, the window simulates two sides, 2026-12-07** (red
  `e6ccc629`; each "as built" is in `two-sided-design.md`, "dc-sim,
  dc-job, dc-app", "The renderer", "Visual design" and the test plan).
  The Simulate step plays a two-sided job: the top side's operations,
  the turn as a mark on the scrubber and a row in the list with the
  programs' own instruction, then the bottom side's; the stock drawn
  from both fields, open where they meet, from above and, with the
  **Bottom** view, from below; gouges and uncut material a side.
  `execute` no longer refuses a plan with a turn.
  **`Built` is the top face with the bottom beside it**
  (`Built::bottom`), so every reader of a one-sided simulation reads
  the top side unchanged; each face reuses the last build by its own
  runs' keys.
  **One clock** (`Transport::of_two`): total is the top's and the
  bottom's; a seek before the turn puts the bottom back uncut, exactly;
  playing stops once at the turn and Play goes on. A step of moves
  stops at the turn too.
  **The switch and the timeline: the timeline drives.** While the
  clock is in a side's part, that side is `App::face`; the turn and
  the job's end are both sides' and move nothing, so opening the step
  moves no switch. A press of the switch on this step is a seek: Top
  to the turn, Bottom to the end.
  **Departures from the design.** (1) The shader has no mirror: the
  app lays the bottom face on the top's cells (`Underside`, through
  `dc_sim::cell_under`, which is `Solid::under` as a function), where
  the design had the shader sample a mirrored cell by an offset and a
  sign. (2) `View3::Bottom(Flip)` carries the flip. (3) The turn's
  label is drawn in the focus ring's colour while the clock stands on
  it; the keyboard's focus is not moved. (4) `dc-sim` `solid.rs` and
  `lib.rs` gain `cell_under`, outside the slice's listed files.
  **One-sided invariance.** `mode.w` 0 leaves every shader stage
  working out what it did; the 40 `phase6_review` pictures taken
  before and after the slice into a scratch folder are byte for byte
  the same. **No committed review picture changed** or was taken
  again; the committed phase 6 pictures already differ from what
  today's build draws (all 40, before this slice: older chrome), which
  is slice 36's to retake. `a_one_sided_job_is_built_and_played_as_
  before` and the untouched `tests/simulate.rs` hold the rest.
  **For the maintainer.** Which drives, the switch or the timeline
  (taken: the timeline; the alternative leaves the switch reading Top
  while the bottom plays). Whether the switch should also take the
  Bottom view (it does not: open question 10). No key for the Bottom
  view. The underside is lit as if the stock lay turned over.
  **Not built:** a read-out of the underside (it says nothing from
  below); model tabs and the loose part (slices 29, 30, 34); the
  book's chapter (slice 36).
  **Not checked by eye:** every picture. The frame test holds pixels
  (an opening open from both views, a tab, the underside, closed
  again at the turn); how the underside's shading, the walls of an
  opening, the tool from below, the turn's chip and the Result's
  headings look in both themes is unseen, as is a surface-carved
  underside (the ball, the spoon) in the window.
  **The gate** on the slice's commit (`e39053c0`; this
  line is a later, docs-only commit): clean; 4,963 tests pass, 0 fail,
  59 are ignored.
- **Slice 29, model tabs in the surface, joined 2026-12-07** (red
  `9383e5eb`, green `c90383e8`, `297d33e6` a spoon tab on the neck's
  inward bend; built in the second worktree). **The kept volume**
  (`dc-cam` `surface/boundary/model_tab.rs`, the only definition): in
  plan a straight bar `width` wide, centred on and square to the chord
  of the tab's stretch, running outward past the cutter's reach by a
  diameter, less the model's outline; in height `e ± thickness/2`
  clamped to the stock, `e` the highest edge-line reading within
  ±0.25 mm of the tab's middle. The floor is raised within a cutter
  radius of the bar for every boundary.
  **Departure, the maintainer's to accept:** the body is a bar and not
  the design's nearest-point strip, which narrows on inward bends. A
  bar continues past another arm of the same model.
  **Measured, 3.175 mm ball nose:** thickness left: lens 4.000–4.027
  of 4, ball 6.000–6.061 of 6, spoon 5.000–5.056 of 5 mm; width left
  up to a cutter diameter plus 1 mm over; the cutter enters a tab by
  at most 0.004 mm over every strategy, four tips and both flips.
  **Refused** (`CamError::SurfaceModelTab`): a bad size, thicker than
  the stock, not on a closed outline, as wide as its outline, no edge
  line (any heightmap). `ModelTabsNotBuilt` is gone and `two-sided.dcv`
  exports. **Asked of the maintainer:** validation Problems for a tab
  as wide as its outline and for a tab on a heightmap; a move into a
  tab is reported in `BelowSurfaceFloor`'s words.
  **Unverified:** the neck tab's width by cross-line; tabs under *The
  whole stock* or *Inside shapes* (floor-checked, not cut); several
  tabbed models in one operation. About 200 s of tests added.
  **The gate** on `297d33e6`: clean; 4,936 pass, 0 fail, 59 ignored.
  The tree joined with slice 32 is gated by slice 33.
- **The joined tree, slices 27–32 and 29, 2026-12-07.** One break from
  the join: `tests/sides/surfaces.rs` called `two_sided_project` without
  its import (clippy, E0425); fixed alone in `558b4f94`. The gate on that
  tree: `fmt`, `clippy -D warnings` clean; the workspace's tests 4,969
  passed, 59 ignored, and three failed only because the tree changed
  under the run (the next agent's commits and edits landed while it
  ran): `version_flag_prints_dev_build_time_and_commit_hash` (HEAD moved
  from `15f3b61` to `382e823`), `chapter_table_matches_the_shortcut_table`
  (the Keyboard chapter edited for 9) and `dreamcarve-app`'s doc tests
  (`SideView` half written). None is a fault of the join; the final gate
  of this run covers the tree whole. Then slice 31's two deferred tests,
  in `tests/two_faces.rs`, on the ball with four model tabs 6 × 6 mm and
  *Past the edge line* 1 mm: `the_cut_round_the_ball_is_open_except_at_
  its_tabs` (the ring open out to 12.68 mm from the centre, 344 cells,
  none standing away from the tabs; one piece; with the tabs cut from
  the field by hand the ball is a piece of its own, its box the ball's)
  and `a_model_tabs_body_stands_between_the_faces_and_joins_the_pieces`
  (over each tab's core the stock stands from 10 to 16 mm, 6.000 mm
  thick at its thinnest and thickest, 96 cells; any one tab alone holds
  the ball). Both flips. **No `dc-cam` fault found.**
- **Slice 33, alignment holes and Centre in thickness, 2026-12-07** (red
  `7aeec3fc`, green `bfd9fc00`; "as built" in `two-sided-design.md`,
  "Alignment holes" and "Linked models and copies"). **Holes:** a pair
  is a point and its `Turn::point`; the holes are their own image as a
  set within 10⁻⁹ mm for both flips and all six work zeros, clear of the
  stock's edge and of every closed outline that is not construction
  geometry by `d/2 + max(d, 6)`. **Depth, as the design's step 4:** one
  Drill on the top side, `depth_mm` the thickness, the Add menu's tool
  and allowance, so it goes its own through-cut allowance below the
  stock bottom and no more (S2): 0 by default, at the bed; held on the
  written programs of grbl, LinuxCNC and Mach3, both flips, allowance 0
  and 0.5 (deepest exactly the allowance below the bottom, crossings at
  safe Z, every cut at the plunge rate); with no plunge rate nothing is
  written. **The hint** (`no_alignment_holes`, `Tier::Hint`) is said
  under the button; it is not yet in `project_checks`, whose file,
  `build.rs`, is slice 30's: two lines left for when 30 joins.
  **Centre in thickness departs from the design** (the coordinator's
  brief): the model's edge line (`dc_cam::surface::model_edge_line_mm`,
  the length-weighted mean of `edge_of_band` round the outline), not
  its middle, goes to half the thickness. Measured against the closed
  forms: within 0.0006 mm on the lens, 10⁻⁴ on the ball, 0.0035 on the
  spoon (tolerance 0.01). The spoon's edge averages high (it climbs
  along the handle), so in 28 mm it would stand 1.6 mm below the bed and
  is refused by name; functional 158's "3 mm above and below" holds for
  the ball only. Idempotent; the height kept to 2 × 10⁻⁶ mm. **For the
  maintainer:** the edge line or the middle; the mean or the middle of
  the line's range for a model whose edge climbs; the hint's two lines
  in `build.rs`.
- **Slice 35, links and copies, 2026-12-07** (red `5793bf53`, green
  `bf3bd927`). An update re-seats each model tab by the design's rule
  (`dc_job::model::reseat_model_tab`): a part 1.5 times the size, and
  moved in its file, keeps its four tabs at the box-mapped points within
  10⁻⁶ mm, on the outline, ids and sizes kept, both sides' operations
  kept; the same outline from another first vertex moves no tab (a
  rectangle and a 64-gon, every start); a tab on a profile that is gone
  goes to the first. A tab whose place cannot be worked out (the new
  outline empty or of no length) is left where it was, and validation's
  `model_tab_not_on_model` says so: never dropped, never guessed. A copy
  (Duplicate linked or owned, array, Alt-drag, a kept mirror, Paste)
  gets model tabs of its own under new ids, in a two-sided project only;
  Paste carries them into any two-sided project (they are the model's,
  not an operation's) and leaves them behind in a one-sided one. One
  undo step each. **Not done:** re-seating on a restand or a turn of
  the model (not in the design).
- **The Simulate step, the maintainer's decisions of 2026-12-07**
  (red `9c6ca51b`, green `4cea7bfa`). (1) The timeline drives the side
  switch: kept, recorded as agreed. (2) **Bottom** on the switch takes
  the 3D view to the Bottom view and keeps the view it had; **Top**
  puts it back, or takes the Top view when the eye is under the stock
  and nothing was kept, and leaves a view from above alone. The playback
  crossing the turn does the same unless the user moved the view by hand
  (a drag, a slide, the wheel, a preset, Fit, a frame) since the switch
  was last pressed; Play does not clear that, since Play at the turn
  would otherwise take a view chosen while the top played. The rule is
  `dc_app::sim::SideView`, tested without a window and in it. (3) **9**
  is the Bottom view's key (7, 1 and 3 are Top, Front and Right, the
  numeric keypad's places; the keypad's 9 is the opposite view): no
  other binding has 9 with any modifier, it is in View ▸ Simulation and
  the Keyboard chapter, and with one side it does nothing and its menu
  row is off, as every view key off the Simulate step. The presets'
  tooltips list no keys, for any view. Open question 10 is settled.
  **Not checked by eye:** the Stock step's holes row, the Properties
  row, and the view turning, in either theme.
- **Slice 36, first half: the book drafted, 2026-12-07** (docs only).
  New: the chapter *Two-sided machining* and the quick start *Carve a
  spoon from both sides*; targeted edits to Stock and origin,
  Operations, Machining order, Surface Rough and Finish, Tabs, Models,
  Linked models, Copies, Simulation, Exporting, Warnings, Keyboard,
  Safety (a section *Turning the stock over*) and the project file
  (its stale "not yet" note gone); `CONTEXT.md` gains Turn, Alignment
  Hole, Edge Line, Past the Edge Line, Skin and Side Switch; ADR-0003's
  third amendment as a draft; one changelog entry, and the two earlier
  entries' "still refused" lines brought up to date. Every statement
  was checked against the code or a test; what slices 30 and 34 will
  build is written from the design under `TODO(slice 30)` and
  `TODO(slice 34)` comments, and each picture to take is a
  `TODO(slice 36, pictures)` comment. **The quick start's numbers** come
  from this build on a binary STL of `two_sided_spoon` made outside the
  repository: 270 × 80 × 25 mm stock, the spoon 1.5 mm below the top
  (Centre in thickness refuses it there: its edge line averages
  15.6 mm above its bottom, so it needs 31.2 mm of stock), *Past the
  edge line* 2 mm with a Parallel finish, alignment holes of 6.35 mm
  at (10, 10) and their images; `check` clean, about 1 h 47 min of
  moves, 1375 mm² open through, uncut material up to 2.2 mm a side.
  **For the second half:** `tests/fixtures/book/spoon.stl` in
  `book_fixtures.rs`, the chapter wired into `quick_start.rs`, the
  pictures, and the TODOs.
- **Slice 30, never loose, 2026-12-07** (built in the second worktree:
  `d8960d98` to `a4c1766a`; "as built" in `two-sided-design.md`, "The
  part is never left loose" and the test plan). **The held rule**
  (`dc_cam::surface::holding`): the stock in cells of 0.5 mm seen from
  above, each keeping one band, from the highest any bottom-side
  operation cuts up to, to the lowest any top-side one cuts down to.
  Every enabled operation of both sides is applied in cut order (the
  top's in list order, then the bottom's), whatever it names: a surface
  operation by its own surface (the floor, `continued_at`, a model tab's
  top where it stands), everything else by the footprint its tool may
  sweep from its targets' placed paths, grown by half a cell's diagonal
  (a Profile within a tool diameter of its outlines and a lead's more,
  rising over its own side's placed tabs; a Pocket and a Bore inside
  their closed targets; a Drill its disc; an Engrave its radius; a
  V-Carve, an Inlay's female and a Photo V-Carve right through). **The
  remainder** is the uncut cells on the stock's outer border, which the
  clamps hold. A place on a model's outer edge is held when the cell
  beside it is joined to the remainder by a flood through cells outside
  every model that keep at least 0.2 mm of web and share 0.2 mm of
  height with the next. Held stretches under 2 mm hold nothing, nearer
  than 2 mm are one place; one place shorter than a quarter of the
  perimeter warns `part_on_one_tab`; none is `CamError::PartLoose` on
  the first operation after which nothing holds. **Where it runs:**
  `dc_job::project_checks` (so `check`, the Warnings drawer, `build`,
  `build_setup` with or without a side, `build_board`, `finish`) and,
  whatever the caller checked, `dc_gcode::emit_programs` and `emit_with`
  (`ExportError::PartLoose`, `HoldUnknown`); a one-sided project is
  asked nothing. `side_order` (`dc_cam::order::sides`) warns from the
  list's order. **Where it over-estimates removal** (errs towards
  loose): footprints grown by half a cell, a V-bit taken through, a
  Profile's tab shrunk by half a cell; a fin at the edge line never
  counts; facing the whole stock leaves no remainder and is refused.
  **Departures:** every operation counted, not only those naming the
  model (open question 8 restated); a Profile's tabs do not outlast
  surfacing from the other side; the bottom's finish, not its rough, is
  named when the rough leaves a skin. **Sabotage tests:** the emitter
  given runs `project_checks` never saw
  (`the_emitter_refuses_a_loose_part_whatever_it_is_told`), a frame cut
  out round the part, cuts across both tabs, a Drill through both, a
  Profile round a drawn outline, a Pocket round the model, a tab between
  two models, cells that share no web, and a fin at the line, each by
  its named test in `dc_cam` `surface/tests/held.rs` and `dc_job`
  `tests/sides/held.rs`; `holding_and_the_simulated_stock_agree` holds
  the verdict to `Solid::pieces`. **For the maintainer:** the thresholds
  as agreed (0.2 mm, 2 mm, a quarter); what counts as the remainder
  (facing the whole stock refuses); 2D-shape parts are not asked; a
  piece count in the Simulate step (open question 8). The gate on
  `a4c1766a` alone: 4,988 passed, 0 failed, 59 ignored.
- **Slice 30 joined, 2026-12-07** (merge of `a4c1766a`). Two files
  conflicted: `tests/sides.rs` keeps `mod held;` and `mod holes;`;
  `tests/sides/surfaces.rs` keeps this branch's shared fixture, with
  slice 30's rule carried into `tests/common/mod.rs`
  (`two_faced_project`, so `ball_in_block`, `spoon_in_block` and
  `sides/centre.rs`): a part with no tab and no skin is refused, so the
  sides that meet or pass (`past_edge_mm >= 0`) keep the fixture's four
  model tabs, 6 × 6 mm, re-seated a quarter apart round the shape's own
  outline (`TAB_FRACTIONS`, the ball's diagonals), and a band left
  (`< 0`) has none. Slice 30's branch kept the fixture's tab points,
  which on a ball centred at (30, 30) all land within 20° of each other:
  one place, `part_on_one_tab`. **Expectations changed by the tabs:**
  `the_ball_is_cut_to_its_equator_from_both_sides` failed with the tabs
  at 0.03/0.28/0.53/0.78 of the way round (web −1.10 mm for −2 asked: a
  tab stood where the Parallel finish comes lowest); at the diagonals
  it passes unchanged. `a_band_left_is_uncut_on_both_faces` compares the
  design stopped short with the same tab-less project at 0 and +1 mm
  (only *Past the edge line* differs; a design, not an export), and its
  "cut to the line, the fillet alone" is measured on that tab-less
  project generated an operation at a time below the export check
  (0.80 mm, 6 places; with tabs 1.19 mm beside a tab).
  `the_bottom_programs_cut_the_underside_of_turned_stock` leaves cells
  within half a tab's width, a cutter diameter and a cell's reach of a
  tab out of its uncut check only (the tab's raised floor leaves the
  spoon's underside 1.60 mm proud there; elsewhere 0.006 mm); the gouge
  check is over every cell. No assertion was weakened otherwise, none
  ignored, the check never switched off. **Also:** the hint
  `no_alignment_holes` joins `project_checks` (`Tier::Hint`, slice 33's
  two lines, `project_checks_carries_the_hint`); the book's
  `TODO(slice 30)` passages verified against the build (the held rule
  as built, the messages and tiers, `model_tab_not_cut_round` dropped
  from the warnings table: it was never built); one broken book link
  fixed. `rim.rs`, the warnings table and the CLI tests needed nothing.
- **Slice 34, the window's model tabs and the loose error, 2026-12-07**
  (red `ad67c21e`; "as built" in `two-sided-design.md`, "Visual
  design"). **The Tab tool on a model** of a two-sided project places a
  model tab (`AddModelTab`) on the outline where clicked, 10 mm wide and
  6 mm thick, from the Top view or the Bottom view: the same place of
  the part gives the same tab within 10⁻⁶ mm, the click read through
  the camera's one mirror and the place checked through `Turn`. A tab
  on a hole's edge, on a drawn shape or in a one-sided project is
  refused by name. Dragged along its outline (`UpdateModelTabs`),
  Width and Thickness in Properties with the validation Problems at the
  fields, Delete (`DeleteTabs` of either list): one undo step each.
  Drawn as a bar across the cut, on both sides, hollow while no surface
  operation cuts round the model. **Past the edge line** is a row of
  both surface kinds' Boundary group, shown in a two-sided project with
  *To the model's edge* and wherever it is not 0; its range and
  boundary problems are on the row. **The loose error** is at the head
  of the freeing operation's editor, an error strip naming the model,
  with **Place tabs** (the model selected, the Tab tool armed, the
  Design step); `part_on_one_tab` is listed with the model it is about.
  A one-sided project's window is unchanged: its Tab tool places a
  Profile's tab on a model, and no row is added. **Small fixes, each
  with a test:** a tab as wide as its whole outline, on a heightmap and
  on a hole's edge are validation Problems now (`model_tab_size`,
  `model_tab_not_on_model`); `BelowSurfaceFloor`'s message names a
  tab's top (a string only: the pass does not tell which floor it
  was). **Found and fixed:** the app's generation digest did not hold
  the model tabs, so a surface cut made before a tab was added was kept
  and the export refused by the safety pass (S24); the digest holds
  them now (`a_model_tab_changes_the_digest_of_the_surfaces_round_it`).
  **Departures, for the maintainer:** no *Add evenly* for a model's
  tabs; a new model tab takes the default size, not the last one typed;
  model tabs are not in the Design Tree; the loose error is found by
  the finding's shape and wording (`sides::loose_part`), not a code,
  since an error prints no code; `model_tab_not_cut_round` is drawn
  (hollow) but not raised as a warning. **Not checked by eye:** the bar
  across the cut, the error strip and the Properties rows in either
  theme; no picture was taken.
- **The band rule, the maintainer's decision of 2026-12-07** (red
  `62f46d69`, green `a7ac3b07`; design open question 7 and functional
  open question 11 settled). On a model with an upright wall at its
  outline the edge line is the middle of the stock's thickness where the
  wall crosses it, else the end of the wall nearest the middle:
  `edge = clamp(T/2, lowest, highest)`, still made only in
  `dc_cam::surface::rim::edge_of_band`. Mid-stock is
  `dc_project::Turn::mid_z_mm`, the one height the turn leaves where it
  is (to the bit), asked of whichever view `Surface::build` is given, so
  both faces read one plane without a second mirror formula. Every
  reader (both surface operations and all strategies, *Past the edge
  line*, a model tab's `e ± t/2`, the never-loose check, `design_on`)
  has it through `Surface`; the window draws tabs in plan and reads no
  edge line. **Measured:** walls in `surface::tests::sides` and `dc_job`
  `tests/sides/band.rs` (a block across, above and below the middle,
  both flips, both Z zeros, six posts): each side's deepest cut outside
  the outline is the plane within the written rounding, the two views
  agree within 10⁻⁹ mm, the deeper side cuts 13, 15 and 16 mm where the
  middle of the wall cut 16, 19.5 and 20; a tabbed part is held and
  exports, a tab-less one is `PartLoose`. **Moved by the facets' bands:**
  the edge read against the closed form, lens 0.0006 → 0.0021 mm, spoon
  0.054 → 0.108 mm, ball unchanged; the tests' reading allowance (dc-cam
  and dc-gcode) 0.002 → 0.0025 and 0.08 → 0.12 mm; lens fin at 0
  0.043 → 0.040 mm on one flip; spoon tab 0 thinnest 5.015 → 5.014 mm;
  how far a cutter is under the closed-form tab body 0.0016 → 0.0098 mm
  (spoon) and 0.0006 → 0.0021 mm (lens); the spoon quick start's
  uncut figures by a few thousandths. Unchanged: the ball, the fins
  0.76 and 0.43 mm, every gouge check, tab thickness, simulation
  agreement. One expectation changed with the rule: the cube from 8 to
  20 mm in `a_side_view_says_what_its_own_cut_frees` needs 10 mm past
  its line (at mid-stock now) to reach the bed, not 6. **One-sided
  invariance:** no golden, program or `.dcv` changed; the 817-digest
  test passes untouched.
- **Centre in thickness centres the model's height, the maintainer's
  decision of 2026-12-07** (red `d38b647c`, green `d84afb92`), replacing
  slice 33's edge-line centring: `z_bottom = (T − h)/2`, `z_top =
  z_bottom + h`, not rounded to six places (rounding would leave the
  sides unequal by up to 10⁻⁶ mm or change the height); a model centred
  within 10⁻⁹ mm is left as it is. It always succeeds when the model is
  no taller than the stock, a mesh or a heightmap; taller is
  `JobError::ModelTallerThanStock`. **Measured:** the lens, ball, spoon
  (25 mm stock, 1.5 mm each way) and the relief's heightmap, both flips,
  equal within 10⁻⁹ mm. `model_edge_line_mm`, `CentredOutOfStock` and
  `NoEdgeLine` are gone. The spoon quick start uses the button again.
- **CLI commands for a two-sided job, the maintainer's decision of
  2026-12-07** (red `31efa239`, green `d86cd077`): `sides set
  one|two [--flip]`, `sides move <op> top|bottom`, `sides holes
  [--diameter] [--tool] [--allowance]`, `model set --centre`, `tabs add
  <shape> --at X,Y [--profile] [--width] [--thickness]`, model tabs in
  `tabs list` and `tabs clear --tab`. The window's logic moved to
  `dc_job::sides` (`sides/edits.rs`: `set_sides`, `move_to_side`,
  `add_alignment_holes`, `add_model_tab`, `check_model_tab`,
  `keeps_two_sides`, `next_tab_id`, `next_free_id`) and
  `project_from::default_drill`; `dc-app` calls them and maps
  `SideEditError` to its own `CommandError` variants, so its messages and
  tests are unchanged. **Tested:** each command's saved project equals
  the window command's; refusals in the window's words on a one-sided
  project; a lens from `init` to both sides' programs and a simulation.
  **Measured on the quick start** (a binary STL of `two_sided_spoon` in
  the scratch folder, not committed): with the holes from `sides holes`
  in the project the top side's deepest cut is the Drill's 25 mm, open
  through 1502.3 mm² (1375.1 round the spoon, 127.2 the holes), removed
  224.65 cm³, uncut up to 2.191 and 2.224 mm; `check` clean. **Not
  verified:** the app's steps of the quick start (no window run).
- **S29, two models side by side in one operation, fixed** (the 7.7
  exit audit's open finding; red `199f0640`, green the commit that
  records this). **Diagnosis** on two of the committed fixture's
  six-cornered balls at (30, 30) and (47, 47) in a 90 × 90 × 26 mm
  stock, the four surface operations naming both, 2 mm past the edge
  line, `tab1` of the first aimed square at the second and the second
  untabbed: `holding` said the second was held in one place
  (`part_on_one_tab`), the top rough crossed `tab1`'s bar four times
  between the balls and four beyond the second, the build wrote four
  programs, and the simulated stock had the second ball apart. Two
  faults, and the check was the one that erred towards "held": (1) a
  bar ran out to the operation's far side whatever it met, so it ran
  through the second ball and on to the uncut stock beyond, and
  `holding` counted that far end as holding the second ball; (2) a
  by-area rough cuts each target as a part with its own surface, which
  read only its own target's tabs, so the ring round the second ball
  cleared the first's bar; the safety pass holds a rough to the same
  level areas, so it agreed with the cut and not with the tab, while
  `holding` reads the operation as one surface with every tab. The
  finishes (one surface) rode over the bar. **Fixed:** a bar ends where
  it first meets any other model's outline (`model_tab::meets_mm`, the
  one definition of a tab's body, used by every generator, the safety
  pass and `holding`); in a two-sided stock each part of a by-area
  rough keeps the whole operation's tabs (`rough::level_areas`, so the
  generator, `surface_rough_areas` and the cleanup's terraces). The
  second ball is now `PartLoose`; with three tabs of its own pointing
  away both sides are written on grblHAL, LinuxCNC and Mach3, no
  generated cutting move is in `tab1`'s bar, and no rough's level below
  the bar's top may clear it. **Guard:** `holding_and_the_simulated_stock_agree`
  now also holds every model `holding` calls held to the simulated
  stock (`held_in_the_solid`: a cell of its body joined to the stock's
  border by the simulation's own rule, through no other model's
  outline), on its 18 cases and on four seeded layouts of two or three
  balls with tabs anywhere, both flips (layout 0 is the pair above
  with a third ball); before the fix it failed on layout 0. Its cost:
  about 38 s more run alone (90 s in all, from 52). **One assertion
  changed:** `dc_cam` `a_tab_between_two_models_holds_neither` held
  the neighbour "in a third place" by the stock beyond it, the far end
  of the bar that is now gone; it now says two places (its own tabs),
  and loose with no tab of its own, a case added.
  **Sabotage:** without the bar's end the test fails at the verdicts
  (`OnePlace` for the second ball); without the whole's tabs in a part
  it fails at `o2` may clear `tab1`'s bar at level 14. **One-sided
  invariance:** a bar is read only in a two-sided stock and a part's
  tabs change only there; no golden, program or `.dcv` changed, the
  spoon's committed programs are byte for byte as they were (one
  model, so no bar meets another), the 817-digest test untouched.
- **From the maintainer's testing, 2026-12-09.** (1) *Model tabs in
  the window* (`b2525558` red, `b9f7b33b` green): a Tabs group in a
  two-sided model's Properties (count, *Place tabs*, *Clear tabs*,
  *Add evenly* with a Count, one undo step each; Add evenly spaces
  equally by length on each outer outline, half a spacing in, does not
  steer off corners, and refuses more than half the outline covered or
  tabs under 2 mm apart); model tabs listed in the Design Tree as a
  Profile's are; the Tab tool in the Viewport strip. Closes slice 34's
  departures "no Add evenly" and "not in the Design Tree"
  (maintainer). The `two-sided-*` book pictures are one strip button
  out of date. (2) *A model before the thickness* (`4fe3cd83`,
  `39b78a13`): with no thickness the stock top counts as 0; setting it
  later lifts every model, keeping each Top. (3) *A refused number*
  (`b1ee050a`, `085dcb5c`): the shared unit field keeps the refused
  text with its error until a value is taken; Escape returns to the
  value; lengths and rates refuse a decimal comma. The Import sheet,
  tool bar and export panel still keep the error after Escape. (4)
  *A preview lost* (`bcf50622`, `1cea8a19`, `c30ebbea`): a list edit
  made while a slow rough generated dropped its result; a job whose
  inputs the edit left alone now survives. Six such cases were broken;
  the vanishing seen by the maintainer was not reproduced on screen,
  so this is the likely cause, not a confirmed one. Spec sentences
  amended in `ee47a2f7`. **The gate on the joined tree:** clean; 5,088
  pass, 0 fail, 59 ignored.
- **More from the maintainer's testing, 2026-12-09/10.** (1) *Only the
  selected operation* drew nothing (`fa5e0070`, `95babcfd`): it read
  the selection, but a click on an Operations row only opens the
  editor; it now follows `App::current_operation()` (the editor's, or
  a selected one), and with none open draws every eye-open operation.
  (2) *A model field's refusal went to the status bar only*
  (`c03a4d38`, `02c4ccc7`): every model Properties field put the old
  value back; a refusal now stays in its field with its reason. The
  reported White at 0 was a true refusal (Black at was 0 on an
  inverted heightmap). (3) *Top, Depth and Invert* replace White at
  and Black at for a heightmap in Properties, the import sheet and the
  CLI (`30c94f34`, `04f872dc`; the maintainer's decision): no file
  change (`z_top_mm`, `z_top_mm − z_bottom_mm`, `!white_is_high`);
  Depth is never guessed; `--white-at`/`--black-at` are refused naming
  the new flags. `lake-01-sheet.png` and
  `model-heightmap-properties.png` still show the old fields.
  (4) The rough's chapter described the old edge-line rule
  (`a04353a7`). **The gate on the joined tree:** clean; 5,095 pass, 0
  fail, 59 ignored.
- **v0.7.1, built 2026-12-10/11** (specs accepted by the maintainer;
  each has its design addendum beside it in `docs/specs/phase-7/`).
  *Twins and Through* (slices 46–51): `depth: Option<Depth>` (a
  number, Through, Leave, To the middle; file key `depth_mm`), one
  resolver, operation twins (Copy to the other side, Link to…, Unlink,
  Delete both), the never-loose check for drawn parts in two-sided
  projects (`shape_loose`; capability 223, S36), the depth field's ⋯
  menu and typed words; alone 5,190 pass. The maintainer decided: To
  the middle overlaps by twice the through-cut allowance; a cut-out
  reaching the stock's edge is exempt from the drawn-part check; a
  Profile's tab request counts as tabs. *Contour Heightmap* (slices
  37, 38, 40–43): a model from an SVG's filled regions kept as
  vectors (`dc_geometry::terrace`), Top, Depth and Invert, even
  spacing with a folded per-region table, Band margin and Rest, S31,
  the rough's levels on the terraces, the sheet, Properties and CLI,
  Update from file, the generated pond and its quick start; alone
  5,184 pass. Slices 44 (Slopes) and 45 (release) are not built.
  *Joined* in `b4b92e07` (+ `49ef3b4b`, `ca87f1fd`): one format 34
  whose 33→34 step runs both features' checks and changes nothing;
  format-33 files are compared through `test_support::at_current_version`;
  no committed `.dcv`, program or golden changed. **The gate on the
  joined tree:** clean; 5,281 pass, 0 fail, 59 ignored.
  **Open:** the never-loose check says loose for a contour heightmap
  roughed with *The whole stock* on both sides, and for one whose
  land region fills the page (false "loose", cautious); `CHANGELOG.md`
  has no v0.7.1 entries yet; nothing of either feature has been seen
  in the window by eye; `simulate::quality_colour_and_layers_are_preferences`
  flakes about one gate run in four. *Both ways and the carved inlay*
  (accepted 2026-12-11) is being built on the contour line in the
  second worktree; *Rough leave and air cuts* is a draft awaiting the
  maintainer's nine answers.
- **v0.7.1's third feature, joined 2026-12-12.** *Both ways and an
  inlay in a carved surface* (slices 52–58; spec accepted 2026-12-11,
  design `both-ways-and-carved-inlay-design.md`): the Direction notes
  and the lifting hint on a Parallel finish (measured: about 21 % on
  the dome, not the 40 % first estimated); *Alternate direction* on
  open-path Profiles; V-Carve and the Inlay's female *On the model's
  surface* (depths from the carved surface, S35); the male board's
  face as the turned-over surface (within 0.031 mm above it, never
  below; the plug seats on its walls: wall gap ≤ 0.003 mm, floor gap
  about 0.71 mm); the glue-up stop, the plug solid to the stock top
  after it (S34, `RapidIntoPlug`), and the flush-up (the plug within
  0.004 mm of the relief's own finish); the window, the book, a quick
  start (*Inlay a star into a lens*) and CHANGELOG entries for all
  three v0.7.1 features. It was built on the contour line, took the
  phase branch in (`f2de764a`: one format 34, format-33 files compared
  through `at_current_version`) and the phase branch was fast-forwarded
  to it (`a676fdd7`). `cells_inside` was made fast (row fill, exact
  only within 2 µm of an edge), which took the carved tests from about
  48 min to about 4 and speeds the app's own carved generation.
  **Departures awaiting the maintainer:** the male centred on its
  board; the hint shows the measured lifting cost; curved floors
  cleared with end mills only; `dc-gcode` reads `dc_cam::carved`
  (`male_of`, `flush_of`), recorded in `rust-guidelines.md`; the
  flush-up's rough bounded by the finish's area grown by the rough
  cutter's diameter; *Add flush-up* is a tick box; no scrubber marker
  at the glue-up; no seat-lift read-out. Nothing seen in the window by
  eye. **The gate on the phase branch**, the first on the build volume
  (`~/.cargo/config.toml` `build-dir`, `/Volumes/RustBuilds`): clean;
  5,355 pass, 0 fail, 59 ignored.
- **From the maintainer's v0.7.1 testing, 2026-12-12/13.** (1) *A
  layered map could not be roughed at all* (`off_material` with every
  tool, clearance, grouping and scale). The fault was in
  `dc_geometry::offset`: on an outline of thousands of tiny sides (a
  traced shore) `cavalier_contours` returned open pieces on every
  retry and `offset()` closed them into a wrong area, so the rough's
  allowed area had stray holes and S9 rightly refused. `offset()` now
  falls back to `i_overlay`'s outline offset, held to the same area
  test (within 0.4 µm on an 11,000-side shore); nothing changes where
  cavalier worked (`ea0f3600` red, `5be88b93` green; the regression
  map is generated). Cost: the fallback runs after all of cavalier's
  retries (the map's `check` 10 s → 29 s in a debug build): to tighten.
  (2) *A small pit in a heightmap was never roughed to its floor*: the
  rough's solid-floor rule sealed any pit under 5 % of the map. The
  rule no longer applies when every target is a heightmap
  (`8a1e3057`, `62a05e05`). A sweep of 64 roughs over generated maps
  is committed (`43a9cbb2`, about 55 s): 10 failed before, none now.
  **Not fixed:** one rough over two contour heightmaps side by side,
  going down with *To the model's edge*, cuts nothing (each map's
  continuation covers the other); use one rough a map.
  (3) *US spelling* in everything a user reads (the maintainer's
  request): the string table, messages, CLI help, program comments and
  the book (`e36b441a`, `1c24fe95`, `c8cb481b`, `4dc55b7a`,
  `507003ba`). Values a user types or a file holds are written the US
  way and still read the old way (`center`/`centre` for `origin.xy`,
  text align and `--center`; `color`/`colour` for a contour's
  `group_by`, `--group` and `gui.toml`); the warning id
  `image_color_converted` changed (output only). A guard test holds a
  word list. Several book pictures still show the old words.
  (4) The docs review and its samples (`docs/research/`) are in; the
  maintainer decided a four-part book (Get started, Guide, Concepts,
  Reference), to be rewritten when `v0.7.1` is tagged.
  **The gate:** clean; 5,370 pass, 0 fail, 59 ignored.
- **v0.7.1, 2026-12-13/14: more from the maintainer's testing.**
  *Waterline on a dense contour map* (`81abb8d9`, `ee797c0b`): a
  contour level over 12,000 corners is simplified within 0.005 mm
  (the ring's gap already allows it) and the limit after that is
  50,000; the refusal's advice fits the model's kind.
  *Rest roughing for Surface Rough* (spec `rest-rough.md`, 224–232,
  S37 = public rule 26, slices 62–64; joined in `7c1e0f36`): Rest of
  on a rough, *Add rest rough*, chains, the clean-up and Waterline
  reading the whole chain. On a traced map of about 300 × 200 mm with
  eight terraces a 1/4 in rough takes 47 min, its 1/8 in rest 6 min
  (a full 1/8 in rough: almost 6 h), a 1/16 in rest of the rest 6 min
  more. The 1/8 in rest barely lowers what is left uncut (a 1/8 in
  Waterline already reaches it); the 1/16 in one more than halves it.
  Decided: the straight plunge on an inlet's deeper levels stays.
  *Two-sided Profile tabs on drawn shapes work like model tabs*
  (233–237, slices 65–66; the maintainer's decision after twin
  Profiles cut To the middle freed a part with default 3 mm tabs):
  Width and Thickness, centered in the stock, belonging to the shape,
  left by both sides' Profiles; the five sub-decisions agreed
  2026-12-14. The exporter does not check Profile moves against tabs
  (proposed to the maintainer; unanswered).
  *The book* is in four parts (Get started, Guide, Concepts,
  Reference; `docs/book-style.md`), phases 1–3 of
  `docs/research/docs-review-2026-12.md` done: operation guide pages
  cut to task pages, their detail in Reference, safety rules under
  one numbering, the Project checks page generated and held by a test.
  Left: the quick starts (need new screenshots), the other guide
  pages, Surface Rough and Surface Finish.
  **The gate on the joined tree:** clean; 5,438 pass, 0 fail, 59
  ignored. **In hand:** *Stop after* on an operation (accepted
  2026-12-14, being built), and what a rough could not reach with the
  share each smaller bit would reach (approved; replaces the
  `rest_rough_slots` hint). **Backlog:** Setups (#737).

## Where it stands

Baseline before the first slice, on macOS at `60026ff9`: 3,997 tests pass, 50 are
ignored and one fails, `dreamcarve`'s
`gui_equality::the_coaster_example_is_the_quick_starts_coaster`
(`tests/fixtures/coaster.dcv` is not the quick start's coaster), which
no slice of this phase has touched.
`cargo nextest` is not installed on this machine, so the gate's tests
ran as `cargo test --workspace --no-fail-fast`, which includes the doc
tests. After slice 1: 4,032 pass, with the same 50 ignored
and the same one failing. After slice 9: 4,034. After slice 2: 4,070. After
slices 3 and 4, in their worktree before the merge: 4,077. After slice 2: 4,070.
With slices 2 to 4 merged, before slice 8: 4,113. After slice 8: 4,190.
With slices 5 and 6 merged (built in the second worktree, 4,108 and
4,161 there): 4,238. After slice 10: 4,258, with 52 ignored (the two
strict rough parity comparisons are the new ones). After slice 11, on
slices 10 and 13 merged (4,290 and 53): 4,333, with 54 ignored (the
block's strict parallel comparison is the new one). After slice 10's parity
work: 4,334, with 53 ignored (the model-in-pocket comparison is no
longer ignored; the block's inside-the-envelope one is).
At `9dadb8c5`, before slice 11's accuracy work: 4,387, with 54 ignored.
After it and slice 10's coverage test: 4,387 again, with 55 ignored
(the `cliffs` module's tests went with it and `refined`'s and the two
sweeps against triangles came; the block's strict rough comparison is
now a coverage test that runs; the two diagnostics that print are the
new ignored ones).
After slice 12's safety pass and export: 4,406, with 54 ignored (the
update's toolpath half of acceptance 170 runs again) and the same one
failing. The second worktree, with the gouges and the Operations panel
for surface operations, had 4,416 and more. With the two joined and
export open everywhere: 4,437 pass, 54 ignored (the second worktree's
ignored S22 test of a surface project's programs runs now, so no
ignored test came or went against the safety pass's side) and the
same one failing.
After the rough's overhang gap was closed: 4,448 pass (the ball's four
tests, the five of `surface::shadow`, the exact shape's and the safety
pass's refusal), 54 ignored, the same one failing.
After slice 22's first part (the book): 4,454 pass (the three book
fixtures and the three quick starts), 55 ignored (the new screenshot
generator, `book::models_screenshots`), the same one failing.

After the maintainer's three decisions of 2026-12-02 and the four
Waterline fixes: 4,526 pass, 0 fail, 55 ignored.

With slices 17 and 18 merged on them, and the merge's follow-ups:
4,587 pass, 0 fail, 55 ignored (`cargo test --workspace
--no-fail-fast`, the doc tests among them).

With slice 21 merged (`b4972c66`): 4,597 pass, 0 fail, 59 ignored (the
benchmark's four). After its three follow-ups: 4,602 pass, 0 fail, 59
ignored.

After the exit audit (slice 22's end): 4,602 pass, 0 fail, 59 ignored; fmt, clippy, the headers and `mdbook build` clean.

With `main` (0.6.0) merged (`62e44e68`): 4,736 pass, 0 fail, 59
ignored. With its follow-ups and #735 merged (`d230de17`): 4,752 pass,
0 fail, 59 ignored; fmt, clippy, the headers, `mdbook build` and
`cargo doc -D warnings` clean.

On 2026-12-06 the boundary's line ended at 4,768 pass, 0 fail, 59
ignored, and the mesh display's at 4,764, 0 and 59. Joined
(`d238a2ec`): 4,779 pass, 1 fail (the join's, a test that still clicked
a units radio button), 59 ignored. After the maintainer's corrections
of that day: 4,796 pass, 0 fail, 59 ignored; fmt, clippy, the headers
(709 files), `mdbook build` and `cargo doc -D warnings` clean.

### Exit criteria (functional spec)

| Criterion | Where it stands |
| --- | --- |
| Acceptance tests 159–194 (173 and 175 withdrawn) green on Windows, macOS and Linux | **macOS: green.** All 34 are carried by tests that run in the normal suite and pass, but for 188's time budget, which is an ignored test, run by hand at the audit (28.4 s against 60 s; the warning half runs in the suite), and 174, whose test runs and skips all five modellers, no exported pair being committed (the table below). **Windows and Linux: not yet**, CI runs them when the branch reaches `main` |
| Parity with PureCutCNC's surface fixtures (177, 183) and its ported unit tests | Green within the bounds the maintainer settled on 2026-12-01 and 2026-12-02 (design, open questions 2 and 8): rough levels exactly, wall rings within 0.01 mm outside corners, the ring in a recess within 0.02 mm, what the block's rough clears compared by area; finish layouts exactly, heights within each case's stated bound; the two Waterline cases' levels exactly. One strict comparison is ignored and **waits for the maintainer**: `surface_block_parallel_strict`, the pass at Y 42.926 mm where PureCutCNC cuts 0.06 mm into the boss and DreamCarve climbs it, 5.08 mm apart (fails as recorded when run) |
| S23–S26 each have a test on emitted programs for all six post-processors; S27 its tests on `check` and the Export step | Done (the S23–S27 table below) |
| Both test parts cut and the table filled; the round trip timed | **The maintainer's.** The functional spec's table is empty |
| The three quick starts and the four chapters, with screenshots from the build | Done: Carve a relief, Carve a lake from a picture, Design in a 3D modeller (run by `quick_start.rs`); Models, Linked models, Surface Rough, Surface Finish; pictures by `book::models_screenshots`. At the audit every time and size the three quick starts print was compared with the build, including the blocks the runner does not compare (all agree), and the Surface Finish chapter was given slice 21's times |
| ADR-0003 amended; `CONTEXT.md` updated; `NOTICE` for any new dependency | Done: ADR-0003's amendment of 2026-12-02; `CONTEXT.md` has every term the functional spec lists; `NOTICE` has SolidCraft and `tiff` 0.11 |
| The maintainer's review of the working build | **Not done.** The review pictures are in `docs/specs/phase-7/review/`, with what a person still has to look at |
| `v0.7.0-alpha.1`, then `v0.7.0` | **The maintainer's** |

### Acceptance tests

Each test, where it lives and how it runs on macOS at the audit. "Suite"
is `cargo test --workspace`; every one listed passed there.

| # | Carried by | Runs |
| --- | --- | --- |
| 159 | `dc_import::model::stl` `binary_and_ascii_cubes_are_the_same_mesh`, `a_truncated_file_is_refused` | suite |
| 160 | `dc_import::model::obj` `faces_of_any_corner_count_and_syntax_become_fans`, `a_cube_of_quads_is_twelve_triangles`, `a_continued_line_is_one_line`, `a_face_naming_a_missing_vertex_is_skipped_with_a_note`, `a_bad_vertex_refuses_the_file` | suite |
| 161 | `dc_import::model::threemf` `units_and_build_items_place_two_bodies`, `a_declared_extension_is_noted_and_the_mesh_read`, `a_required_extension_is_refused_naming_it`, `a_zip_that_is_no_package_is_refused`; `dc-app` `model_window::a_3mf_states_its_units_and_adds_a_model_a_body` | suite |
| 162 | `dc_project::model_data` `up_and_flip_give_each_blocks_bounds_and_no_mirror`; `dc_job::model` `a_mesh_lands_at_the_corner_with_its_top_at_the_stock_top`, `standing_a_mesh_another_way_remakes_the_outline_and_keeps_the_top`; `the_sheet_waits_for_units` (`dc-app` and the window); `the_preview_follows_up_and_flip` | suite |
| 163 | `dc_geometry::mesh::one_two_and_three_cubes_are_that_many_bodies`; `dc_import::model` `separate_cubes_in_a_file_are_separate_bodies`, `cubes_sharing_an_edge_are_one_body`, `sixty_five_bodies_are_one_with_a_note`; `dc_job::model::several_bodies_make_a_group` | suite |
| 164 | `dc_project::model_data` `quarter_turns_are_exact_and_four_make_none`, `inches_are_25_4`; `dc_job::model` `size_locked_scales_three_and_unlocked_one`, `top_is_measured_from_the_stock_top_and_follows_the_thickness`, the five transforms of `imported_transform`; `properties_show_size_top_and_turn`, `properties_show_size_top_turn_and_source` | suite |
| 165 | `dc_project::model_data` `a_half_pixel_is_the_blend`, `gamma_and_smoothing_shape_the_heights_and_not_the_picture`; `dc_import::model::heights::sixteen_bits_keep_their_levels`; `dc_job::model::white_at_and_black_at_are_the_two_heights_and_invert_swaps_them`; `model_window::a_heightmap_sheet_asks_for_width_and_depths` | suite |
| 166 | `dc_import::model::heights` `png_jpeg_and_tiff_agree`, `colour_is_read_by_brightness`, `a_float_tiff_spans_its_least_and_greatest_value`, `no_data_and_nan_are_the_lowest_and_counted`, `a_flat_tiff_is_refused` | suite |
| 167 | `dc_import::model::outline` `a_cones_outline_is_its_base`, `a_mushrooms_outline_is_its_cap`, `a_heightmaps_outline_is_its_rectangle`; `dc_geometry::mesh::a_mushroom_has_an_overhang_and_a_cone_has_none`; `model_window::a_models_outline_is_picked_snapped_to_and_measured` | suite |
| 168 | `dc_project::migrate` `relief_v33_loads_and_saves_the_same`, `v32_to_v33_adds_no_models` | suite |
| 169 | `dc_app::links` `the_same_bytes_offer_nothing`, `a_change_is_offered_after_two_equal_stats`, `a_missing_source_is_missing`; `dc_job::model::a_model_records_its_source_relative_to_the_project`, `a_changed_source_is_a_warning_and_a_missing_one_is_not`; `dreamcarve-shell` `a_source_is_the_same_changed_or_missing`; the window's `the_change_line_updates_and_ignores` | suite |
| 170 | `dc_job::model::update_keeps_placement_turn_scale_and_operations`; `dc-app` `updating_a_model_is_one_undo_step_that_keeps_the_work`, `updated_toolpaths_are_a_fresh_projects`; `dreamcarve` `cli::model::update_equals_the_apps_update` | suite |
| 171 | `dc_job::model` `the_second_body_alone_is_updated`, `a_new_body_is_offered_and_a_gone_one_listed`; the window's `a_new_body_is_offered_and_a_gone_one_listed`; `cli::model::update_with_several_bodies_and_relink` | suite |
| 172 | `dc_app::links::following_waits_for_an_export`; the window's `following_waits_for_an_export` | suite |
| 174 | `dreamcarve` `modellers::each_modellers_file_imports_at_its_size_and_updates`, with `the_check_holds_a_pair_to_its_sizes` | suite, but **carried in name only**: no exported pair is committed, so all five programs are skipped by name. It needs the maintainer's exports (`tests/fixtures/modellers/README.md`) |
| 176 | `surface::rough` `a_flat_gets_its_own_level`, `nothing_is_cut_under_an_overhang`, `offset_and_raster_clear_the_same_area`, `by_area_and_by_level_cut_the_same_moves`, `no_point_is_inside_the_model_grown_by_the_leave` | suite |
| 177 | `dc-cam` `surface_golden::{surface_block_rough, surface_model_in_pocket_rough, surface_block_rough_coverage}`; `dc-gcode` `golden::surface_rough_cases_cut_at_the_golden_levels` | suite |
| 178 | `the_cutter_never_enters_an_exact_shape` (Parallel, Constant scallop and `refined`), `the_cutter_never_enters_an_exact_shape_with_a_range_set` | suite |
| 179 | `surface::scallop::a_six_millimetre_ball_at_a_twentieth`, `surface::parallel` `scallop_spacing_on_a_flat`, `a_scallop_height_out_of_range_is_refused` | suite. The simulated ridges are measured for Constant scallop and Parallel by 181's test, not on a flat by this one |
| 180 | `surface::waterline` `rings_on_a_cone_are_circles`, `flats_and_the_top_get_their_rings`, `adaptive_rings_cover_a_domes_crown`, `every_cutter_cuts_a_ring_a_level_on_steep_sides`, `a_rings_corners_in_line_are_one_chord` | suite |
| 181 | `surface::constant_scallop::scallops_are_even_on_steep_and_shallow` (through `dc-sim`) | suite |
| 182 | `surface::parallel::slope` `slope_halves_meet_at_forty_five`, `an_empty_range_warns_and_cuts_nothing`, `an_upside_down_range_is_the_error` | suite |
| 183 | `surface_golden::{surface_block_parallel, surface_cone_parallel}`, `waterline::parity::{surface_cone_waterline, surface_block_waterline}` | suite; `surface_block_parallel_strict` ignored, the maintainer's (above) |
| 184 | `surface::boundary` `around_the_model_reaches_one_diameter`, `the_whole_stock_reaches_the_stocks_edges`, `inside_shapes_keeps_the_cutter_inside`; `surface::rough` `the_envelope_is_one_ring`, `a_region_bounds_the_cut`; `surface::parallel::the_boundary_bounds_the_cut` | suite |
| 185 | `surface::cleanup::cleanup_cuts_each_terrace_once` | suite |
| 186 | `surface::boundary` `a_pocket_round_the_model_raises_the_floor`, `a_neighbouring_model_is_kept_out_of`; `the_cutters_body_stays_out_of_kept_material` (Waterline, Constant scallop), `the_cutters_body_stays_out_of_a_kept_shape` and `a_neighbouring_model_is_kept_out_of` (Parallel); `surface::rough` `a_neighbour_is_kept_out_of`, `nothing_is_cut_below_the_floor`; `dc-gcode` `safety::tests::surface::a_program_into_kept_material_is_refused` | suite |
| 187 | `dc-job` `surface_problems::each_surface_problem_has_its_smallest_project`; `surface::rough::what_cannot_be_cut_is_refused` | suite |
| 188 | `surface::drop::a_surface_too_large_is_sampled_more_coarsely_and_says_so` (the warning naming both cells); `dc-job` `surface_bench::a_4000_square_heightmap_generates_in_budget` (the time) | the warning in the suite; **the time budget ignored** (28 s, too long for every run): run by hand at the audit, 28.4 s generating, 63,730 moves, the warning 0.153 for 0.126 mm. To carry it in CI it would need a job that runs it with `--ignored` |
| 189 | `surface::parallel::a_wedge_as_mesh_and_as_picture_cut_alike` | suite |
| 190 | `dc-job` `surface_programs::surface_programs_are_the_committed_ones` (66 committed programs); `dc-gcode` `safety::tests::surface::{every_surface_fixture_passes_on_six_posts, a_relief_above_and_through_the_stock_is_cut_only_in_it}`; `gui_equality::simulating_changes_no_program_of_a_surface_operation` | suite (macOS; "on the three platforms" is CI's) |
| 191 | `dc-job` `simulate::a_groove_too_narrow_is_uncut` | suite |
| 192 | `dc_sim::compare` `a_wall_one_cell_off_is_not_a_gouge`, `a_pocket_across_a_model_is_a_gouge_by_that_pocket`, `gouges_follow_the_threshold`; `dc-job` `simulate::{a_finish_on_a_hemisphere_has_no_gouge, a_rough_with_no_leave_does_not_gouge_a_wedge_and_a_pocket_does}` | suite |
| 193 | `cli::model::{add_list_set, update_equals_the_apps_update, update_with_several_bodies_and_relink}`; `cli::simulate::gouge_over_changes_the_report_and_not_the_picture` | suite |
| 194 | `dreamcarve-app` `models::{the_sheet_waits_for_units, properties_show_size_top_turn_and_source, the_change_line_updates_and_ignores, the_model_layer_and_the_gouge_list, shape_commands_are_off_on_a_model_with_the_reason, the_example_with_a_model_opens_and_simulates, a_frame_tints_a_gouge_and_the_gouge_wins}`, `surface_ops::{a_surface_rough_shows_its_settings_by_choice, a_surface_finish_shows_its_settings_by_strategy_and_tool, the_add_menu_offers_both_kinds_when_there_is_a_model, the_cleanup_is_switched_on_after_roughing}`; the pictures by `review::phase7_review` (ignored, a generator) | suite (the rendering tests found a wgpu adapter here) |

So: 34 acceptance tests, 32 carried by tests that run and pass; 188's
time carried by an ignored test that passes by hand; 174 carried in
name only until the modeller fixtures exist. None is missing a test.

### Safety requirements on emitted programs

| Rule | Tests on written programs | Post-processors and splits |
| --- | --- | --- |
| S23 below the stock or the floor | `safety::tests::surface::a_program_below_the_floor_is_refused` (a block lowered 0.05 mm, refused), `a_program_into_the_margin_round_a_heightmap_is_refused`, `a_relief_above_and_through_the_stock_is_cut_only_in_it`; `surface_programs_are_the_committed_ones` (the deepest cut of each program from its extents) | the refusals on the safety pass; the relief raised and sunk on all six, millimetres and inches, a program a tool; the committed programs on all six, each one's own split and a program a tool on grblHAL and LinuxCNC |
| S24 into the model | `a_program_into_the_model_is_refused`, `a_program_into_a_bulge_between_two_levels_is_refused`; with the sweeps on the toolpaths (`the_cutter_never_enters_an_exact_shape`, `no_point_is_inside_the_model_grown_by_the_leave`, `the_golden_models_are_never_cut_into`) | every program of `every_surface_fixture_passes_on_six_posts` passes the whole safety pass: 18 fixtures (wedge, dome, ball, relief raised and sunk, a recess, a neighbour, a fence, entries, and Waterline and Constant scallop on three of them), all six, both units, every split the post-processor has (its own, a program a tool, one program where it changes tools) |
| S25 kept material | `a_program_into_kept_material_is_refused` (a keep-out shape, a neighbour, the boundary's edge, a Pocket's wall; rough and finish) | as S24 |
| S26 descents fed as plunges | `descents_are_fed_as_plunges_in_the_written_program` (every cutting move's fall rate against the plunge rate, by the numbers written; a tool with no spindle speed writes no program) | the 18 fixtures on all six, both units, each operation's own program |
| S27 an update never silent | `cli::model::check_warns_of_a_changed_source`, `dc_job::model::a_changed_source_is_a_warning_and_a_missing_one_is_not`; `dc-app` `models::a_changed_source_is_the_export_steps_warning_until_it_is_taken` (the Export step's warning and its mark) | not per post-processor: the warning is `check`'s and the Export step's |

`no_arc_is_fitted_to_a_surface_pass` (functional 150) runs on all six
too.

### The checks CI runs and the local gate does not (2026-12-02)

- `cargo doc --no-deps --workspace`, with `RUSTDOCFLAGS="-D warnings"`,
  with and without `--document-private-items`: **failed first**, on six
  doc links of phase 7's code (an unresolved `drop_tip_mm` and
  `ModelSource::body`, `outline`, `edit` and `update` each both a
  function and a module, one redundant target); mended, both pass.
- `cargo deny check licenses advisories` (CI's command): pass. The full
  `cargo deny check` fails on bans (wildcard path dependencies of
  `tools/grbl-sim-motion` and `tools/linuxcnc-sim`, older than this
  phase), which CI does not check.
- `mdbook build docs/book`: pass.
- The third-party licences test (`third_party_licenses_cover_lockfile`,
  cargo-about 0.9.2): pass. Its neighbour that builds a release archive
  was not run (a release build).
- `dist plan` and `dist generate --check`: pass.
- Clippy for `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu`:
  **not run**. This machine's Rust is now Homebrew's 1.99.1 with only
  `aarch64-apple-darwin`, and no rustup to add targets; CI runs clippy
  on all three platforms.
- `gcode-conformance` needs LinuxCNC and runs in CI only.

### Build against spec, at the exit

Every difference the slices recorded is in the spec it belongs to (the
amendments are in the commits that made them), but these, which need
the maintainer:

- **The block's parallel pass at Y 42.926 mm** (acceptance 183): which
  program is right where PureCutCNC cuts 0.06 mm into the boss.
- **The test parts' models.** The functional spec has the relief from
  "a free, permissively licensed relief STL (chosen in the design
  spec)" and the lake bed from "a public-domain bathymetry picture"; the
  design spec chose neither. The book uses DreamCarve's own relief and
  a made-up depth chart, and the benchmark makes its parts from
  arithmetic. Which files are cut is the maintainer's.
- **The modeller fixtures** (acceptance 174) and the recipes marked *Not
  yet verified* in Linked models.
- **Windows**: the source-path rules and Open and Show in folder have
  not run there.

### Part A of the exit, 2026-12-02

- The Surface Finish chapter's two `slice 21: time` places hold the
  research's figures, said as test-build times on an Apple-silicon Mac:
  the three strategies on the 150 × 100 mm relief at 0.05 mm, 3.4 to
  4.5 s to make and 6 to 8 s to export; Constant scallop against
  Parallel, a third more moves (27,529 and 20,712, where it had said
  three times as many before the chords), 4.5 s against 3.9 and on the
  lake 9.4 against 8.0.
- The book's surface pictures were taken again (six changed with
  slice 21's start marks and Waterline's chords; their captions' times
  agree), and the review's `h8` to `h15`.
- `lake-01-sheet` came out the same on every run here; what changed it
  was the start screen behind the sheet, whose recent files are the
  projects the generator's earlier scenes opened, so each scene added
  before it (f35fbf07, 65ed65c1) moved the background. The generator now
  forgets the recent files before that window; two runs after it were
  byte-identical. The sheet's File row still shows the machine's
  temporary folder, as `relief-01-sheet` does.

## Slices

| # | Slice | State |
| --- | --- | --- |
| 0 | The specs: `functional.md` (capabilities 128–154, acceptance 159–194, S23–S27), `design.md` (22 slices), the survey; `NOTES.md` folded in; the roadmap's phase 7 brought up to date | done |
| 1 | `dc-geometry`: meshes and height grids. `TriMesh`, `Box3`, `Affine3`, `HeightGrid` (conservative sampling, `mask`, `contours`), `Digest` moved from `dc-sim`, the six exact shapes behind `test-support` | done |
| 2 | Format 33. `Model`, `ModelSource`, mesh and heightmap payloads behind `Arc`; `local_mesh`, `local_heights`; a definition's `model`; `SurfaceRoughOp` and `SurfaceFinishOp`, with generators that refuse until slices 10 and 11; `v32_to_v33`; sixteen new `Problem`s; the project-file chapter | done |
| 3 | STL and OBJ. `dc_import::model::{read_mesh, sniff}`, `stl.rs` (from SolidCraft at `96f8d1b3`), `obj.rs` (from PureCutCNC); SolidCraft in `NOTICE` and `AGENTS.md`; its header form in check-headers | done |
| 4 | 3MF. `threemf.rs` (from SolidCraft, checked against the core specification): units, objects, components, build items; limits on what a file may cost to read | done |
| 5 | Heightmap pictures and the outline. `read_heights` for PNG, JPEG and TIFF (8 and 16 bits, 32-bit float and signed with no-data) to 16-bit gray; `outline` of a mesh from above; `tiff` 0.11, decode only | done |
| 6 | Placing, and `dreamcarve model add \| list \| set`. `dc_job::model` (`place_mesh`, `place_heightmap`, the edits), `AddModels` and `SetModel` as undo steps, `init` on a model, the 16-bit PNG encoder; one `MeshUnits` | done |
| 7 | The window, models. The model sheet, the 2D picture and outline, Properties, the Model layer on Simulate, *New from model…*, the start screen's example with a model (`dc-app` `model_window.rs`, the window's `models.rs`; review pictures `a` to `e`) | done |
| 8 | The surface. `dc_cam::surface`: `Tip` for the four cutters, `slice`, `section` (meshes and heightmaps, the budgets), `drop_tip_mm` with its two bounds and the cell rule, `Surface::of_rough` and `of_finish` (targets placed, domain, floor, tabs), `Kept`, `descent_feed_mm_min`, `scallop`; three warnings, seven errors; `tools/parity/mesh-export.ts` | done |
| 9 | Pocket, a level at a time. `pocket::level::{plan_level, cut_level}`; Pocket and V-Carve's clearing call them a pass at a time; the 29 golden cases unchanged | done |
| 10 | Surface Rough. `dc_cam::surface::rough`: levels with flats, each level's area cleared by `pocket::level`, both strategies, directions and orders, entries from safe Z; `surface_floor_collapsed`, `surface_below_stock`, three errors; generated by `dc-job` and not exported until slice 12; the two PureCutCNC rough cases, in millimetres, compared at the toolpath: levels exactly, wall rings within 0.01 mm outside corners, the ring in a recess within 0.02 mm; the envelope under a Pocket from the model at the floor | done |
| 11 | Surface Finish, Parallel. `dc_cam::surface::{parallel, refined}`: passes at an angle laid out as PureCutCNC's, each following the surface within 0.1 mm with the tool's own shape for all four cutters, the three directions, links that stay down only where they clear, the floor, tabs and kept material; `surface_beyond_flute`, `surface_scallop_not_used`, four errors and three bounds on the work; Waterline, Constant scallop, the slope range and cleanup refused by name; generated by `dc-job` and not exported until slice 12; the two PureCutCNC parallel cases, compared at the toolpath | done |
| 12 | The safety pass and export. `Material::Surface` (S23 to S25 on the written program), no arc fitted, three errors, export open on six post-processors, acceptance 190's committed programs; a finish in a recess keeps its walls | done (the safety pass and export; the Operations panel for both kinds, `surface_finish_outside_rough` and the surface problems, built in the second worktree; joined) |
| 13 | Update. `dc_job::model::update` and `apply_update`, `UpdateModels` and `RelinkModel` as undo steps, `dc_app::links`, `dreamcarve model update \| relink`, the changed-source warning of `check` and `export` (S27); a recorded source path classified part by part before any file is touched | done |
| 14 | The window, links. Probing, the change line, Source in Properties, following; the modeller fixtures' recipe (`tests/fixtures/modellers/README.md`), with no exported pair yet (review pictures `f`) | done (the fixtures the maintainer's) |
| 15 | The slope range. `surface/slope.rs`: the slope of the cutter-location surface on the operation's grid, the mask, `SlopeDomain`; Parallel cut only inside it, links kept inside it; the panel's Slope fields | done |
| 16 | Waterline. `surface/waterline.rs`: levels and flats, rings from cumulative sections held at contact, adaptive bands and filled tops; cone parity (the block's was captured in slice 17); the panel | done |
| 17 | Constant scallop. `surface/{field.rs, constant_scallop.rs}`: a geodesic field on the surface's grid, passes a spacing apart held to the fine cells; the block's Waterline parity captured (built in the second worktree) | done |
| 18 | Cleanup, and the tapered ball nose's scallop rule. `surface/cleanup.rs`: walls and floors of the nearest rough's terraces before the passes; the rule held in all three strategies (built in the second worktree; Waterline's step-down at the merge) | done |
| 19 | Gouges. Found against the model, and uncut material after a finish (built in the second worktree) | done |
| 20 | The window, the check. Gouges on the Simulate step: the tint, the list, the count (built in the second worktree) | done |
| 21 | Size and speed. `docs/research/surface-size-and-speed.md`: the benchmark (`dc-job/tests/surface_bench.rs`), a region's point test, a heightmap's fine cells without allocating, the engine optimised in the dev profile, Constant scallop's chords, the preview's start marks (built in its own worktree). After it: links held to the domain all along, the benchmark's parts the same in every build, Waterline's chords | done |
| 22 | The book and the exit. First part done: the three quick starts (run by `quick_start.rs`, pictures by `book::models_screenshots`), Models, Linked models, Surface Rough and Surface Finish, the chapters brought up to models, `CONTEXT.md`, ADR-0003 amended, the contributing pages. Left for the second part: Waterline, Constant scallop, the slope range and Cleanup in the Surface Finish chapter, with pictures of each; the exit audit; the test parts' table. Waterline and the slope range written up after slices 15 and 16: Surface Finish's Strategy, Waterline and Slope range sections with two pictures, section 9 of Carve a relief (a Waterline 45–90° and a Parallel 0–45°, run by `quick_start.rs`), `CONTEXT.md`, and the review's `h8` to `h10` taken again. Second part: Constant scallop and After roughing with a picture each, the phase's pages checked against the build. The exit: slice 21's figures, the pictures taken again, the doc links rustdoc refused, the exit audit ("Where it stands"); the test parts' table is the maintainer's | done |

## Sub-phase 7.7: two-sided machining

The slices of `docs/specs/phase-7/two-sided-design.md`, "Slices". The
process is this file's "Process"; the gate adds `mdbook build
docs/book` and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
--no-deps`.

| # | Slice | State |
| --- | --- | --- |
| 23 | Sides in format 33. `Face`, `Flip`, `Sides`, the face of every operation and of a Profile's tab, *Past the edge line*, `ModelTab`, `Model::seen_from`, eight new `Problem`s, the fixture `two-sided.dcv`, the project-file chapter and five terms of `CONTEXT.md`; nothing reads them yet, and a two-sided project is refused by name by every generator and by the safety pass | done |
| 24 | The shapes. `lens`, the ball, `spoon`, `TwoFaced` (`dc-geometry`, test-support); with it, no empty tool-change program and a rough that cut nothing clears nothing | done |
| 25 | The mirror. `Turn` (the two formulas, once), `Project::turned` and `on_side` (a side view is an ordinary project, its operations all on its top), the model seen from below (`z → h − z` with the instance's plan mirror: a half turn), a heightmap's flat base, `Model::key` by face, `dc_job::sides::to_project`, the handedness written out for slice 26; the generators and the safety pass still refuse | done |
| 26 | Programs a side, 2.5D. `dc_job::build` on views, `EmitOp`'s face, setups, names, the header lines, S28, `export --side` | done |
| 27 | The window, sides. The Stock step's Sides and Turned over, the side switch (`App::face`), the Bottom view (one mirror, in the camera), the list and the Scene of the side shown, a new operation and a new tab on it, an operation moved to the other side, Program Details by setup with the turn | done |
| 28 | Surfaces from below, and the edge line. `Rim`'s lowest and `edge_at`, *Past the edge line* in `continued_at`, both surface kinds on the bottom, the safety pass on six post-processors | done |
| 29 | Model tabs in the surface. Footprints, every strategy, S23 on a tab | done |
| 30 | Never loose. `left_beside`, `holding`, `PartLoose` in `project_checks` and in `emit_programs`, `part_on_one_tab`, `side_order`; as built, every operation of both sides in cells joined to the stock's uncut border | done |
| 31 | The stock from both faces. `dc_sim::Solid` (two fields and the `Turn`; open, thinnest, volume counted once, pieces), the plan's `turn` and a plan a face, `design_on`, the report a side with what is left between, a picture a face, `simulate --side`; on 2.5D operations of both sides. Waiting: the ball and the band (slice 28), the model tabs (slice 29) | done |
| 32 | The window, simulate. Two fields in `Built`, the clock over two playbacks, the turn marker, the renderer, `View3::Bottom` | done |
| 33 | Alignment holes and Centre in thickness. `dc_job::sides::alignment_holes` (pairs through `Turn::point`), `AddAlignmentHoles` (the circles in a group, one top-side Drill through the stock), the hint at the button, `ModelEdit::CentreInThickness` (the edge line at half the thickness) and its row in Properties; with it the joined tree's gate, slice 31's two tab tests, and the Simulate decisions of 2026-12-07 (the view with the switch, 9 for the Bottom view) | done |
| 34 | The window, tabs and the error. The Tab tool on a model, Thickness, *Past the edge line*'s row, the loose error with *Place tabs*; with it the tab Problems of slice 29 and the model tabs in the generation digest | done |
| 35 | Links and copies. Tabs through an update (by fraction from the anchor, or left for validation), tabs on a copy (each copy its own, new ids, two sides only) | done |
| 36 | The spoon, the book and the exit. First half: the book drafted. Second half: `spoon.stl` generated and held, the test part's project and programs on six posts, the quick start run as written, the book's and the review's pictures (the flip cards' names fixed), the 7.7 loose ends closed or carried, ADR-0003's amendment finalised for the maintainer, the exit audit ("Sub-phase 7.7: where it stands") | done |

## Sub-phase 7.7: where it stands (slice 36's exit audit, 2026-12-07)

The form of "Where it stands" above, for two-sided machining
(`docs/specs/phase-7/two-sided.md`, capabilities 155–170, acceptance
195–207, S28–S30; `two-sided-design.md`). Every test named here ran
in the gate on this branch's last commit on macOS: `cargo test --workspace
--no-fail-fast` 5,066 passed, 0 failed, 59 ignored; fmt, clippy
`-D warnings`, the headers, `mdbook build` and `cargo doc -D warnings`
clean. (Before the second half, at `b42e480e`: 5,055, 0, 59.)

### Slice 36, second half, as built

- **The fixture.** `tests/fixtures/book/spoon.stl`, a binary STL of
  `dc_geometry::mesh::shapes::two_faced::two_sided_spoon` (250 × 60 ×
  22 mm, 4 288 triangles, f32 corners, zero normals), written by
  `dc-job` `tests/book_fixtures.rs`
  (`the_spoon_stl_is_the_generated_spoon`), which holds the committed
  file to what it builds byte for byte (`DC_BLESS=1` writes it); the
  folder's README says it is DreamCarve's own, Apache-2.0.
- **The test part.** `tests/fixtures/book/spoon.dcv`, the project the
  quick start's command-line steps make (Sides Two, left to right,
  25 mm stock, work zero at the centre, the spoon centred 1.5 mm each
  way, four alignment holes of 6.35 mm and their top-side Drill, a
  Surface Rough with the 1/4 in end mill and a Parallel Surface Finish
  with the 1/8 in ball nose on each side, *To the model's edge*, the
  finishes 2 mm past the edge line, four model tabs 10 × 6 mm at the
  bowl's tip, both sides of the bowl and the handle's end; the tools'
  feeds are the quick start's stated examples). `quick_start.rs`
  `spoon_quick_start_runs` runs the chapter as written (every command,
  every printed block, the pasted operations, the program excerpt) and
  holds the project to the committed file. Its programs:
  `dc-job` `tests/sides/spoon.rs`
  `the_spoon_exports_on_six_posts_and_both_splits` (the design's name;
  in `tests/sides/spoon.rs`, a module of `tests/sides.rs`) writes them
  on six post-processors in millimetres and inches, the second split
  where a post has one, checks each (one side, its header, its order,
  its name, nothing below the bed but the written rounding) and holds
  them to `crates/dc-job/tests/expected/spoon/`: a digest a case and the
  chapter's four grblHAL programs in full.
- **The pictures.** Book: `spoon-01-stock` to `spoon-04-bottom-view`,
  `two-sided-stock`, `two-sided-bottom`, `two-sided-tabs-top`,
  `simulate-two-sided-turn`, `simulate-two-sided-bottom` (by
  `book::models_screenshots`, which drives the quick start's steps 1
  to 3 in the window and holds what the chapter says there), and
  `stock-step` taken again with its Sides row. Review: `j1` to `j12`,
  both themes, by `review::phase7_review` (`phase7_sides`; the design
  named a `two_sided_review` generator: the scenes joined the existing
  one so no ignored test was added). Each was looked at; what looked
  wrong is in `docs/specs/phase-7/review/README.md`, "Sub-phase 7.7".
  **Fixed:** the flip cards' names ran over their cards
  (`widgets::side_switch::tests::each_name_is_inside_its_card`, red
  then green). **Measured:** `viewport.flip_line` 4.7:1 / 7.4:1 on the
  bottom side's stock, at least 4.9:1 / 7.5:1 on the cards, against
  the 3:1 rule for marks; `experience.md` has the numbers.
- **ADR-0003's third amendment** matches the build and is no longer
  marked a draft; it is the maintainer's to accept.
- **Test time added** by the second half: the quick start about 75 s
  (three 25 s runs of `check`, `simulate` and `export` on the spoon),
  the spoon's programs about 46 s (thirteen cases side by side), two
  tabbed balls about 130 s, the spoon's rough front to back about
  25 s; the rest a few seconds.

### Capabilities 155–170

| # | Carried by | Gap |
| --- | --- | --- |
| 155 Sides | `dc_project::side::tests::{two_sides_round_trip, a_one_sided_project_saves_nothing_new}`; `dc_app` `one_is_refused_while_something_needs_two_sides`; window `sides_and_turned_over_on_the_stock_step`, `one_is_refused_while_the_bottom_has_an_operation`; CLI `sides set` (`cli/sides.rs`) | The Sides row says the first reason only (`j1`) |
| 156 The side switch | window `the_switch_is_one_state_on_three_steps`, `the_bottom_view_draws_the_mirror_and_says_so`, `a_frame_of_the_bottom_side_is_the_mirror`; `dc_app` `the_bottom_side_is_drawn_as_the_stock_lies_turned_over` | A model tab's Position in Properties is the project's, not the side's (`j5`): whether 156's read-out covers Properties is the maintainer's |
| 157 Work zero | `work_zero_is_not_turned`, `a_marked_point_is_cut_at_its_mirror_image`; `dc_app` `the_stock_step_says_what_stays_put_for_the_work_zero` | — |
| 158 In the thickness | `dc-job` `tests/sides/centre.rs`; window `centre_in_thickness_is_in_a_models_properties`; `model_outside_stock` | — |
| 159 Alignment holes | `sides::holes::tests`, `the_drill_stays_within_the_allowance`, `add_alignment_holes_is_one_undo_step` (both crates), `project_checks_carries_the_hint` | **Not in the Shape menu**, only on the Stock step and `sides holes` (159 names both): the maintainer's |
| 160 Operations on a side | `a_bottom_operation_is_the_top_operation_of_the_mirrored_drawing`, `climb_on_the_bottom_has_the_stock_on_the_same_hand`, `a_pocket_on_the_bottom_lands_under_the_part`; `photo_on_bottom_side`; `dc_app` `the_list_and_a_new_operation_are_the_side_shown` | — |
| 161 Its own side | `each_side_sees_its_own_face`, `a_rough_from_below_never_cuts_the_model`, `a_bottom_surface_operation_is_the_top_one_of_the_turned_model` | — |
| 162 The edge line | `past_the_edge_line_overlaps_or_leaves_a_band`, `a_wall_is_cut_to_mid_stock_or_its_nearest_end_from_each_side`, `dc-job` `tests/sides/band.rs`, `the_ball_is_cut_to_its_equator_from_both_sides`, `a_flat_end_mill_leaves_no_fin_at_an_upright_edge` | Known limits below |
| 163 Tabs on a model | `no_move_of_any_strategy_enters_a_tab`, `tabs_stand_under_the_whole_stock_and_inside_shapes`, `each_tab_is_left_at_its_width_and_thickness`, `a_tab_that_cannot_stand_is_refused_and_not_cut_away`; window `a_model_tab_has_a_thickness` | No *Add evenly*; a bar, not the design's strip |
| 164 Never loose | `dc_cam::surface::tests::held`, `dc-job` `tests/sides/held.rs` (`a_loose_part_is_an_error_on_every_path`, `one_tab_warns_and_exports`, `holding_and_the_simulated_stock_agree`, `several_tabbed_models_in_one_operation_are_each_held`, `a_tab_aimed_at_a_neighbour_holds_neither_and_stands`); window `the_loose_error_is_on_its_operation`; CLI `a_loose_part_is_not_exported` | Parts of 2D shapes |
| 165 Order | `a_bottom_rough_listed_before_the_top_finish_warns` (dc-cam and dc-job) | — |
| 166 Both faces | `dc_sim::solid::tests`; `dc-job` `tests/two_faces.rs`; `dc_app` `tests/sim_sides.rs`; window `the_turn_marker_stops_playback_once`, `the_bottom_view_is_a_preset`, `the_side_switch_and_the_timeline_agree`, `the_side_switch_moves_the_3d_view`, `gouges_are_listed_by_side` | No read-out from below; no piece count |
| 167 The model from both faces | `a_model_is_pictured_from_the_side_shown`, `a_mirrored_model_is_sent_with_its_faces_looking_outward` | A real mesh from below seen by eye only in `j4`, `j11` |
| 168 Programs a side | `dc-job` `tests/sides/programs.rs`, `tests/sides/spoon.rs`; `dc-gcode` `safety/tests/sides.rs`; CLI `export_side_writes_one_sides_files`, `side_with_the_male_board_is_refused`; `program_details_lists_the_turn` (both), `program_details_says_what_is_left_out`; `setup_sheet` `a_two_sided_sheet_has_the_turn_between_the_sides` | — |
| 169 In the file | `every_committed_project_file_saves_what_it_saved`, `two_sides_round_trip`, `every_kind_has_a_face_and_keeps_its_settings_when_moved` | — |
| 170 Everything else | `an_updated_model_keeps_its_tabs_by_fraction`, `a_copy_carries_its_tabs_and_both_sides`; the undo tests of each command | Tabs are not re-seated on a restand or a turn of the model |

### Acceptance tests 195–207

| # | Carried by | Runs |
| --- | --- | --- |
| 195 | `a_one_sided_project_saves_nothing_new`, `one_is_refused_while_something_needs_two_sides`, `one_is_refused_while_the_bottom_has_an_operation`, `an_operation_moved_to_the_other_side_keeps_its_settings` (dc-app, window), `every_kind_has_a_face_and_keeps_its_settings_when_moved` | suite |
| 196 | `each_flip_is_its_table`, `work_zero_is_not_turned`, `a_marked_point_is_cut_at_its_mirror_image` (both flips × centre and four corners), `the_bottom_side_is_drawn_as_the_stock_lies_turned_over` | suite |
| 197 | `a_hole_from_both_sides_meets_itself`, `a_hole_seen_from_both_sides_is_on_one_axis` | suite |
| 198 | `each_side_sees_its_own_face` (the lens, four tips) | suite |
| 199 | `past_the_edge_line_overlaps_or_leaves_a_band`, `the_ball_is_cut_to_its_equator_from_both_sides`, `a_band_left_is_uncut_on_both_faces` | suite |
| 200 | `no_move_of_any_strategy_enters_a_tab`, `tabs_stand_under_the_whole_stock_and_inside_shapes`, `the_cut_round_the_ball_is_open_except_at_its_tabs`, `a_model_tabs_body_stands_between_the_faces_and_joins_the_pieces` | suite |
| 201 | `a_loose_part_is_an_error_on_every_path`, `a_loose_part_writes_nothing_for_either_side`, `one_tab_warns_and_exports`, `a_negative_past_the_edge_line_is_a_skin_all_round` | suite |
| 202 | `a_bottom_rough_listed_before_the_top_finish_warns` | suite |
| 203 | `the_ball_stands_within_tolerance_on_both_faces`, `the_cut_round_the_ball_is_open_except_at_its_tabs`, `playback_through_the_turn_ends_where_the_build_ends`, `a_gouge_on_the_bottom_is_the_bottoms` | suite |
| 204 | `no_program_holds_two_sides`, `every_header_names_its_side_on_six_posts` (both crates), `the_ball_and_the_spoon_pass_on_six_posts_and_both_splits`, `the_spoon_exports_on_six_posts_and_both_splits` (the test part, mm and inches), `the_bottom_programs_cut_the_underside_of_turned_stock`, `export_side_writes_one_sides_files` | suite (macOS; the three platforms are CI's) |
| 205 | `a_pocket_on_the_bottom_lands_under_the_part` | suite |
| 206 | `an_updated_model_keeps_its_tabs_by_fraction` | suite |
| 207 | window `sides_and_turned_over_on_the_stock_step`, `the_switch_is_one_state_on_three_steps`, `add_alignment_holes_is_one_undo_step`, `a_model_tab_has_a_thickness`, `the_loose_error_is_on_its_operation`, `the_bottom_view_is_a_preset`; the pictures `j1` to `j12` by `review::phase7_review` (ignored, a generator) | suite; the pictures by hand |

So: 13 acceptance tests, all carried by tests that run and pass. The
test part's success (the faces meeting within 0.3 mm, the bowl's wall
within 0.4 mm, the tabs holding) is the maintainer's, at the machine.

### Safety requirements S28–S30

| Rule | Tests on written programs | Post-processors |
| --- | --- | --- |
| S28 one side a program | `no_program_holds_two_sides`, `every_header_names_its_side_on_six_posts`, `a_program_given_the_other_sides_span_is_refused`, `a_program_with_its_side_line_removed_is_refused` (sabotage); `the_spoon_exports_on_six_posts_and_both_splits` | six, both splits, mm and inches |
| S29 held | `a_loose_part_is_an_error_on_every_path`, `the_emitter_refuses_a_loose_part_whatever_it_is_told` (sabotage), `a_program_lowered_into_a_tab_is_refused` (sabotage), `a_tabbed_model_passes_on_six_posts_and_both_splits`, `side_by_side_models_are_written_only_when_each_is_held`, CLI `a_loose_part_is_not_exported` | six, both splits; side by side on three |
| S30 the mirror | `a_bottom_program_cut_into_the_top_view_is_refused`, `a_bottom_program_of_the_other_flip_is_refused`, `a_bottom_program_into_the_underside_is_refused` (sabotage), `a_bottom_operation_is_the_top_operation_of_the_mirrored_drawing`, `a_bottom_surface_operation_is_the_top_one_of_the_turned_model`, `the_turned_project_simulates_to_the_mirrored_solid` | six |

### Found at the exit, open

- **One-sided, slice 28's finding 2** (recommended follow-up slice, not
  touched): on a rim that is not level, *To the model's edge* Parallel
  passes are split wherever the rim's height changes: on the spoon
  85 mm of pass is cut beside the model one-sided against 527 mm
  two-sided.
- **Pictures**, listed in the review README: a thin line over the
  handle in the Bottom view (`j11`, likely the parked tool drawn
  through the stock); *Model* twice at the head of a model's
  Properties (also the committed `c1`; it predates 7.7); the tab's
  Position frame (`j5`: on the Bottom side a model tab's Position reads
  in project coordinates).
- **Small, not fixed:** the Sides row shows only the first reason it is
  locked (`j1`); *Add alignment holes* is not in the Shape menu, though
  capability 159 names it there (it is on the Stock step and `sides
  holes`).

### Found at the exit, closed since

- **S29, two models side by side in one operation** (found by
  `several_tabbed_models_in_one_operation_are_each_held`, 2026-12-07):
  `holding` called a model held in one place by a neighbour's tab that
  the rough cut through and the safety pass let through. Fixed, and
  why, in the last bullet of "Decisions made while building"; tests
  `a_tab_aimed_at_a_neighbour_holds_neither_and_stands`,
  `side_by_side_models_are_written_only_when_each_is_held`, and the
  guard in `holding_and_the_simulated_stock_agree`.

### Departures from the two specs, awaiting the maintainer

Each is in `two-sided-design.md` where it was built: a model tab's
body is a bar, not the nearest-point strip (slice 29); `T` and `B` are
not the switch's keys, the switch is a pill at the Viewport's bottom
right, the flip line has no turn glyph, the switch does not scroll
Program Details (slice 27); the shader has no mirror, `View3::Bottom`
carries the flip (slice 32); every operation is counted by the
never-loose check, a Profile's tabs do not outlast surfacing from the
other side, the bottom's finish is named where the rough leaves a skin
(slice 30); the loose error is found by its wording, and
`model_tab_not_cut_round` is drawn hollow but not raised (slice 34);
`simulate --side` names the picture by its side, a `part.png` that is
not a heightmap still refuses a two-sided run (slice 31); the fillet a
ball leaves at an upright edge is listed as uncut material (the joined
tree of slices 28 and 31); *Add alignment holes* is not in the Shape
menu; the design's `two_sided_review` generator is scenes `j` of
`phase7_review`. Settled already by the maintainer on 2026-12-07: the
band rule, *Centre in thickness* on the model's height, the CLI
commands, the timeline driving the switch, the Bottom view with the
switch and key 9.

### Loose ends of the 7.7 bullets

Closed with a test: the setup sheet's turn line
(`a_two_sided_sheet_has_the_turn_between_the_sides`); the carve facts
of a bottom-side Inlay (`a_bottom_inlays_carve_facts_are_the_mirrored_drawings`);
`--side` with `--board male` (`side_with_the_male_board_is_refused`);
the *Program Details* left-out line
(`program_details_says_what_is_left_out`); tabs under *The whole
stock* and *Inside shapes*
(`tabs_stand_under_the_whole_stock_and_inside_shapes`); several tabbed
models in one operation (apart: `several_tabbed_models_in_one_operation_are_each_held`;
side by side: `a_tab_aimed_at_a_neighbour_holds_neither_and_stands`); the spoon in inches on the
posts (`the_spoon_exports_on_six_posts_and_both_splits`, six posts); a
flat end mill's fin (`a_flat_end_mill_leaves_no_fin_at_an_upright_edge`:
0.0000 mm between the sides over 3 204 cells, both flips); the spoon's
rough front to back (`a_rough_from_below_never_cuts_the_model`, now
both flips for the spoon at 0 past); the app's steps 1 to 3 of the
quick start (driven in the window by the book's generator); the lens
and the spoon in slice 25's shape tests (already in). Carried, open:
the neck tab's width by a line across it (slice 29; a person or a
follow-up); the simulation's cost at Fine on a large stock (slice 31,
unmeasured); the pointer shapes on the handles and a rotation's
read-out on the mirrored view, the view turning with the playback, the
tool from below while it cuts (a person, by eye); Windows and Linux
(CI).

### What remains the maintainer's

- The spoon cut at the machine and the functional spec's test-part row
  filled.
- The review of the working build by eye (`docs/specs/phase-7/review/`,
  `j1` to `j12` and the README's list).
- Accepting ADR-0003's amendment of 2026-12-07 (and setting its
  `amended` date), and the departures above.
- The follow-up slice: the one-sided Parallel split on a non-level
  rim.
- Pushing `grayzu/Phase-7`, and the tags `v0.7.0-alpha.1` and
  `v0.7.0`.

### Known limits (in the book)

Parts made only of 2D shapes are not checked for being cut loose; the
check errs towards "loose" (a fin, a V-bit taken through, footprints
grown by half a cell); a Parallel finish leaves up to 1.5 mm at an
upright edge whatever *Past the edge line* says; a rough's ring stops
up to a step-down above the line; no *Add evenly* for model tabs; a
new model tab takes the default size, not the last typed; model tabs
are not in the Design Tree; no CLI command adds an operation, sets the
thickness or the work zero (the quick start edits the file there).

- **2026-12-13, Stop after and the unreached-area read-out.** Stop after
  (spec `stop-after.md`, capabilities 238–243, acceptance 264–270,
  S38 = public rule 27, slices 67–68) and the read-out of what a rough
  could not reach with each smaller bit's share in *Add rest rough*
  (`rest-rough.md`, capabilities 244–247, acceptance 271–275, slice 69;
  the `rest_rough_slots` hint is retired) are merged at `22ecfdfe`.
  Gate on the merged tree: 5,480 passed, 0 failed, 59 ignored; fmt,
  clippy, check-headers, mdbook and cargo doc clean. Open: a rest rough
  on a dense map with Leave across 0 is refused by the export safety
  pass; a mesh of separate blocks reads "Nothing left unreached" though
  the slots between the blocks are out of reach; `CHANGELOG.md` still
  names `rest_rough_slots` (release cleanup); neither feature is
  checked by eye, and no book pictures were taken.

- **2026-12-13, rest rough at Leave across 0 and the tab export check.**
  The export pass refused a good rest rough at Leave across 0: S37 held
  a move to the first grown center area holding its start; it now joins
  the areas that overlap (`06f2ea2b`; no tolerance loosened). S39
  (public rule 28, capability 276, acceptance 277–279, slice 70): no
  cut of any operation may enter a tab below its top; merged at
  `27f27cd`. A drawn shape's two-sided tabs now follow
  node edits. Gate on the merged tree: 5,490 passed, 1 failed, 59
  ignored; the failure was
  `surface_ops::a_surface_rough_shows_its_settings_by_choice` exceeding
  `max_steps` while the unreached-area read-out repainted (1 run in 4);
  it now waits fixed frames and passed 6 runs of the file. Open: rest
  roughs are slow on the dense map (check about 6 min in debug); a
  Profile on a model's outline does not rise over model tabs and S39
  does not check it (open question 20); a replaced shape's two-sided
  tabs are neither moved nor removed; separate blocks under *To the
  model's edge* read "Nothing left unreached".

- **2026-12-13, rest roughs on dense maps, and a rough that cuts
  nothing.** A rest rough's in-air test measured every ring against
  every leftover piece segment by segment, and the export pass found
  each move's area again from scratch; both are pruned by bounds, with
  the same answers (`dc_geometry::distance_at_least_mm`, a property
  test against `distance_mm`). On the maintainer's traced map with two
  rest roughs, `check` took 384 s and now 98 s in a debug build (416 s
  and 79 s with both sides), with the same report; on the dense shore at
  Leave 0, a 1 mm rest builds in 3 s, not 43 s. No program or golden
  changed. Leave 0 gives about five times the moves because the rest's
  own Leave across of 0 makes a smaller effective cutter, which fits
  more of what the rough left (its share 32 % against 22 %); no
  leftover piece under 0.1 mm² was being cut. Capability 283,
  acceptance 284, slice 72: the read-out of a rough that cuts nothing
  says "This rough cuts nothing", and under *To the model's edge*
  suggests *Around the model*. Gate: 5,496 passed, 0 failed, 59
  ignored. Open: the share reads only the first rough's levels at or
  above the rest's floor, so a rest whose Leave down is above its
  rough's is underestimated (*Add rest rough* copies the leaves); the
  export pass still works out each rest rough's centers again (about
  10 s a rest on the traced map).

- **2026-12-13, model tabs under S39 and the renumbering.** S39 (public
  rule 28) now also refuses any non-surface cut into a model's tab
  (`CutIntoModelTab`; capability 280, acceptance 281–282, slice 71 in
  `twins-and-through.md`; open question 20 taken, for the maintainer's
  review). The Profile generator does not rise over model tabs. A
  replaced shape's two-sided tabs move to its successor or are removed.
  Both agents took 280/281/71, so the cuts-nothing read-out is now
  capability 283, acceptance 284, slice 72.
  Gate on the merged tree (`ea1292b`): 5,502 passed, 0 failed, 59
  ignored; fmt, clippy, check-headers, mdbook and cargo doc clean.
