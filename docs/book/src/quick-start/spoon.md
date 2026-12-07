# Carve a spoon from both sides

This chapter carves a spoon, curved on both faces, from one piece of
stock. You cut its top side, turn the stock over on alignment holes,
and cut its bottom side. Four tabs hold the spoon in the stock until
you saw it free. On the way you watch both sides in the Simulate step.

It uses `spoon.stl`, DreamCarve's own two-sided test spoon: 250 mm
long, 60 mm across the bowl and 22 mm thick, a bowl and a handle, with
a hollow on top, a rounded underside, and the two faces meeting at a
rounded edge. Once it works, do the same with your own model:
[Two-sided machining](../user-guide/two-sided.md) explains every
setting used here.

You use two bits, as examples: a 1/4 in (6.35 mm) end mill and a 1/8 in
(3.175 mm) ball nose, and 1/4 in dowels. Use your own; the chapter says
what to change.

<!-- TODO(slice 36): `tests/fixtures/book/spoon.stl` is not in the repository yet. The second half of slice 36 builds it in `crates/dc-job/tests/book_fixtures.rs` from `dc_geometry::mesh::shapes::two_faced::two_sided_spoon` (as the relief's is built), wires this chapter into `crates/dreamcarve/tests/quick_start.rs`, and checks the printed blocks below against that file. They were taken from this build on a binary STL of that mesh. -->

## What you need

- The DreamCarve app, `dreamcarve-app`, and for the command line,
  `dreamcarve` on your `PATH`. See [Installing](installing.md).
- The model,
  [`spoon.stl`](https://raw.githubusercontent.com/grayzu/dreamcarve/main/tests/fixtures/book/spoon.stl).
  It is also in the repository at `tests/fixtures/book/spoon.stl`.
- For the cut: a board of an even-grained hardwood such as maple or
  cherry, at least 270 × 80 mm and 25 mm thick; the two bits, the end
  mill long enough to cut 20 mm deep; four dowels to fit 1/4 in holes;
  a board under the stock that the dowels can go into; and a router
  controlled by grblHAL.

## 1. Open the model

Start the app. On the start screen click **New from model…** and
choose `spoon.stl`. The model sheet shows the spoon turning, and the
line *Parts of this model are hidden from above and will be cut as
walls*: the underside of the bowl cannot be seen from above. That is
what the bottom side is for. Choose **Millimetres** under **Units**,
then **Create project**.

The project's stock is the spoon's size with a 10 mm margin all round,
270 × 80 mm, and as thick as the spoon is tall.

## 2. Two sides

Go to the **Stock** step.

1. Set **Thickness** to your board's, measured: 25 mm here.
2. Set **Sides** to **Two**. **Turned over** appears, set to **Left
   to right**: the stock will be turned about its centre line that runs
   front to back, end over end along the spoon's length. Leave it.
3. Under **Origin**, set **XY zero** to **Centre**. The line under
   Turned over now reads *Work zero is on the flip line. Put the stock
   back on the same holes; do not touch X and Y zero.* and *Set Z zero
   again after turning.*

<!-- TODO(slice 36, pictures): the Stock step of the spoon at this point: Thickness 25, Sides Two, Turned over Left to right with its diagram, XY zero Centre and the two lines under Turned over. -->

## 3. Put the spoon in the middle of the stock

On the **Design** step, click the spoon. Its Properties show **Top**,
how far its highest point is below the stock top. Set it to **1.5**.
The line under it reads back the stock left on each face, 1.5 mm
above the spoon and 1.5 mm below it. Each side then has a little to
finish into.

**Centre in thickness**, beside it, would put the spoon's edge line
half way up the stock. This spoon's edge climbs along its handle, and
in 25 mm stock centring the edge would push the spoon out of the
bottom, so the button refuses and says why. In stock 32 mm thick or
more it works.

## 4. The tools

On the **Tools** step, add a 1/4 in end mill and a 1/8 in ball nose
from your library, with your feeds, plunge rates and speeds. DreamCarve
never makes one up.

## 5. Alignment holes

Back on the **Stock** step, under Turned over, **Hole diameter** shows
6.35 mm, the end mill's diameter. Leave it for 1/4 in dowels, or type
your dowels' diameter, and click **Add alignment holes**.

Four circles appear, one near each corner of the stock, 10 mm in from
its edges and clear of the spoon. Each is the mirror image of another
across the flip line. A new **Drill** on the top side drills them
through the stock, with the end mill.

## 6. The top side

On the **Operations** step the side switch, at the right of the step's
title, reads **Top**.

1. **Add ▸ Surface Rough**. It takes the spoon and the end mill. Its
   **Boundary** is *To the model's edge*: with two sides it cuts round
   the spoon down to the spoon's edge line, and the bottom side does
   the rest.
2. **Add ▸ Surface Finish**, with the ball nose and **Parallel**. The
   rough now offers a skin for the finish (*Leave 0.3 mm*): take it.
3. Set the finish's **Past the edge line** to 2 mm. At 0 the two sides
   meet exactly at the edge line and the ball leaves a fin a few tenths
   of a millimetre thick there; 2 mm a side overlaps them.
   <!-- TODO(slice 34): the Past the edge line row is not in the editor yet; verify this step against the build. Until then it is `past_edge_mm` in the file, as in "On the command line" below. -->
4. Drag the Drill to the head of the list, so the holes are drilled
   first, while the board is held all round.

## 7. The bottom side

Press **Bottom** on the switch. The Viewport now shows the stock as it
will lie on the machine once turned over: mirrored end for end, the
spoon's rounded underside up, a dashed flip line across the middle,
and the chip *Bottom side · turned over left to right*. The list says
*Nothing is cut from this side yet*.

1. **Add ▸ Surface Rough** and **Add ▸ Surface Finish** again, as on
   the top side, with the same settings and *Past the edge line* 2 mm.
   (Or, on the top side, right-click the rough, **Duplicate**, then
   right-click the copy and **Move to the bottom side**; the same for
   the finish.)
2. Name them *Rough the bottom* and *Finish the bottom*, so the
   programs' comments say which is which.

<!-- TODO(slice 36, pictures): the Operations step on the Bottom side: the spoon's underside on the mirrored stock, the two bottom-side operations in the list, the switch on Bottom. -->

## 8. Tabs

When both sides have cut round the spoon it is held by nothing, so
give it four tabs.

<!-- TODO(slice 34): placing model tabs in the window, and their Width and Thickness, are not built yet. Verify every step below against the build, and the error that names the loose part (slice 30). -->

1. Choose **Shape ▸ Tab Tool** (T) and click the spoon's outline at
   the tip of the bowl, at each side of the bowl, and at the end of the
   handle. Each tab is 10 mm wide and 6 mm thick, half above the edge
   line and half below, unless you change them in its panel.
2. Press Escape.

Without tabs, the bottom side's rough would have an error, *this cut
would leave `spoon` loose: add tabs round it, or leave a skin*, and
nothing could be exported.

## 9. Simulate both sides

Click **Simulate**. Play the job. The top side is cut from above; the
playback stops at the mark *Turn the stock over* on the scrubber;
**Play** goes on with the bottom side, cut from below. The switch
follows the playback, and when the bottom side starts the view turns
to look up at the underside, the **Bottom** view (key 9), unless you
have turned the view yourself since you last pressed the switch.

Under **Result**, the facts and the checks are listed under *Top side*
and *Bottom side*, and then *Both sides together*: where the stock is
open through, the thinnest it is left between the two sides, and the
wood removed. The cut round the spoon is open through, with the four
tabs standing across it. Tick **Uncut material**: each side's finish
leaves a few places more than 0.3 mm above the spoon, up to about
2 mm, which you sand off.

<!-- TODO(slice 36, pictures): the Simulate step at the turn (the mark and its chip), and the finished spoon from the Bottom view standing on its four tabs, with Result's Top side, Bottom side and Both sides together. -->

## 10. Export

On the **Export** step, **Program Details** lists the programs in the
order to run them: the top side's, a line *Turn the stock over, left to
right, and put it back in the same place. Keep X and Y zero; set Z
zero again.*, then the bottom side's. They are named
`spoon-top-1-T1.nc`, `spoon-top-2-T2.nc`, `spoon-bottom-1-T1.nc` and
`spoon-bottom-2-T2.nc`. The first top-side program drills the holes
and roughs, both with the end mill. Click **Export G-code**, and
**Save setup sheet…** to take the order to the machine.

## 11. Cut it

1. Screw or clamp a board to the table that the dowels can go into, and
   clamp the stock on it, the clamps outside the top side's extents.
2. Fit the end mill and set work zero, X, Y and Z, at the centre of the
   stock's top.
3. Run `spoon-top-1-T1.nc`. When the holes are drilled, pause, or let
   it finish, and drill on down into the board through each hole with a
   hand drill, the stock's holes guiding the bit. Put the dowels in.
4. Run `spoon-top-2-T2.nc` with the ball nose, setting Z zero with it.
5. Stop the spindle. Lift the stock off the dowels, turn it over end
   for end (left to right), and push it back down on the same dowels.
   Do not touch X and Y zero.
6. Fit the end mill, set Z zero on the face that is now up, and run
   `spoon-bottom-1-T1.nc`; then the ball nose, Z zero again, and
   `spoon-bottom-2-T2.nc`.
7. With the machine stopped, saw through the four tabs, and sand the
   stubs and the edge line.

Run each program's first minutes with your hand near the stop, and
air-cut the first program of each side ([Safety](../user-guide/safety.md#before-every-cut)).

## On the command line

The same project, from the command line. There is no command to set
the sides or add alignment holes, so they are hand edits to the project
file, and this version has no alignment holes: draw them in the app,
or set the stock against a fence on two sides.

Make an empty folder, put `spoon.stl` in it, and create the project:

<!-- doc-test: run -->
```sh
dreamcarve init spoon.stl --units mm
```

<!-- doc-test: prints -->
```text
Wrote spoon.dcv: stock 270.00 × 80.00 × 22.00 mm, post-processor grblhal, 1 model(s) from spoon.stl.
Added model m1 `spoon` to spoon.dcv: mesh, 250.000 × 60.000 × 22.000 mm, top 0.000 mm below the stock top, from spoon.stl.
note: parts of `spoon` are hidden from above and will be cut as walls
Next: add a tool and the operations that cut the model, then run `dreamcarve check spoon.dcv`.
```

In `spoon.dcv`, replace the `"stock"` block with this, which sets the
thickness and two sides turned left to right:

<!-- doc-test: paste spoon.dcv stock -->
```json
"stock": {
  "width_mm": 270.0,
  "height_mm": 80.0,
  "thickness_mm": 25.0,
  "sides": {
    "two": {
      "flip": "left_to_right"
    }
  }
},
```

and put work zero at the stock's centre:

<!-- doc-test: edit spoon.dcv -->
```json
"xy": "centre",
```

Then put the spoon 1.5 mm below the stock top:

<!-- doc-test: run -->
```sh
dreamcarve model set spoon.dcv spoon --top 1.5
```

<!-- doc-test: prints -->
```text
Changed model m1 `spoon` in spoon.dcv: mesh, 250.000 × 60.000 × 22.000 mm, top 1.500 mm below the stock top.
```

Add the tools as in [Carve a relief](relief.md#3-add-the-tools), from
a `my-tools.json` with the end mill as `lt1` and the ball nose as
`lt2`:

```sh
dreamcarve tools import my-tools.json
dreamcarve tools add spoon.dcv lt1
dreamcarve tools add spoon.dcv lt2
```

Replace the line `"operations": [],` with the four operations, the
bottom side's marked `"face": "bottom"`:

<!-- doc-test: paste spoon.dcv operations -->
```json
"operations": [
  {
    "kind": "surface_rough",
    "id": "op1",
    "name": "Rough the top",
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
    "safe_z_mm": 10.0
  },
  {
    "kind": "surface_finish",
    "id": "op2",
    "name": "Finish the top",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t2",
    "strategy": "parallel",
    "scallop_height_mm": null,
    "step_over_fraction": null,
    "step_down_mm": null,
    "angle_deg": 0.0,
    "direction": "conventional",
    "leave_mm": 0.0,
    "slope_min_deg": null,
    "slope_max_deg": null,
    "adaptive": false,
    "cleanup": null,
    "boundary": "to_model_edge",
    "past_edge_mm": 2.0,
    "safe_z_mm": 10.0
  },
  {
    "kind": "surface_rough",
    "id": "op3",
    "name": "Rough the bottom",
    "enabled": true,
    "face": "bottom",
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
    "safe_z_mm": 10.0
  },
  {
    "kind": "surface_finish",
    "id": "op4",
    "name": "Finish the bottom",
    "enabled": true,
    "face": "bottom",
    "targets": [ "i1" ],
    "tool": "t2",
    "strategy": "parallel",
    "scallop_height_mm": null,
    "step_over_fraction": null,
    "step_down_mm": null,
    "angle_deg": 0.0,
    "direction": "conventional",
    "leave_mm": 0.0,
    "slope_min_deg": null,
    "slope_max_deg": null,
    "adaptive": false,
    "cleanup": null,
    "boundary": "to_model_edge",
    "past_edge_mm": 2.0,
    "safe_z_mm": 10.0
  }
],
```

and the line `"tabs": [],` with the spoon's four tabs, at the tip of the
bowl, at each side of it, and at the end of the handle (each stands at
the point of the outline nearest the point given, in the spoon's own
coordinates):

<!-- doc-test: paste spoon.dcv tabs -->
```json
"tabs": [],
"model_tabs": [
  { "id": "tab1", "instance": "i1", "profile": 0, "x_mm": 0.0, "y_mm": 0.0, "width_mm": 10.0, "thickness_mm": 6.0 },
  { "id": "tab2", "instance": "i1", "profile": 0, "x_mm": 42.5, "y_mm": 30.0, "width_mm": 10.0, "thickness_mm": 6.0 },
  { "id": "tab3", "instance": "i1", "profile": 0, "x_mm": 42.5, "y_mm": -30.0, "width_mm": 10.0, "thickness_mm": 6.0 },
  { "id": "tab4", "instance": "i1", "profile": 0, "x_mm": 250.0, "y_mm": 0.0, "width_mm": 10.0, "thickness_mm": 6.0 }
],
```

Check, simulate and export:

<!-- doc-test: run -->
```sh
dreamcarve check spoon.dcv
dreamcarve simulate spoon.dcv --out spoon.png
dreamcarve export spoon.dcv
```

`check` lists each side's programs with the turn between them and ends
`spoon.dcv: 0 error(s), 0 warning(s)`. `simulate` reports each side
and then both together, and writes `spoon-top.png` and
`spoon-bottom.png`, each side as the machine sees it:

```text
Simulated the stock, 270.000 mm × 80.000 mm × 25.000 mm, cut from both sides, as 1024 × 304 cells of 0.264 mm a face.
Top side, the stock as set up:
2 operations in 2 tool runs, 49 min 49 s of moves.
Deepest cut: 20.990 mm by `Finish the top` (op2).
Not cut through anywhere.
Removed: 96.98 cm³.
Uncut material, more than 0.300 mm above what the shapes ask for:
  `Finish the top` (op2): 5 places, 429.6 mm², up to 2.185 mm
A place narrower than about two cells (0.527 mm) is not found.
No gouges: nowhere is the stock more than 0.100 mm below what must stay.
Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.
Bottom side, the stock turned over left to right:
2 operations in 2 tool runs, 56 min 54 s of moves.
Deepest cut: 21.995 mm by `Finish the bottom` (op4).
Not cut through anywhere.
Removed: 126.24 cm³.
Uncut material, more than 0.300 mm above what the shapes ask for:
  `Finish the bottom` (op4): 4 places, 423.7 mm², up to 2.229 mm
A place narrower than about two cells (0.527 mm) is not found.
No gouges: nowhere is the stock more than 0.100 mm below what must stay.
Both sides together:
Open through the stock: 1375.1 mm².
Thinnest left between the two sides: 0.010 mm.
Removed from both sides, counted once: 221.46 cm³.
```

Neither side cuts through by itself; together they are open through
round the spoon. `export` writes the four programs and lists them
in the order to run them:

```text
Wrote 4 programs; run them in this order:
Top side, the stock as set up, 270.000 mm × 80.000 mm × 25.000 mm:
  1. spoon-top-1-T1.nc  Before you start: fit T1 1/4 end mill and set work zero (X, Y and Z) with it.
  2. spoon-top-2-T2.nc  Before you start: fit T2 1/8 ball nose and set Z zero with it. Keep X and Y zero.
Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.
Bottom side, the stock turned over left to right, 270.000 mm × 80.000 mm × 25.000 mm:
  1. spoon-bottom-1-T1.nc  Before you start: fit T1 1/4 end mill and set Z zero with it. Keep X and Y zero.
  2. spoon-bottom-2-T2.nc  Before you start: fit T2 1/8 ball nose and set Z zero with it. Keep X and Y zero.
```

Each bottom-side program starts with its side:

```gcode
( Project: spoon )
( Generated by DreamCarve on 2026-12-07 )
( Side 2 of 2: bottom )
( Stock turned over left to right )
```

The deepest cut is 22 mm, from the bottom face beside the handle,
where the edge line is high in the stock and so far from the bottom
face: check that your bits reach it. `dreamcarve export spoon.dcv
--side bottom` writes the bottom side's two programs alone, after
checking both sides.

## Next steps

- **Your own two-sided part.** [Two-sided
  machining](../user-guide/two-sided.md): work zero, alignment holes,
  the edge line, tabs, and what DreamCarve checks and what it does not.
- **A finer finish.** [Surface
  Finish](../user-guide/surface-finish.md#scallop-height-and-stepover)
  has the table of scallop heights and spacings, and a Waterline for
  steep edges.
