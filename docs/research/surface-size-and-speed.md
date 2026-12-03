# Surface operations: size and speed (phase 7, slice 21)

Status: measurements, 2026-12-02. The decisions taken from them are in
`docs/specs/phase-7/design.md` ("Slices → 21", open question 3); the
spec is the authority.

## How it was measured

`crates/dc-job/tests/surface_bench.rs`, ignored tests that print a row
a case (`cargo test -p dc-job --test surface_bench -- --ignored
--nocapture`; `DC_BENCH=<part>/<strategy>` runs one case, and
`DC_BENCH_GENERATE_ONLY=1` leaves the export out). Each case ran in its
own process under `/usr/bin/time -l` on an Apple-silicon Mac, with
another agent building on the same machine (load 5 to 10): times are
good to about 10 %. *Generate* is `dc_job::generate_operation`, what
the app runs on an edit; *export* is `dc_job::build` for grblHAL, which
generates again and runs the safety pass. Bytes are the grblHAL
programs'. The "before" binary is the phase branch at `ab0c56d4` with
the same benchmark file.

The parts, made by the benchmark from arithmetic:

- **relief**: 150 × 100 mm, a 2 mm plate and 10 mm of relief (a pillow,
  five steep-sided bosses, a ripple), 480 000 triangles on top.
- **lake**: 200 × 150 mm heightmap, 800 × 600 pixels, 12 mm deep.
- **mushrooms**: 48 mushrooms of 24 000 triangles (1.15 million in all),
  each cap overhanging its stem: a rough's shadows and corner budget.
- **large** (acceptance 188): 4000 × 4000 pixels over 300 mm.

Tools are the book's: the 1/4 in end mill (rough, step-down 2 mm,
stepover 40 %, leave 0.3 mm) and the 1/8 in ball nose (finish, scallop
0.05 mm; Parallel both ways, the others Climb). *+cleanup* is Parallel
with the walls cleanup after the rough (the ball cannot cut floors).

## Results

Times in seconds. "Test" is the tests' build (`opt-level = 2`, which is
what the release build is close to); "dev" is a plain `cargo build`.

| Part / strategy | Generate before → after (test) | Export before → after (test) | Generate dev before → after | Moves before → after | Bytes before → after | Peak memory after |
| --- | --- | --- | --- | --- | --- | --- |
| relief rough | 0.26 → 0.24 | 0.68 → 0.56 | 2.3 → 0.32 | 15 719 | 358 909 | 451 MB |
| relief Parallel | 3.89 → 3.85 | 8.10 → 7.34 | 47.1 → 3.89 | 20 712 | 363 078 | 398 MB |
| relief Waterline | 3.54 → 3.50 | 6.29 → 6.20 | 65.5 → 3.54 | 48 449 | 994 057 | 420 MB |
| relief Constant scallop | 4.65 → 4.52 | 9.08 → 8.02 | 111 → 4.55 | 205 639 → 27 529 | 3 727 834 → 634 276 | 404 MB |
| relief +cleanup | 10.3 → 5.05 | 18.2 → 9.47 | → 5.25 | 23 684 | 771 707 | 942 MB |
| lake rough | 0.24 → 0.19 | 0.82 → 0.45 | 3.0 → 0.23 | 27 380 | 640 738 | 49 MB |
| lake Parallel | 18.5 → 8.03 | 23.1 → 14.9 | 172 → 8.10 | 20 315 | 333 911 | 138 MB |
| lake Waterline | 11.4 → 7.55 | 20.5 → 13.0 | → 7.72 | 55 490 | 1 165 303 | 171 MB |
| lake Constant scallop | 16.6 → 9.42 | 27.1 → 16.7 | → 9.74 | 384 961 → 33 705 | 8 073 087 → 800 608 | 159 MB |
| lake +cleanup | 14.1 → 8.86 | 26.1 → 18.4 | → 9.09 | 20 905 | 984 003 | 166 MB |
| mushrooms rough | 2.43 → 2.41 | 19.4 → 15.0 | 33.8 → 2.71 | 78 796 | 1 092 809 | 961 MB |
| mushrooms Parallel | 3.03 → 3.01 | 6.51 → 6.33 | 31.2 → 3.11 | 89 341 | 1 730 716 | 728 MB |
| mushrooms Waterline | 11.2 → 7.35 | 15.9 → 15.2 | → 7.65 | 427 587 | 8 014 208 | 1 013 MB |
| mushrooms Constant scallop | 4.75 → 4.57 | 9.82 → 9.28 | → 4.79 | 258 527 → 193 896 | 5 888 528 → 4 385 318 | 819 MB |
| mushrooms +cleanup | 71.8 → 6.05 | 94.2 → 18.8 | → 6.97 | 103 321 | refused (below) | 942 MB |
| large Parallel (acc. 188) | 38.5 → 28.2 | — | 632 → — | 63 730 | — | 327 MB |

The dev "before" figures were taken earlier in the day under heavier
load (up to 60): read them as an order of magnitude, ten to twenty-five
times the tests' build.

## Where the time went

From `sample` profiles of the tests' build:

- **A heightmap's fine cells** (`heights::Picture::highest_over`): 61 %
  of the lake's Parallel finish. Three to four heap allocations a cell,
  and a general sort of each edge's cuts.
- **The drop** (`refined::Descent::under`, `Tip::height_mm`): nearly all
  of a mesh finish, and the rest of a heightmap's; a tenth of it was the
  general sort of four cells.
- **`Region::contains_point`**: 90 % of the mushrooms' cleanup (the
  cleanup's `waterline::clipped` tests every point against a level with
  48 holes), and 70 % of the mushrooms' rough's export (the safety
  pass's `material::in_regions`). It measured every contour with an arc
  tangent a segment, wherever the point was.
- **Export is generate twice over**: `build` generates again and the
  safety pass holds every 0.03 mm of a finish to the same fine cells.
- **An unoptimised build** is 10 to 25 times slower; a heightmap's
  samples are read through `dc-project`, which was unoptimised too.
- Retracts: few. Lifts (rapid up, across, plunge) per program: relief
  Parallel 5, Constant scallop 4, Waterline 29; lake Parallel 2,
  Constant scallop 3; mushrooms Constant scallop 62. Passes are joined
  by links that stay down. The clusters of circles in the review
  pictures `h9` and `h10` were the preview's start marks, not plunges:
  a finish was read as level passes, so every step down a slope was a
  start (24 marks for one entry on the relief example's Parallel
  finish).

## What changed

Each with the same output: the committed surface programs
(`tests/expected/surface/`), every golden and S23 to S26 sweep are
byte-for-byte as before, and the benchmark's own programs were compared
with `cmp`, but for Constant scallop, whose change is meant.

1. `Region::contains_point` skips a contour whose bounds (arcs
   included, cached on the region) are more than `2 · EPS_MM` from the
   point: such a contour neither has the point on its boundary nor
   winds about it. Test: `leaving_out_contours_out_of_reach_changes_no_answer`
   (230 000 probes, near every vertex and every bound, against the old
   code). Cleanup 72 → 6 s, the mushrooms' rough export 19 → 15 s.
2. A heightmap's fine cell wholly on the footprint is not clipped (the
   clipping hands back its corners unchanged), its pixels are held in
   an array, an edge that crosses no pixel row or column is one piece
   without the cuts buffer, and the drop orders its four cells with an
   insertion sort (the order a stable sort gives). The lake's Parallel
   finish 18.5 → 8.0 s, acceptance 188 38.5 → 28.2 s; identical
   programs.
3. `[profile.dev.package.*] opt-level = 2` for `dc-geometry`, `dc-cam`,
   `dc-gcode`, `dc-sim`, `dc-project`, `dc-import` and
   `cavalier_contours`. A dev build of `dc-job`'s benchmark took 18 s.
   Tests and clippy are unaffected (the test profile is already
   `opt-level = 2`); CI's `cargo build -p dreamcarve` compiles those
   crates optimised.
4. Constant scallop cuts its field curves as chords within 0.002 mm in
   plan (`CURVE_TOLERANCE_MM`, Douglas–Peucker). A curve's points were
   its crossings with the field's cells, most in line, each a move;
   heights are then read over the chords as over any pass, so nothing
   rides under the surface. Moves −87 % (relief), −91 % (lake), −25 %
   (mushrooms, round curves). Tests: `a_curves_points_in_line_are_one_chord`,
   `a_domes_passes_are_chords_of_its_curves` (18 141 → 10 235 moves,
   held to the fine cells).
5. The preview reads a Surface Finish's start points as the places it
   comes down from a rapid (`a_surface_finish_has_a_start_point_per_entry_from_a_rapid`).

## Not changed, and why

- **Parallel's merge.** The suggestion was to merge a pass's points
  against the drop itself with a ride of 0.005 mm. Measured on the
  programs, at most 9 to 15 % of a Parallel finish's points lie within
  even 0.005 mm of the line through their neighbours (relief 9 %, lake
  14 %, the committed relief 15 %), and points 0.03 mm apart on steep
  slopes are 3 % of the relief's moves. The drop over every candidate
  step would cost about a finish's time again. Left as it is.
- **Waterline's rings** carry the same in-line points as Constant
  scallop had (36 % of the relief's points within 0.001 mm, 55 % within
  0.002 mm): the same chords in `waterline.rs` would shrink its
  programs, outside this slice's files.
- **Limits.** No test part reaches one: the relief's grid is 0.4
  million cells and the lake's 0.8 million against `MAX_SURFACE_CELLS`
  4 million; the mushrooms are 1.15 million triangles against
  `MAX_TRIANGLES` 2 million and no level of their rough is refused for
  its corners; acceptance 188 reads 6 million heights against 40
  million, and its grid is held to 4 million cells (0.153 mm where
  0.126 mm was asked, with the warning) in 327 MB. Since slice 10 the
  finish's accuracy comes from the fine cells, not from the grid, so a
  larger grid would cost memory and buy nothing on these parts.

## Found on the way

- The mushrooms' Parallel finish with the walls cleanup is refused at
  export: "emitted line 77734 takes operation `finish`'s cutter into
  material it must keep, at X 156.370 Y 80.025 Z 0.000", outside the
  operation's boundary. The safety pass catches it, so no program is
  written. Before and after this slice alike. Found and fixed after
  it (below): a Parallel link, not the cleanup's wall pass.
- The benchmark's mushroom field comes out two moves different in a
  plain build and in the tests' build (89 339 and 89 341 for Parallel),
  before and after this slice. Its own mesh is made in the unoptimised
  test crate with `f32` sine and cosine of one angle, which an
  optimised build may compute together. Confirmed and fixed after it
  (below): the engine was given two different meshes.

## After the slice

Three follow-ups, measured the same way (the tests' build, a load of 4
to 15; the "before" column is the phase branch with the benchmark's
parts already made the same in every build, item 2).

**1. The refused cleanup was a Parallel link.** The move at X 156.370
Y 80.025 is a link that stays down on the floor from the end of one
Parallel pass to the start of the next, 0.85 mm long. A link was tried
against the domain (with its 0.005 mm of slack) at every half cell,
0.099 mm on this part, nine points. The domain's edge there, the
mushrooms' outline grown by the radius and the cleanup's reach, has a
shallow inside corner a tenth of a millimetre wide (the outline's own
corners, from the caps' 160 sides in single precision, are kept sharp
by an outward offset), and the link crossed it 0.0063 mm outside,
between two of its points; the safety pass, which reads every
0.03 mm and allows 0.006 mm and the rounding, refused it. The cleanup
only made the domain wider, so that the passes ended on that edge.
The generator's test and the safety pass's now agree by construction:
`Surface::domain_holds_along` holds a straight move to the same
`domain_holds` the safety pass asks, all along and not at points (the
distance to the edge changes no faster than a point moves, so a
stretch is halved until its middle's distance settles it), and
`Cut::link` asks it. The smallest field found that is refused is ten
of the 48 mushrooms where they stand in the field (its first row and
two of its last column; `crates/dc-job/tests/surface_links.rs`).
mushrooms +cleanup now exports: generate 5.99 s, export 19.1 s,
103 256 moves, 3 056 827 bytes. On the parts as slice 21 made them,
Parallel alone keeps a few links fewer down (89 341 → 89 357 moves),
and +cleanup was 103 321 moves before it was refused, 103 345 after.

**2. The two builds were given different meshes.** In the tests'
build (`opt-level = 2`) the benchmark called `__sincosf_stret`, a sine
and cosine together, where the plain build calls `sinf` and `cosf`
apart; 158 numbers of each mushroom came out one unit of the last
place apart. Each is a value close to half-way between two `f32`s: the
cosine of 0.811578 rad (a cap ring) is 0.68835458093; the tests' build
gave 0.68835455179 (`0x3f303801`) and the plain build 0.68835461140
(`0x3f303802`); the cosine of 1.295907 rad (a segment), 0.27144040082,
came out 0.27144038677 and 0.27144041657. The engine's crates are
built at `opt-level = 2` in both profiles since slice 21, so it was the
input, not a decision of the engine, that differed. The parts are now
made from series of additions and multiplications
(`crates/dc-job/tests/parts/mod.rs`), and
`the_parts_are_the_same_on_every_build` holds the three parts to their
digests. The programs of mushrooms Parallel, mushrooms +cleanup,
relief Parallel and lake Parallel are byte for byte the same from a
plain build and from the tests'. Across platforms: the standard
library's sine, cosine, `hypot`, `atan2` and the rest are the
platform's and may differ in their last bit (the engine uses them in
about 60 files); the committed programs and goldens, compared byte for
byte on CI's three platforms, have not shown it, and the benchmark's
parts no longer depend on it. `mul_add` is a single rounding on every
platform.

**3. Waterline's rings as chords.** A ring's corners within 0.002 mm
in plan of the chord between the corners kept either side are left out
(`RING_CHORD_MM`, Constant scallop's `simplified`), its arcs flattened
to 0.003 mm instead of 0.005 mm so the two together stay within the
0.005 mm the stand-off allows. Heights are read over the chords as
before. Most of what is left is the 0.03 mm steps where a ring follows
a slope, not its corners.

| Part | Moves before → after | Bytes before → after | Generate (s) | Export (s) |
| --- | --- | --- | --- | --- |
| relief Waterline | 48 441 → 36 631 (−24 %) | 993 893 → 767 239 (−23 %) | 3.39 → 3.37 | 6.06 → 6.00 |
| lake Waterline | 55 490 → 46 070 (−17 %) | 1 165 303 → 984 890 (−15 %) | 7.50 → 7.47 | 12.8 → 12.7 |
| mushrooms Waterline | 427 333 → 328 906 (−23 %) | 8 011 595 → 6 430 916 (−20 %) | 7.32 → 7.06 | 15.0 → 14.2 |

The never-below sweeps, the safety pass's tests and acceptance 180's
rings on the cone (within 0.012 mm of their circle) pass unchanged;
`a_rings_corners_in_line_are_one_chord` holds a 1440-sided drum's ring
to 220 points (318 before). No committed Waterline program changed;
the relief quick start's simulated uncut place beside a tab is
0.911 mm where it was 0.900 mm.
