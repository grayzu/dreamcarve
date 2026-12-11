# Carve a relief

This chapter takes a 3D model, an STL file, to the programs that carve
it: a **Surface Rough** clears most of the wood with an end mill, a
**Surface Finish** follows the model's surface with a ball nose, and a
Profile cuts the part out, held by tabs. On the way you look at the cut
in the Simulate step and check it for gouges and uncut material.

It uses a small relief, `relief.stl`: a 60 mm square tile with a
pillowed top and a pattern of rounded rises, 8 mm thick at most. It is
DreamCarve's own model, the one the app's start screen opens as its
**Relief** example. Once it works, do the same with your own model:
[Models](../user-guide/models.md) says what a model can be and how to
place one, and [Surface Rough](../user-guide/surface-rough.md) and
[Surface Finish](../user-guide/surface-finish.md) what every setting
does.

You use two bits, as examples: a 1/4 in (6.35 mm) end mill and a 1/8 in
(3.175 mm) ball nose. Use your own; the chapter says what to change.

Every command here is run by DreamCarve's test suite exactly as
written, and the lines marked below are compared with what it prints,
so if it does not work for you, that is a bug.

## What you need

- DreamCarve installed and on your `PATH`. See
  [Installing](installing.md).
- A text editor.
- The model,
  [`relief.stl`](https://raw.githubusercontent.com/grayzu/dreamcarve/main/tests/fixtures/book/relief.stl).
  It is also in the repository at `tests/fixtures/book/relief.stl`.
- For the cut: a board of an even-grained hardwood such as maple,
  cherry or walnut, or MDF, at least 80 × 80 mm and 8 mm thick or more;
  the two bits; and a router controlled by grblHAL.

## 1. Put the model in a folder

Make an empty folder and put `relief.stl` in it:

```sh
mkdir relief
cd relief
```

Run every command below from that folder.

## 2. Create the project

An STL file holds triangles and nothing else: it does not say whether
its numbers are millimetres, inches or something else. DreamCarve does not guess a size,
so a first try is refused:

<!-- doc-test: run, exit 2 -->
```sh
dreamcarve init relief.stl
```

<!-- doc-test: prints -->
```text
error: relief.stl does not say what its units are, and DreamCarve does not guess a size: pass `--units` with `mm`, `cm`, `m`, `inch` or `ft`
```

This model was made in millimetres. Say so:

<!-- doc-test: run -->
```sh
dreamcarve init relief.stl --units mm
```

<!-- doc-test: prints -->
```text
Wrote relief.dcv: stock 80.00 × 80.00 × 8.00 mm, post-processor grblhal, 1 model(s) from relief.stl.
Added model m1 `relief` to relief.dcv: mesh, 60.000 × 60.000 × 8.000 mm, top 0.000 mm below the stock top, from relief.stl.
Next: add a tool and the operations that cut the model, then run `dreamcarve check relief.dcv`.
```

`init` sized the stock round the model with a 10 mm margin, and made it
as thick as the model is tall. The model's highest point is at the stock
top and its bottom at the stock bottom. The project keeps its own copy of
the model, so `relief.dcv` is all you need to cut it; it also remembers
where the file is, so a changed file can be taken again later
([Linked models](../user-guide/linked-models.md)).

If your board is thicker than 8 mm, set `"thickness_mm"` in
`relief.dcv` to your measurement and then put the model's top back at
the stock top with `dreamcarve model set relief.dcv relief --top 0`.

<!-- doc-test: run -->
```sh
dreamcarve model list relief.dcv
```

<!-- doc-test: prints -->
```text
ID  NAME    KIND  SIZE_MM              TOP_MM  SOURCE      STATE
m1  relief  mesh  60.000x60.000x8.000  0.000   relief.stl  same
```

`same` says the file still holds what the model was made from.

## 3. Add the tools

Save this as `my-tools.json` in the folder:

<!-- doc-test: write my-tools.json -->
```json
{
  "version": 3,
  "tools": [
    {
      "id": "lt1",
      "source": null,
      "tool": {
        "id": "lt1",
        "name": "1/4 end mill",
        "vendor": null,
        "product_id": null,
        "number": 1,
        "cutter": "end_mill",
        "diameter_mm": 6.35,
        "flutes": 2,
        "feed_mm_min": 1500.0,
        "plunge_mm_min": 500.0,
        "rpm": 18000,
        "step_down_mm": 2.0,
        "step_over_fraction": 0.4
      }
    },
    {
      "id": "lt2",
      "source": null,
      "tool": {
        "id": "lt2",
        "name": "1/8 ball nose",
        "vendor": null,
        "product_id": null,
        "number": 2,
        "cutter": "ball_nose",
        "diameter_mm": 3.175,
        "flutes": 2,
        "feed_mm_min": 1000.0,
        "plunge_mm_min": 300.0,
        "rpm": 18000,
        "step_down_mm": 1.5,
        "step_over_fraction": 0.1
      }
    }
  ]
}
```

The feeds, plunge rates and spindle speeds are example values for these
bits in hardwood, not defaults: use your bits' own. DreamCarve never
makes one up, and export refuses a tool without them.

<!-- doc-test: run -->
```sh
dreamcarve tools import my-tools.json
dreamcarve tools add relief.dcv lt1
dreamcarve tools add relief.dcv lt2
```

```text
`1/4 end mill`: imported (lt1)
`1/8 ball nose`: imported (lt2)
2 imported, 0 already present, 0 replaced; library: /Users/you/Library/Application Support/dreamcarve/tools.json
Added `1/4 end mill` (lt1) to relief.dcv as tool t1.
Added `1/8 ball nose` (lt2) to relief.dcv as tool t2.
```

## 4. Add the operations

In `relief.dcv`, replace the line `"operations": [],` with this, and
save:

<!-- doc-test: paste relief.dcv operations -->
```json
"operations": [
  {
    "kind": "surface_rough",
    "id": "op1",
    "name": "Rough",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t1",
    "step_down_mm": null,
    "step_over_fraction": null,
    "clearance": "offset",
    "direction": "conventional",
    "order": "by_area",
    "leave_radial_mm": 0.3,
    "leave_axial_mm": 0.3,
    "entry": "plunge",
    "boundary": "to_model_edge",
    "safe_z_mm": 15.0
  },
  {
    "kind": "surface_finish",
    "id": "op2",
    "name": "Finish",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t2",
    "strategy": "parallel",
    "scallop_height_mm": 0.02,
    "step_over_fraction": null,
    "step_down_mm": null,
    "angle_deg": 0.0,
    "direction": "both_ways",
    "leave_mm": 0.0,
    "slope_min_deg": null,
    "slope_max_deg": null,
    "adaptive": true,
    "cleanup": null,
    "boundary": "to_model_edge",
    "safe_z_mm": 15.0
  },
  {
    "kind": "profile",
    "id": "op3",
    "name": "Cut out",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t1",
    "side": "outside",
    "depth_mm": 8.0,
    "step_down_mm": null,
    "depth_passes": "even",
    "direction": "climb",
    "alternate_direction": false,
    "through_cut_allowance_mm": 0.2,
    "safe_z_mm": 15.0,
    "tabs": {
      "placement": { "kind": "count", "count": 4 },
      "width_mm": 8.0,
      "height_mm": 3.0,
      "shape": "rect",
      "on_holes": false,
      "avoid_corners": true
    },
    "machining_order": "full_depth_first",
    "entry": { "ramp": { "angle_deg": 15.0 } },
    "lead": { "radius_mm": 3.0, "sweep_deg": 90.0, "lead_out": true, "overcut_mm": 1.0 },
    "corner_relief": "none",
    "last_pass": null,
    "start": "auto"
  }
],
```

| Operation | What it does |
| --- | --- |
| `op1` Surface Rough "Rough" | Clears the stock above the model in levels 2 mm apart (the end mill's `step_down_mm`), each level cleared as a Pocket clears its floor, and adds a level at every flat wide enough for the bit. It leaves a skin of 0.3 mm on the model's sides (`leave_radial_mm`) and above it (`leave_axial_mm`) for the finish. *To the model's edge* (`"boundary": "to_model_edge"`, the default in the app) clears the model's outline and a ring round it one pass wide, the ring no lower than the tile's rim: the top of its upright edge, 2 mm above the stock's bottom. So the rough goes 4 mm deep at most and cuts nothing through. See [Surface Rough](../user-guide/surface-rough.md). |
| `op2` Surface Finish "Finish" | Follows the surface with the ball nose in straight passes along X (`angle_deg` 0), there and back (`both_ways`). `scallop_height_mm` 0.02 spaces the passes so the ridge left between two of them is 0.02 mm high: about 0.50 mm apart with this ball. The bit touches the surface and never enters it. See [Surface Finish](../user-guide/surface-finish.md). |
| `op3` Profile "Cut out" | Cuts round the model's outline, outside it, through the board and 0.2 mm into the spoilboard, held by four tabs 3 mm high. A Profile cuts round a model's outline as it cuts round a shape. See [Profile operation](../user-guide/profile.md) and [Tabs](../user-guide/tabs.md). |

The order matters: the rough, then the finish, then the cut-out, while
the part is still held by the whole board. Neither surface operation
cuts the tile out: with the boundary *To the model's edge* they shape
the tile and stop, outside its outline, at the height of its rim, so
the board holds the tile all round until the Profile cuts it out on its
tabs. (The other boundary round a model, *Around the model, down to its
base*, cuts that ring to the model's bottom: here, through the board.) If your end mill is not
1/4 in, change `diameter_mm` in the tools; if your finishing bit is a
1/16 in ball nose, the same scallop height gives passes closer together
and a longer program.

Place the cut-out's four tabs on the outline:

<!-- doc-test: run -->
```sh
dreamcarve tabs place relief.dcv op3
```

```text
Placed `tab1` on `relief` (instance `i1`, profile 0) 207.506 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
Placed `tab2` on `relief` (instance `i1`, profile 0) 147.506 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
Placed `tab3` on `relief` (instance `i1`, profile 0) 87.506 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
Placed `tab4` on `relief` (instance `i1`, profile 0) 27.506 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
4 tab(s) placed; relief.dcv saved with 4 tab(s).
```

## 5. Check the project

<!-- doc-test: run -->
```sh
dreamcarve check relief.dcv
```

```text
warning: tool_change_avoidable: tool `t1` (`1/4 end mill`) is used by operations `op1`, `op3`, which do not run one after another, so it is fitted more than once; put those operations next to each other to save a tool change (operations always run in the order listed)
Program 1 (T1):
  Extents (machine coordinates, mm, tool centre): X 6.505..73.495, Y 6.505..73.495, Z -4.000..15.000
    The cutter's edge reaches X 3.330..76.670, Y 3.330..76.670; keep clamps outside that.
  Estimated time: 1 min 52 s (cutting 1 min 49 s, dwells 3 s); 906 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Program 2 (T2):
  Extents (machine coordinates, mm, tool centre): X 8.413..71.587, Y 8.664..71.463, Z -6.000..15.000
    The cutter's edge reaches X 6.825..73.175, Y 7.076..73.050; keep clamps outside that.
  Estimated time: 8 min 31 s (cutting 8 min 28 s, dwells 3 s); 106 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Program 3 (T1):
  Extents (machine coordinates, mm, tool centre): X 3.825..73.175, Y 6.825..73.175, Z -8.200..15.000
    The cutter's edge reaches X 0.650..76.350, Y 3.650..76.350; keep clamps outside that.
  Estimated time: 53 s (cutting 50 s, dwells 3 s); 169 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Estimated total time: 11 min 16 s (cutting 11 min 7 s, dwells 9 s); 1.2 m of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
relief.dcv: 0 error(s), 1 warning(s)
```

No errors. The warning is right: the end mill is fitted twice, once for
the rough and again for the cut-out. Here that is on purpose, since the
finish must come between them.

The finish is most of the job, eight and a half minutes of an eleven-minute
cut on a 60 mm tile. A surface finish is a long program, and a larger
relief or a finer scallop height makes it longer: read the estimate
before you export.

## 6. Simulate, and look for gouges

<!-- doc-test: run -->
```sh
dreamcarve simulate relief.dcv
```

```text
Simulated the stock, 80.000 mm × 80.000 mm × 8.000 mm, as 1024 × 1024 cells of 0.078 mm.
3 operations in 3 tool runs, 11 min 7 s of moves.
Deepest cut: 8.000 mm by `Cut out` (op3).
Cut through: 1444.6 mm² by `Cut out` (op3).
Removed: 27.31 cm³.
Uncut material, more than 0.300 mm above what the shapes ask for:
  `Finish` (op2): 4 places, 19.6 mm², up to 0.901 mm
A place narrower than about two cells (0.156 mm) is not found.
No gouges: nowhere is the stock more than 0.100 mm below what must stay.
```

Two lines matter most for a model:

- **No gouges.** Nowhere did any operation cut more than 0.1 mm below
  the model's surface. A gouge is a cut into what was meant to stay;
  `simulate` lists each by the operation that made it, and the app tints
  it red. It is not a warning and does not stop export: it is for you
  to read.
- **Uncut material** compares the finished stock with the model, since
  a Surface Finish asks for the model's surface. The four places are at
  the four tabs: wherever the ball nose could touch a tab, the finish
  stays above the tab's top, 3 mm above the stock bottom, so the tile's
  edge beside each tab is left up to 0.9 mm proud. Sand those away when
  you cut the tabs.

## 7. Export

<!-- doc-test: run -->
```sh
dreamcarve export relief.dcv
```

```text
warning: tool_change_avoidable: tool `t1` (`1/4 end mill`) is used by operations `op1`, `op3`, which do not run one after another, so it is fitted more than once; put those operations next to each other to save a tool change (operations always run in the order listed)
Wrote 3 programs; run them in this order:
  1. relief-1-T1.nc  Before you start: fit T1 1/4 end mill and set work zero (X, Y and Z) with it.
  2. relief-2-T2.nc  Before you start: fit T2 1/8 ball nose and set Z zero with it. Keep X and Y zero.
  3. relief-3-T1.nc  Before you start: fit T1 1/4 end mill and set Z zero with it. Keep X and Y zero.
This program does not change the tool length offset (G43.1). If your sender sets one, set it before you set Z zero.
If you used G51 on this controller, soft-reset it and check that $G shows G50 before you start: grblHAL's G50 does not clear a scale that leaves X at 1, such as G51 Z-1.
Post-processor grblhal.
  op1 `Rough`: tool `t1` (1/4 end mill), 1 target(s), cut 4.000 mm deep at most
  op2 `Finish`: tool `t2` (1/8 ball nose), 1 target(s), cut 6.000 mm deep at most
  op3 `Cut out`: tool `t1` (1/4 end mill), 1 target(s), 8.200 mm deep
relief-1-T1.nc (2289 lines):
  Extents (machine coordinates, mm, tool centre): X 6.505..73.495, Y 6.505..73.495, Z -4.000..15.000
    The cutter's edge reaches X 3.330..76.670, Y 3.330..76.670; keep clamps outside that.
  Estimated time: 1 min 52 s (cutting 1 min 49 s, dwells 3 s); 906 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
relief-2-T2.nc (9930 lines):
  Extents (machine coordinates, mm, tool centre): X 8.413..71.587, Y 8.664..71.463, Z -6.000..15.000
    The cutter's edge reaches X 6.825..73.175, Y 7.076..73.050; keep clamps outside that.
  Estimated time: 8 min 31 s (cutting 8 min 28 s, dwells 3 s); 106 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
relief-3-T1.nc (121 lines):
  Extents (machine coordinates, mm, tool centre): X 3.825..73.175, Y 6.825..73.175, Z -8.200..15.000
    The cutter's edge reaches X 0.650..76.350, Y 3.650..76.350; keep clamps outside that.
  Estimated time: 53 s (cutting 50 s, dwells 3 s); 169 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Estimated total time: 11 min 16 s (cutting 11 min 7 s, dwells 9 s); 1.2 m of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
```

The finish's program starts like this:

<!-- doc-test: excerpt relief-2-T2.nc -->
```text
( Project: relief )
( Generated by DreamCarve on 2026-12-06 )
G90
G17
G94
G80
G40
G50
G21
G54
( Operation 1: Finish )
( Tool 2: 1/8 ball nose )
G0 Z15.000
M3 S18000
G4 P3.000
X9.145 Y8.664
G1 Z-6.000 F300.000
X11.354 F1000.000
X11.653
X12.155
```

The ball nose comes down at the plunge rate beside the tile, to the
height of the tile's rim and no lower (`Z-6.000`, 2 mm above the
stock's bottom), then runs along the surface at the feed rate, rising
and falling with it. A move
that goes down is slowed, so the bit never descends faster than the
plunge rate (later in the program you will see feeds such as `F494.682`),
and a finish is straight lines only:
no arcs are fitted to a surface pass. Before writing, `export` checked
every line against the model again: the bit never goes below the stock
bottom or the operation's floor, never into the model, and never into
anything it must keep (see [Safety](../user-guide/safety.md), rule 17).

## 8. Cut

1. Clamp the board outside the extents `export` printed: the end mill's
   edge reaches 0.65 to 76.35 mm in X and 3.65 to 76.35 mm in Y. A
   finish cuts the whole top of the part, so nothing can hold it from
   above: screws through the waste, or double-sided tape under it.
2. Fit the end mill and set work zero with it: X and Y at the
   front-left corner of the stock, Z on the top of the board.
3. Air cut first, with Z zero 20 mm above the board.
4. Run `relief-1-T1.nc`, then fit the ball nose, set Z zero with it on
   the board's top (where the rough has not cut: the corners of the
   stock), and run `relief-2-T2.nc`. Stay with the machine: it is a long
   program.
5. Fit the end mill again, set Z zero, and run `relief-3-T1.nc`.
6. Cut the tabs, sand the four places beside them, and the tile is
   done.

## 9. Steep sides with a Waterline

The Parallel finish runs along X, its passes 0.5 mm apart seen from
above. On the tile's top that is 0.5 mm across the surface too, but on
the steep parts, the tile's rounded edge most of all, the passes are
further apart across the surface, and the ridges between them are
higher. A **Waterline** finish cuts level rings round each rise
instead, which lie close together where the surface is steep. Here the
finish is split in two by slope: a Waterline for everything 45° and
steeper, and the same Parallel for everything up to 45°. This step is
optional; the tile above is already finished.

Paste these operations over the ones in `relief.dcv`, as in step 4:

<!-- doc-test: paste relief.dcv operations -->
```json
"operations": [
  {
    "kind": "surface_rough",
    "id": "op1",
    "name": "Rough",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t1",
    "step_down_mm": null,
    "step_over_fraction": null,
    "clearance": "offset",
    "direction": "conventional",
    "order": "by_area",
    "leave_radial_mm": 0.3,
    "leave_axial_mm": 0.3,
    "entry": "plunge",
    "boundary": "to_model_edge",
    "safe_z_mm": 15.0
  },
  {
    "kind": "surface_finish",
    "id": "op2",
    "name": "Steep sides",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t2",
    "strategy": "waterline",
    "scallop_height_mm": 0.02,
    "step_over_fraction": null,
    "step_down_mm": null,
    "angle_deg": 0.0,
    "direction": "climb",
    "leave_mm": 0.0,
    "slope_min_deg": 45.0,
    "slope_max_deg": 90.0,
    "adaptive": true,
    "cleanup": null,
    "boundary": "to_model_edge",
    "safe_z_mm": 15.0
  },
  {
    "kind": "surface_finish",
    "id": "op3",
    "name": "Top",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t2",
    "strategy": "parallel",
    "scallop_height_mm": 0.02,
    "step_over_fraction": null,
    "step_down_mm": null,
    "angle_deg": 0.0,
    "direction": "both_ways",
    "leave_mm": 0.0,
    "slope_min_deg": 0.0,
    "slope_max_deg": 45.0,
    "adaptive": true,
    "cleanup": null,
    "boundary": "to_model_edge",
    "safe_z_mm": 15.0
  },
  {
    "kind": "profile",
    "id": "op4",
    "name": "Cut out",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t1",
    "side": "outside",
    "depth_mm": 8.0,
    "step_down_mm": null,
    "depth_passes": "even",
    "direction": "climb",
    "alternate_direction": false,
    "through_cut_allowance_mm": 0.2,
    "safe_z_mm": 15.0,
    "tabs": {
      "placement": { "kind": "count", "count": 4 },
      "width_mm": 8.0,
      "height_mm": 3.0,
      "shape": "rect",
      "on_holes": false,
      "avoid_corners": true
    },
    "machining_order": "full_depth_first",
    "entry": { "ramp": { "angle_deg": 15.0 } },
    "lead": { "radius_mm": 3.0, "sweep_deg": 90.0, "lead_out": true, "overcut_mm": 1.0 },
    "corner_relief": "none",
    "last_pass": null,
    "start": "auto"
  }
],
```

| Operation | What changed |
| --- | --- |
| `op2` "Steep sides" | `"strategy": "waterline"`, `slope_min_deg` 45 and `slope_max_deg` 90: rings only where the surface is 45° or steeper. A ring goes one way round, so `direction` is `"climb"`: a Waterline has no Both ways. With a ball nose, the scallop height sets the height between rings as well as the spacing of the rings `adaptive` adds. |
| `op3` "Top" | The Parallel of step 4, with `slope_min_deg` 0 and `slope_max_deg` 45: only where the surface is 45° or shallower. |
| `op4` "Cut out" | The Profile of step 4, renumbered. |

The two ranges meet at 45°: each patch of the surface is given to one
finish or the other, so nothing is left between them and nothing is
cut twice. In the app, the Waterline's editor shows its own rows. With a
ball nose and a scallop height it is the scallop height that sets the
step-down, so Step-down cannot be typed in and reads *scallop's:
0.3552 mm* in grey, the step-down the rings are cut at.

![The Surface Finish's editor on "Steep sides": Waterline chosen, Step-down showing scallop's: 0.3552 mm, Scallop height 0.02 mm, Direction Climb, Adaptive on, Slope from 45 and Slope to 90; beside it the toolpaths, the Waterline's rings in red round the tile's edge and the Parallel's passes in green over its top](figures/app/relief-05-steep-sides.png)

Pasting the operations dropped the cut-out's tabs; place
them again:

<!-- doc-test: run -->
```sh
dreamcarve tabs place relief.dcv op4
```

Check it:

<!-- doc-test: run -->
```sh
dreamcarve check relief.dcv
```

<!-- doc-test: prints -->
```text
warning: tool_change_avoidable: tool `t1` (`1/4 end mill`) is used by operations `op1`, `op4`, which do not run one after another, so it is fitted more than once; put those operations next to each other to save a tool change (operations always run in the order listed)
Program 1 (T1):
  Extents (machine coordinates, mm, tool centre): X 6.505..73.495, Y 6.505..73.495, Z -4.000..15.000
    The cutter's edge reaches X 3.330..76.670, Y 3.330..76.670; keep clamps outside that.
  Estimated time: 1 min 52 s (cutting 1 min 49 s, dwells 3 s); 906 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Program 2 (T2):
  Extents (machine coordinates, mm, tool centre): X 8.413..71.587, Y 8.611..71.463, Z -6.000..15.000
    The cutter's edge reaches X 6.825..73.175, Y 7.024..73.050; keep clamps outside that.
  Estimated time: 14 min 39 s (cutting 14 min 36 s, dwells 3 s); 3.6 m of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Program 3 (T1):
  Extents (machine coordinates, mm, tool centre): X 3.825..73.175, Y 6.825..73.175, Z -8.200..15.000
    The cutter's edge reaches X 0.650..76.350, Y 3.650..76.350; keep clamps outside that.
  Estimated time: 53 s (cutting 50 s, dwells 3 s); 169 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Estimated total time: 17 min 24 s (cutting 17 min 15 s, dwells 9 s); 4.7 m of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
relief.dcv: 0 error(s), 1 warning(s)
```

Both finishes use the ball nose, so they are one program, the second.
It is longer: about fifteen minutes, against eight and a half for the one
Parallel. Some of that is the rings, and much of it is the air between
them: the steep parts of this tile are many small patches, and each
piece of a ring or a pass is entered by lifting to safe Z and plunging
again at the plunge rate. A model with tall, continuous sides, a bowl
or a figure, spends far less of its time in the air.

<!-- doc-test: run -->
```sh
dreamcarve simulate relief.dcv
```

<!-- doc-test: prints -->
```text
Simulated the stock, 80.000 mm × 80.000 mm × 8.000 mm, as 1024 × 1024 cells of 0.078 mm.
4 operations in 4 tool runs, 17 min 15 s of moves.
Deepest cut: 8.000 mm by `Cut out` (op4).
Cut through: 1444.6 mm² by `Cut out` (op4).
Removed: 27.31 cm³.
Uncut material, more than 0.300 mm above what the shapes ask for:
  `Steep sides` (op2): 2 places, 9.0 mm², up to 0.869 mm
  `Top` (op3): 2 places, 10.4 mm², up to 0.911 mm
A place narrower than about two cells (0.156 mm) is not found.
No gouges: nowhere is the stock more than 0.100 mm below what must stay.
```

Still no gouges. The uncut places are the same four beside the tabs,
now shared between the two finishes.

![The relief carved in the Simulate step with the two finishes, "Steep sides" and "Top", and the cut-out; under Result, No gouges](figures/app/relief-06-steep-and-top.png)

Export and cut as in steps 7 and 8; the ball nose's program now holds
both finishes, "Steep sides" first:

<!-- doc-test: run -->
```sh
dreamcarve export relief.dcv
```

<!-- doc-test: contains relief-2-T2.nc -->
```text
( Operation 1: Steep sides )
( Tool 2: 1/8 ball nose )
```

[Surface Finish](../user-guide/surface-finish.md#the-slope-range) says
more about slope ranges, and what each Waterline setting does. A
single [Constant scallop](../user-guide/surface-finish.md#constant-scallop)
finish is the other way to even the ridges: its passes are spaced along
the surface, so they lie as close across the steep edge as over the
top, at the cost of many more, shorter moves.

## In the app

Everything above can be done in the window, `dreamcarve-app`:

1. On the start screen, click **New from model…** and choose
   `relief.stl`. The model sheet shows the model turning, with a line of
   facts: *STL · 2 432 triangles · 1 body · 60 × 60 × 8, no units*.
   **Units** is outlined until you choose **Millimetres**; then
   **Create project**.

   ![The model sheet on relief.stl: the file's facts, the tile shaded in 3D, Units set to Millimetres, Up Z, and the Create project button](figures/app/relief-01-sheet.png)

2. On the Design step, click the model. Its Properties show its size
   with the lock, **Top**, the turns and how it stands. The Relief
   example on the start screen is this project with its cut-out
   already in it.

   ![The Design step with the relief selected: its shaded picture on the stock, and Properties with Size X, Y and Z, the lock, Top, Turn X and Turn Y, Units, Up and Source](figures/app/relief-02-properties.png)

3. On the Tools step, add a 1/4 in end mill and a 1/8 in ball nose from
   your library.
4. On the Operations step, **Add ▸ Surface Rough**, with the end mill.
   Once a Surface Finish follows it, the rough offers a skin of a fifth
   of the finish's ball radius (*Leave 0.3 mm*): take it. Then **Add ▸
   Surface Finish** with the ball nose, *Parallel*, and a **Scallop
   height** of 0.02; the spacing it comes to is shown under the field.
   Then a Profile round the model with four tabs, as for any shape.

   ![The Surface Finish's editor beside the relief's toolpaths: the tool 1/8 ball nose, Parallel chosen, Waterline and Constant scallop beside it, and the closed groups' summaries: Stock to leave 0 mm, Scallop 0.02 mm, angle 0°, both ways, Boundary To the model's edge, Safe Z 15 mm](figures/app/relief-03-finish.png)

5. On Simulate, watch it cut. Under **Result**, **Gouges** says *No
   gouges.*; tick **Uncut material** to see the places beside the tabs.
   **Layers ▸ Model** shows the model in place of the stock, to compare.

   ![The Simulate step with the relief carved: the tile standing in the frame the cut-out leaves, held by four tabs, its three operations and their times at the left, and under Result, Gouges, No gouges](figures/app/relief-04-simulate.png)

6. Export as for any project.

## Next steps

- **Your own model.** [Models](../user-guide/models.md): units and up,
  several bodies, size and depth, what a model cannot be.
- **A model you are still designing.** [Design in a 3D
  modeller](modeller.md) keeps the project in step with the file.
- **A finer finish, or a faster one.** [Surface
  Finish](../user-guide/surface-finish.md#scallop-height-and-stepover)
  has the table of scallop heights and spacings.
