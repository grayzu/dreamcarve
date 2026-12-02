# Carve a lake from a picture

A grayscale picture can be a 3D model: each pixel's brightness is a
height. DreamCarve calls such a model a **heightmap**. This chapter
carves a lake bed from a depth chart, a picture that is white on the
shore and darker where the water is deeper, with a Surface Rough, a
Surface Finish and a cut-out.

It uses a small made-up chart, `lake.png`: 120 × 90 pixels of a lake
with an island right of the middle. DreamCarve's tests draw it from a
formula, so it is nobody's survey and every number below is one you can
check. A real chart works the same way; [what to check in a
real chart](#a-real-chart) is at the end.

You use the same two bits as in [Carve a relief](relief.md), as
examples: a 1/4 in (6.35 mm) end mill and a 1/8 in (3.175 mm) ball nose.

Every command here is run by DreamCarve's test suite exactly as
written, and the lines marked below are compared with what it prints.

## What you need

- DreamCarve installed and on your `PATH`. See
  [Installing](installing.md).
- A text editor.
- The picture,
  [`lake.png`](https://raw.githubusercontent.com/grayzu/dreamcarve/main/tests/fixtures/book/lake.png).
  It is also in the repository at `tests/fixtures/book/lake.png`.
- For the cut: a board at least 100 × 80 mm and 12 mm thick, the two
  bits, and a router controlled by grblHAL.

## 1. Put the picture in a folder

Make an empty folder and put `lake.png` in it:

```sh
mkdir lake
cd lake
```

Run every command below from that folder.

## 2. Create the project

A picture on its own is taken as a photo to V-carve
([Carving a photo](photo.md)). To take it as heights, say what its
brightness means: how far below the stock top its brightest pixel
(**White at**) and its darkest pixel (**Black at**) are.

<!-- doc-test: run -->
```sh
dreamcarve init lake.png --width 80 --white-at 0 --black-at 6 --smoothing 1
```

<!-- doc-test: prints -->
```text
Wrote lake.dcv: stock 100.00 × 80.00 × 6.00 mm, post-processor grblhal, 1 model(s) from lake.png.
Added model m1 `lake` to lake.dcv: heightmap, 80.000 × 60.000 × 6.000 mm, top 0.000 mm below the stock top, from lake.png.
Next: add a tool and the operations that cut the model, then run `dreamcarve check lake.dcv`.
```

- **`--width 80`**: the picture is 80 mm wide on the stock, and 60 mm
  high by its proportions. (`--height` as well would stretch it.)
- **`--white-at 0`**: the shore and the island's top, which are white,
  are at the stock top.
- **`--black-at 6`**: the deepest water, black, is 6 mm down. Grays are
  in between, in a straight line: a pixel halfway between black and
  white is 3 mm down. Either of the two may be the deeper, so a chart
  that draws deep water light needs no editing: give its White at the
  greater depth, or add `--invert`.
- **`--smoothing 1`**: blurs the picture by a radius of one pixel before
  it becomes heights, so the steps between the picture's 256 grays do
  not show as terraces. 0 to 50; 0 is none.

`--gamma` bends the line between black and white; leave it at 1 for a
chart, whose grays are measured depths.

The stock `init` made is the model's own size: 6 mm thick. Your board is
thicker. Open `lake.dcv` and set the stock's thickness to 12 mm:

<!-- doc-test: edit lake.dcv -->
```json
"thickness_mm": 12.0,
```

<!-- doc-test: run -->
```sh
dreamcarve model list lake.dcv
```

<!-- doc-test: prints -->
```text
ID  NAME  KIND       SIZE_MM              TOP_MM  SOURCE    STATE
m1  lake  heightmap  80.000x60.000x6.000  6.000   lake.png  same
```

A model is placed in height from the stock's bottom, so the lake now
sits 6 mm below the top of the thicker board (`TOP_MM`). Put its top
back at the stock top:

<!-- doc-test: run -->
```sh
dreamcarve model set lake.dcv lake --top 0
```

<!-- doc-test: prints -->
```text
Changed model m1 `lake` in lake.dcv: heightmap, 80.000 × 60.000 × 6.000 mm, top 0.000 mm below the stock top.
```

In the app you do not need this step: changing the stock's thickness on
the Stock step keeps each model's top where it is.

## 3. Add the tools and the operations

Save the `my-tools.json` of [Carve a relief](relief.md#3-add-the-tools)
in this folder too:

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

<!-- doc-test: run -->
```sh
dreamcarve tools import my-tools.json
dreamcarve tools add lake.dcv lt1
dreamcarve tools add lake.dcv lt2
```

If you did [Carve a relief](relief.md), the import says the two tools
are already present; that is fine.

In `lake.dcv`, replace the line `"operations": [],` with this, and save:

<!-- doc-test: paste lake.dcv operations -->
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
    "boundary": "around_model",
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
    "scallop_height_mm": 0.05,
    "step_over_fraction": null,
    "step_down_mm": null,
    "angle_deg": 0.0,
    "direction": "both_ways",
    "leave_mm": 0.0,
    "slope_min_deg": null,
    "slope_max_deg": null,
    "adaptive": true,
    "cleanup": null,
    "boundary": "around_model",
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
    "depth_mm": 12.0,
    "step_down_mm": null,
    "direction": "climb",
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

They are the relief's three operations with two changes: the finish's
scallop height is 0.05 mm, which spaces its passes about 0.79 mm apart
(a lake bed is gentle, and a coarser finish is quicker), and the
cut-out goes through the 12 mm board.

A heightmap's outline is its picture's rectangle, and outside it there
is no model. So *Around the model* cuts the margin round the picture
down to the model's bottom, 6 mm here, as it would beside a mesh's
walls. The cut-out runs through that margin, so nothing of it stays on
the part. To keep the board round the picture instead, give both
operations the Boundary *Inside shapes* with a rectangle drawn round the
picture ([Surface Rough](../user-guide/surface-rough.md#boundary)).

<!-- doc-test: run -->
```sh
dreamcarve tabs place lake.dcv op3
```

## 4. Check, simulate, export

<!-- doc-test: run -->
```sh
dreamcarve check lake.dcv
```

```text
warning: tool_change_avoidable: tool `t1` (`1/4 end mill`) is used by operations `op1`, `op3`, which do not run one after another, so it is fitted more than once; put those operations next to each other to save a tool change (operations always run in the order listed)
Program 1 (T1):
  Extents (machine coordinates, mm, tool centre): X 6.504..90.031, Y 6.504..70.031, Z -5.700..15.000
    The cutter's edge reaches X 3.329..93.206, Y 3.329..73.206; keep clamps outside that.
  Estimated time: 1 min 25 s (cutting 1 min 22 s, dwells 3 s); 359 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Program 2 (T2):
  Extents (machine coordinates, mm, tool centre): X 8.413..91.587, Y 8.808..71.263, Z -6.000..15.000
    The cutter's edge reaches X 6.825..93.175, Y 7.220..72.851; keep clamps outside that.
  Estimated time: 7 min 30 s (cutting 7 min 27 s, dwells 3 s); 50 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Program 3 (T1):
  Extents (machine coordinates, mm, tool centre): X 3.825..93.175, Y 6.825..73.175, Z -12.200..15.000
    The cutter's edge reaches X 0.650..96.350, Y 3.650..76.350; keep clamps outside that.
  Estimated time: 1 min 26 s (cutting 1 min 23 s, dwells 3 s); 281 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Estimated total time: 10 min 22 s (cutting 10 min 13 s, dwells 9 s); 690 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
lake.dcv: 0 error(s), 1 warning(s)
```

<!-- doc-test: run -->
```sh
dreamcarve simulate lake.dcv --quality draft
```

```text
Simulated the stock, 100.000 mm × 80.000 mm × 12.000 mm, as 512 × 410 cells of 0.195 mm.
3 operations in 3 tool runs, 10 min 13 s of moves.
Deepest cut: 12.000 mm by `Cut out` (op3).
Cut through: 1694.0 mm² by `Cut out` (op3).
Removed: 34.58 cm³.
No uncut material: nowhere is the stock more than 0.300 mm above what the shapes ask for.
No gouges: nowhere is the stock more than 0.100 mm below what must stay.
```

`--quality draft` divides the stock into fewer cells, so the check is
quicker and coarser. Nothing is left above the lake bed by more than
0.3 mm, and nothing is cut more than 0.1 mm into it.

<!-- doc-test: run -->
```sh
dreamcarve export lake.dcv
```

This writes `lake-1-T1.nc`, `lake-2-T2.nc` and `lake-3-T1.nc`, to run in
that order, changing bits between them as for the relief.

Cut it as [Carve a relief](relief.md#8-cut) says: clamps outside the
extents, an air cut first, Z zero set on the stock top with each bit.

## In the app

1. On the start screen, click **New from model…** and choose
   `lake.png`. (A picture dropped on the window, or added with **Add
   picture**, opens the picture sheet instead; its **Add as a model
   instead…** at the foot turns it into this sheet.)
2. Type **Width** 80, **White at** 0, **Black at** 6, and **Smoothing**
   1. The preview shows the lake as it will stand; **Create project**.

   ![The model sheet for a picture of heights: Width 80 mm with the link that keeps the proportions, White at 0, Black at 6, Invert, Curve 1 and Smoothing 1, and the lake bed shaded in 3D with its island](figures/app/lake-01-sheet.png)

3. On the Stock step set the thickness to 12 mm; the lake's top stays at
   the stock top. Then the tools and the three operations as in [Carve a
   relief](relief.md#in-the-app).
4. On Simulate the lake bed appears even before an operation exists:
   with none enabled, the Simulate step shows the model as it stands in
   the stock. The picture below is the rough and the finish alone, before
   the cut-out: you can see the margin round the picture cut down to the
   model's bottom.

   ![The Simulate step with the lake roughed and finished, before any cut-out: the basin and its island, the board round the picture standing at the stock top, and the margin round the picture cut down to the model's bottom; under Result, No gouges](figures/app/lake-02-simulate.png)

## A real chart

A chart from a survey or a data portal works the same way. Before you
carve one, check three things:

- **What black and white mean.** Most depth charts draw deep water dark,
  as this one does, but not all. Read the chart's legend, and set White
  at and Black at to match, or use **Invert**.
- **How deep it should be.** Black at is how deep the deepest point is
  carved, not how deep the lake is: a 40 m lake carved 6 mm deep is
  exaggerated or flattened to suit your board.
- **A 32-bit TIFF.** Elevation data often comes as a TIFF of 32-bit
  floating-point heights. DreamCarve reads it and spreads its least to
  its greatest value over black to white; the sheet's facts line shows
  that range (*values −14.2 to 0*), and the model's Properties show it
  again, so you can see what White at and Black at stand for. Cells
  marked as having no data are taken as the lowest. A float TIFF stored
  white-is-zero is refused.

A picture is read at up to 8192 pixels a side. A large one makes a long
finish: see [Surface Finish](../user-guide/surface-finish.md#long-programs).

## Next steps

- [Models](../user-guide/models.md#heightmaps) has every setting of a
  heightmap.
- [Surface Finish](../user-guide/surface-finish.md) explains the scallop
  height and how to choose a finishing bit.
