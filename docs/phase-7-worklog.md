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

Decisions made while building are added here.

## Slices

| # | Slice | State |
| --- | --- | --- |
| 0 | The specs: `functional.md` (capabilities 128–154, acceptance 159–194, S23–S27), `design.md` (22 slices), the survey; `NOTES.md` folded in; the roadmap's phase 7 brought up to date | done |
| 1 | `dc-geometry`: meshes and height grids | |
| 2 | Format 33 | |
| 3 | STL and OBJ | |
| 4 | 3MF | |
| 5 | Heightmap pictures and the outline | |
| 6 | Placing, and `dreamcarve model add \| list \| set` | |
| 7 | The window, models | |
| 8 | The surface | |
| 9 | Pocket, a level at a time | |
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
