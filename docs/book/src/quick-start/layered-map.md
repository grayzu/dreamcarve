# Carve a layered map

A layered map is a drawing of stacked filled shapes, one a height: a
lake chart drawn ring by ring, or a mountain. DreamCarve reads such an
SVG as a **contour heightmap**, a model whose regions each stand at one
height, and a Surface Rough with an end mill cuts it to its terraces,
each floor flat at its height. This chapter carves a pond.

It uses a drawing DreamCarve's tests make, `pond.svg`: a page of
200 × 140 mm with five nested rings round a pond, drawn largest first,
and an island. It is nobody's survey, so every number below is one you
can check. Every command is run by DreamCarve's test suite exactly as
written, and the lines marked below are compared with what it prints.

## What you need

- DreamCarve installed and on your `PATH`. See
  [Installing](installing.md).
- A text editor.
- The drawing,
  [`pond-nested-mm.svg`](https://raw.githubusercontent.com/grayzu/dreamcarve/main/tests/fixtures/contour/pond-nested-mm.svg),
  saved as `pond.svg`. It is also in the repository at
  `tests/fixtures/contour/pond-nested-mm.svg`.
- For the cut: a board 200 × 140 mm and 12 mm thick, a 1/4 in
  (6.35 mm) end mill, and a router controlled by grblHAL.

## 1. Start an empty project

Make a folder, put `pond.svg` in it, and run every command from there.
`dreamcarve init` reads an SVG as a drawing, its shapes to cut in 2D,
so this project starts empty. Save this as `pond.dcv`: a board of
200 × 140 × 12 mm and nothing on it yet.

<!-- doc-test: write pond.dcv -->
```json
{
  "version": 34,
  "name": "pond",
  "display_units": "mm",
  "flatten_tolerance_mm": 0.01,
  "arc_fit_tolerance_mm": 0.01,
  "stock": {
    "width_mm": 200.0,
    "height_mm": 140.0,
    "thickness_mm": 12.0
  },
  "origin": {
    "xy": "bottom_left",
    "z": "stock_top"
  },
  "heights": {
    "clearance_mm": null,
    "tool_change_machine_z_mm": null,
    "park": null
  },
  "tools": [],
  "operations": [],
  "tabs": [],
  "groups": [],
  "instances": [],
  "bitmaps": [],
  "models": [],
  "post_processor": {
    "id": "grblhal",
    "definition_version": 4,
    "file_extension": "nc",
    "spindle_control": "automatic",
    "spindle_on_dwell_s": 3.0,
    "tool_change_mode": "separate_programs",
    "decimal_places": {
      "mm": 3,
      "inch": 4
    },
    "use_canned_cycles": false,
    "first_tool": "set_current",
    "tool_numbers": "in_cut_order",
    "max_tool_number": null
  },
  "definitions": {}
}
```

In the app you skip this: **New from model…** on the start screen makes
a project round the drawing ([In the app](#in-the-app)).

## 2. Add the map as a model

<!-- doc-test: run -->
```sh
dreamcarve model add pond.dcv pond.svg --invert --depth 7.5
```

<!-- doc-test: prints -->
```text
Added model m1 `pond` to pond.dcv: contour heightmap, 200.000 × 140.000 × 7.500 mm, top 0.000 mm below the stock top, from pond.svg.
```

- **`--depth 7.5`**: the levels are spaced evenly over 7.5 mm below the
  **Top**, the stock top unless `--top` says.
- **`--invert`**: *regions go down*. Each ring painted over another
  stands deeper, as a lake drawn as nested shapes should. Without it the
  rings go up, as a mountain; that is the default because a drawing
  read as paper cut-outs stands higher where more is laid on. In the
  app, the sheet's 3D preview shows which way it came out before you
  add it.

`model list` shows the regions, bottom of the stack first, and how far
below the stock top each stands:

<!-- doc-test: run -->
```sh
dreamcarve model list pond.dcv
```

<!-- doc-test: prints -->
```text
ID  NAME  KIND               SIZE_MM                TOP_MM  SOURCE    STATE
m1  pond  contour heightmap  200.000x140.000x7.500  0.000   pond.svg  same

Regions of m1 `pond` (by color, spaced evenly):
N     KEY      NAME               INCLUDE  BELOW_TOP_MM
1     #e8dcc0  #e8dcc0            yes      0.000
2     #b8d8e8  #b8d8e8            yes      1.500
3     #8cc0dc  #8cc0dc            yes      3.000
4     #5fa4cc  #5fa4cc            yes      4.500
5     #3a86b8  #3a86b8            yes      6.000
6     #1f5f8f  #1f5f8f            yes      7.500
rest  -        Rest of the stock  -        0.000
```

The drawing tells its regions apart by fill color. The first is the
page, the land round the pond, at the stock top; the deepest ring is
7.5 mm down.

## 3. Add the bit and a Surface Rough

Save the `my-tools.json` of [Carve a relief](relief.md#3-add-the-tools)
in this folder too, and add its end mill:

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
dreamcarve tools add pond.dcv lt1
```

In `pond.dcv`, replace the line `"operations": [],` with this, and save:

<!-- doc-test: paste pond.dcv operations -->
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
    "leave_radial_mm": 0.0,
    "leave_axial_mm": 0.0,
    "entry": "plunge",
    "boundary": "to_model_edge",
    "safe_z_mm": 15.0
  }
],
```

A contour heightmap's terraces are flats, so the rough levels at each
of them, between its 2 mm step-downs: it leaves every floor flat at its
height and every wall upright where it is drawn, its inside corners as
round as the bit. With no stock to leave (`leave_radial_mm` and
`leave_axial_mm` 0) that is the finished cut: a stepped map needs no
finish ([Surface Rough](../user-guide/surface-rough.md)).

## 4. Check, simulate, export

<!-- doc-test: run -->
```sh
dreamcarve check pond.dcv
dreamcarve simulate pond.dcv --quality draft
dreamcarve export pond.dcv
```

`simulate` reports nothing left above the terraces and no gouge, and
`export` writes `pond.nc`. Cut it as [Carve a relief](relief.md#8-cut)
says: clamps outside the extents `check` prints, an air cut first, and
Z zero on the stock top.

## In the app

1. On the start screen, click **New from model…** and choose
   `pond.svg`. (An SVG dropped on the window opens as a drawing; its
   sheet's **Add as a model instead…** opens this one.)
2. The preview shows a hill: the rings go up by default. Turn
   **Invert** on (*Regions go down*), type **Depth** 7.5, and **Create
   project**.

   <!-- TODO(v0.7.1 pictures): the model sheet on pond.svg going down,
   Depth 7.5, Regions and heights folded. -->

3. On the Stock step set the thickness to 12 mm; then the end mill and
   a Surface Rough with Leave 0, as above.
4. On Simulate the pond's terraces stand flat with upright walls.

   <!-- TODO(v0.7.1 pictures): the pond roughed in Simulate. -->

## Next steps

- A map whose inlets are narrower than the 1/4 in bit keeps material in
  them. Right-click the rough and choose **Add rest rough** with a 1/8
  in end mill: it cuts only what the 1/4 in bit could not reach, a few
  minutes where a whole second rough would take hours ([Surface Rough:
  Rest roughing](../user-guide/surface-rough.md#rest-roughing)).
- [Models](../user-guide/models.md#contour-heightmaps) has every setting
  of a contour heightmap: Group by, Band margin, the Rest, custom
  heights, and one file a layer.
- [Carve a lake from a picture](lake.md) carves a lake from a grayscale
  depth chart instead.
