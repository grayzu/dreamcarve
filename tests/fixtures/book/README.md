<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Book fixtures

The model files phase 7's quick starts start from. Every file here is
DreamCarve's own work, under the Apache License, Version 2.0, like the
rest of the repository: each model file is built from arithmetic
alone by `crates/dc-job/tests/book_fixtures.rs` (and `spoon.dcv`, a
project, by DreamCarve's own commands; see the table), which holds the committed copy
to what it builds. None is downloaded, and none comes from a modelling
program, a survey or a model library. Do not edit one by hand; change
its builder and run:

```sh
DC_BLESS=1 cargo test -p dc-job --test book_fixtures
```

| File | What it is | Chapter |
| --- | --- | --- |
| `relief.stl` | Binary STL, millimetres: the start screen's relief example (`tests/fixtures/relief.dcv`), a 60 mm square tile 8 mm thick at most, 2 432 triangles | Carve a relief |
| `lake.png` | 8-bit gray PNG, 120 × 90: a made-up depth chart, white land, darker for deeper water, an island right of the middle | Carve a lake from a picture |
| `tray-1.stl`, `tray-2.stl` | Binary STL, millimetres: a 60 × 40 × 12 mm tray with a 40 × 20 mm pocket 6 mm deep, and the same with the pocket 9 mm deep, standing in for two exports of one design | Design in a 3D modeller |
| `spoon.stl` | Binary STL, millimetres: DreamCarve's generated two-sided spoon (`dc_geometry::mesh::shapes::two_faced::two_sided_spoon`), 250 × 60 × 22 mm, a bowl and a handle curved on both faces, 4 288 triangles | Carve a spoon from both sides |
| `lens.stl` | Binary STL, millimetres: the generated lens of the carved-inlay tests (`dc_geometry::mesh::shapes::hemisphere(30.0, 48, 12)` scaled to 8 mm high), 60 × 60 × 8 mm, centred on (50, 50) mm | Inlay a star into a lens |
| `spoon.dcv` | The project the spoon quick start's command-line steps make from `spoon.stl`: the two-sided test part (Sides Two, turned over left to right, the spoon centred in 25 mm stock, four alignment holes and their Drill, a Surface Rough and a Parallel Surface Finish *To the model's edge* on each side with *Past the edge line* 2 mm, four model tabs). Written by those steps, not by `book_fixtures.rs`: `crates/dreamcarve/tests/quick_start.rs` (`spoon_quick_start_runs`) holds it to what the chapter makes; if the chapter changes on purpose, copy the project that test writes over it | Carve a spoon from both sides |

The PNG is held to what it reads as, not to its bytes, which depend on
the encoder's version.
