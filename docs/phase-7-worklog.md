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
- Slice 9, the Pocket split. **The flat-cutter test stays in
  `Setup::of`**, not in `generate_pocket` as the design had it:
  `generate_pocket` and V-Carve's clearing share it, and moving it
  would change the order errors are found in. The level code tests no
  cutter, which is all rough needs. It was built in its own worktree
  beside slice 1 and rebased onto it.
- **`Digest` lives in `dc-geometry`** and `dc-sim` exports the same
  type, so nothing above it changed.

## Where it stands

Baseline before the first slice, on macOS at `60026ff9`: 3,997 tests pass, 50 are
ignored and one fails, `dreamcarve`'s
`gui_equality::the_coaster_example_is_the_quick_starts_coaster`
(`tests/fixtures/coaster.dcv` is not the quick start's coaster), which
no slice of this phase has touched.
`cargo nextest` is not installed on this machine, so the gate's tests
ran as `cargo test --workspace --no-fail-fast`, which includes the doc
tests. After slice 1: 4,032 pass, with the same 50 ignored
and the same one failing. After slice 9: 4,034.

## Slices

| # | Slice | State |
| --- | --- | --- |
| 0 | The specs: `functional.md` (capabilities 128–154, acceptance 159–194, S23–S27), `design.md` (22 slices), the survey; `NOTES.md` folded in; the roadmap's phase 7 brought up to date | done |
| 1 | `dc-geometry`: meshes and height grids. `TriMesh`, `Box3`, `Affine3`, `HeightGrid` (conservative sampling, `mask`, `contours`), `Digest` moved from `dc-sim`, the six exact shapes behind `test-support` | done |
| 2 | Format 33 | |
| 3 | STL and OBJ | |
| 4 | 3MF | |
| 5 | Heightmap pictures and the outline | |
| 6 | Placing, and `dreamcarve model add \| list \| set` | |
| 7 | The window, models | |
| 8 | The surface | |
| 9 | Pocket, a level at a time. `pocket::level::{plan_level, cut_level}`; Pocket and V-Carve's clearing call them a pass at a time; the 29 golden cases unchanged | done |
| 10 | Surface Rough | |
| 11 | Surface Finish, Parallel | |
| 12 | The safety pass and export | |
| 13 | Update | |
| 14 | The window, links | |
| 15 | The slope range | |
| 16 | Waterline | |
| 17 | Constant scallop | |
| 18 | Cleanup, and the tapered ball nose's scallop rule | |
| 19 | Gouges | |
| 20 | The window, the check | |
| 21 | Size and speed | |
| 22 | The book and the exit | |
