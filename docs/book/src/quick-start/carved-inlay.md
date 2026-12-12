# Inlay a star into a lens

An inlay can go into a relief you have carved: here a star of a
contrasting wood into a lens, a gentle dome 60 mm across and 8 mm high.
The lens is roughed and finished, the star's pocket is cut into the
finished surface, the plug is carved from its own board with the
lens's surface turned over on its face, glued in, sawn off, and the
lens is finished again over it.

It uses a model DreamCarve's tests make, `lens.stl`: the lens,
centered 50 mm in from the corner of a 100 mm board. Every command is
run by DreamCarve's test suite exactly as written, and the lines
marked below are compared with what it prints.

## What you need

- DreamCarve installed and on your `PATH`. See
  [Installing](installing.md).
- A text editor.
- The model,
  [`lens.stl`](https://raw.githubusercontent.com/grayzu/dreamcarve/main/tests/fixtures/book/lens.stl).
  It is also in the repository at `tests/fixtures/book/lens.stl`.
- For the cut: a board 100 × 100 × 19 mm, a second board of a
  contrasting wood at least 62 × 60 × 19 mm for the plug, a 1/4 in
  (6.35 mm) end mill, a 1/8 in (3.175 mm) ball nose, a 1/8 in end mill
  and a 30° V-bit, and a router controlled by Grbl.

The feeds, plunge rates and speeds below are examples; use your own
for your bits and wood.

## 1. Start the project with the star

Make a folder, put `lens.stl` in it, and run every command from there.
Save this as `lens.dcv`: a board of 100 × 100 × 19 mm, the four bits,
and the star, 30 mm across, on the board's middle.

<!-- doc-test: write lens.dcv -->
```json
{
  "version": 34,
  "name": "lens",
  "display_units": "mm",
  "flatten_tolerance_mm": 0.01,
  "arc_fit_tolerance_mm": 0.01,
  "stock": {
    "width_mm": 100.0,
    "height_mm": 100.0,
    "thickness_mm": 19.0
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
  "tools": [
    {
      "id": "t1",
      "name": "1/4 in end mill",
      "vendor": null,
      "product_id": null,
      "number": null,
      "cutter": "end_mill",
      "diameter_mm": 6.35,
      "flutes": 2,
      "feed_mm_min": 1000.0,
      "plunge_mm_min": 300.0,
      "rpm": 18000,
      "step_down_mm": 2.0,
      "step_over_fraction": 0.4
    },
    {
      "id": "t2",
      "name": "1/8 in ball nose",
      "vendor": null,
      "product_id": null,
      "number": null,
      "cutter": "ball_nose",
      "diameter_mm": 3.175,
      "flutes": 2,
      "feed_mm_min": 1000.0,
      "plunge_mm_min": 300.0,
      "rpm": 18000,
      "step_down_mm": 1.0,
      "step_over_fraction": 0.1
    },
    {
      "id": "t3",
      "name": "30° V-bit",
      "vendor": null,
      "product_id": null,
      "number": null,
      "cutter": {
        "v_bit": {
          "included_angle_deg": 30.0
        }
      },
      "diameter_mm": 6.35,
      "flutes": 2,
      "feed_mm_min": 1000.0,
      "plunge_mm_min": 300.0,
      "rpm": 18000,
      "step_down_mm": null,
      "step_over_fraction": 0.4
    },
    {
      "id": "t5",
      "name": "1/8 in end mill",
      "vendor": null,
      "product_id": null,
      "number": null,
      "cutter": "end_mill",
      "diameter_mm": 3.175,
      "flutes": 2,
      "feed_mm_min": 1000.0,
      "plunge_mm_min": 300.0,
      "rpm": 18000,
      "step_down_mm": 1.0,
      "step_over_fraction": 0.4
    }
  ],
  "operations": [],
  "tabs": [],
  "groups": [],
  "instances": [
    {
      "id": "star",
      "definition": "d-star",
      "transform": [
        1.0,
        0.0,
        0.0,
        1.0,
        50.0,
        50.0
      ],
      "name": "star",
      "visible": true,
      "locked": false,
      "construction": false,
      "group": null,
      "z_top_mm": null,
      "z_bottom_mm": null
    }
  ],
  "bitmaps": [],
  "models": [],
  "post_processor": {
    "id": "grbl",
    "definition_version": 1,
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
    "tool_numbers": "as_numbered",
    "max_tool_number": null
  },
  "definitions": {
    "d-star": {
      "id": "d-star",
      "name": "star",
      "shape": null,
      "profiles": [
        {
          "vertices": [
            {
              "x": 0.0,
              "y": 15.0,
              "bulge": 0.0
            },
            {
              "x": -3.527,
              "y": 4.854,
              "bulge": 0.0
            },
            {
              "x": -14.266,
              "y": 4.635,
              "bulge": 0.0
            },
            {
              "x": -5.706,
              "y": -1.854,
              "bulge": 0.0
            },
            {
              "x": -8.817,
              "y": -12.135,
              "bulge": 0.0
            },
            {
              "x": 0.0,
              "y": -6.0,
              "bulge": 0.0
            },
            {
              "x": 8.817,
              "y": -12.135,
              "bulge": 0.0
            },
            {
              "x": 5.706,
              "y": -1.854,
              "bulge": 0.0
            },
            {
              "x": 14.266,
              "y": 4.635,
              "bulge": 0.0
            },
            {
              "x": 3.527,
              "y": 4.854,
              "bulge": 0.0
            }
          ],
          "closed": true
        }
      ]
    }
  }
}
```

## 2. Add the lens

<!-- doc-test: run -->
```sh
dreamcarve model add lens.dcv lens.stl --units mm
```

<!-- doc-test: prints -->
```text
Added model m1 `lens` to lens.dcv: mesh, 60.000 × 60.000 × 8.000 mm, top 0.000 mm below the stock top, from lens.stl.
```

The lens stands with its top at the stock top. Its instance is `i1`.

## 3. Add the operations

Replace the empty `"operations": []` with a Surface Rough and a
Parallel Surface Finish of the lens, then the Inlay of the star *on the
model's surface*:

<!-- doc-test: paste lens.dcv operations -->
```json
"operations": [
  {
    "kind": "surface_rough",
    "id": "rough",
    "name": "Rough",
    "enabled": true,
    "targets": ["i1"],
    "tool": "t1",
    "step_down_mm": null,
    "step_over_fraction": null,
    "clearance": "offset",
    "direction": "conventional",
    "order": "by_area",
    "leave_radial_mm": 0.5,
    "leave_axial_mm": 0.5,
    "entry": "plunge",
    "boundary": "to_model_edge",
    "safe_z_mm": 5.0
  },
  {
    "kind": "surface_finish",
    "id": "finish",
    "name": "Finish",
    "enabled": true,
    "targets": ["i1"],
    "tool": "t2",
    "strategy": "parallel",
    "scallop_height_mm": null,
    "step_over_fraction": 0.1,
    "step_down_mm": null,
    "angle_deg": 0.0,
    "direction": "conventional",
    "leave_mm": 0.0,
    "slope_min_deg": null,
    "slope_max_deg": null,
    "adaptive": false,
    "cleanup": null,
    "boundary": "to_model_edge",
    "safe_z_mm": 5.0
  },
  {
    "kind": "inlay",
    "id": "inlay",
    "name": "Star inlay",
    "enabled": true,
    "targets": ["star"],
    "tool": "t3",
    "male_board": {
      "width_mm": null,
      "height_mm": null,
      "thickness_mm": 19.0
    },
    "depth_mm": 3.0,
    "glue_gap_mm": 0.5,
    "plug_depth_mm": 3.0,
    "margin_mm": 5.0,
    "outline_rounding_mm": null,
    "boundary": [],
    "clearing": [
      {
        "tool": "t5",
        "strategy": "offset",
        "direction": "climb",
        "entry": "plunge"
      }
    ],
    "depth_passes": "full_steps_first",
    "step_over_fraction": 0.4,
    "machining_order": "full_depth_first",
    "through_cut_allowance_mm": 0.0,
    "safe_z_mm": 5.0,
    "surface": {
      "models": ["i1"],
      "raise_mm": 6.0,
      "margin_mm": null,
      "clean_up_mm": null,
      "flush_up": true
    },
    "cut_out": null
  }
],
```

- **`surface`** puts the Inlay on the lens: every depth of its female
  is measured straight down from the lens as the finish cut it, so the
  pocket follows the surface. It must come after that finish.
- **`male_board.thickness_mm`** is the plug's board. Its face is carved
  with the lens's surface turned over, by copies of the rough and the
  finish, so the seated plug follows the pocket's floor. Its width and
  height are left unset and worked out: `check` prints them.
- **`flush_up`** runs the rough and the finish again over the plug
  after it is glued in, so the star ends flush with the lens.

## 4. Check the project

<!-- doc-test: run -->
```sh
dreamcarve check lens.dcv
```

`check` lists the programs in three setups: the stock, the male board
(*62.000 mm × 60.000 mm × 19.000 mm*), and the stock after the glue-up,
with the step between them:

> Glue the plug in and let it cure. Leave the stock clamped if you can.
> Saw the plug's back down to the stock top or below. If the stock came
> off, put it back against the same stops and set Z zero on its uncut
> top.

It warns `inlay_floor_stepped` on the male board: the 1/8 in end mill
leaves small steps on the curved floor round the plug. They are under
the plug's face, cut away by the flush-up; a smaller step-over leaves
smaller ones.

## 5. Export

<!-- doc-test: run -->
```sh
dreamcarve export lens.dcv
```

Ten programs: `lens-female-1-T1.nc` to `lens-female-4-T3.nc` for the
stock, `lens-male-1-T1.nc` to `lens-male-4-T3.nc` for the plug's
board, and `lens-glued-1-T1.nc` and `lens-glued-2-T2.nc`, the
flush-up, for after the glue-up. Each glued program says so in its
header:

<!-- doc-test: contains lens-glued-1-T1.nc -->
```text
; Plug glued in, back sawn to the stock top
```

To write one part again, `--board male` writes the male board's
programs, and `--glue-up before` or `--glue-up after` the stock's
programs from before or after the glue-up.

## 6. Cut

1. Cut the four female programs on the stock, and leave it clamped.
2. Cut the four male programs on the plug's board.
3. Glue the plug in, face down, and let it cure. Saw its back down to
   the stock top or a little below.
4. Cut the two glued programs: the rough and the finish run again over
   the plug, and the star ends flush with the lens.

## In the app

1. Open `lens.dcv`, or build it in the window: add the lens with
   **Add model**, draw the star, add the Surface Rough and the Surface
   Finish, then an Inlay of the star.
2. In the Inlay's panel, open **On the model's surface** and switch it
   on. It names the lens; under it the panel gives the pocket floor's
   depth, the steepest slope under the star against what the 30° bit
   can follow, the male board needed, and where the plug's back stands
   once seated.

   <!-- TODO(v0.7.1 pictures): the Inlay's On the model's surface group
   on the lens, with its four lines. -->

3. In the Operations list a **Glue-up** divider follows the Inlay.
4. On Simulate, Play stops at the glue-up with the step to do there,
   the plug filling the star to the stock top; Play again runs the
   flush-up.

   <!-- TODO(v0.7.1 pictures): Simulate stopped at the glue-up, and the
   lens after the flush-up with the star flush in it. -->

## Next steps

- [Inlay: an inlay in a carved surface](../user-guide/inlay.md#an-inlay-in-a-carved-surface)
  has every setting: Raise, the Surface margin, the clean-up pass, the
  glue-up and the flush-up, and what the fit depends on.
- [V-Carve: on the model's surface](../user-guide/v-carve.md#on-the-models-surface)
  carves a design into a relief without a plug.
