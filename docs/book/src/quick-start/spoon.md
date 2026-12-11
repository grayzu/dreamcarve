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

![The Stock step at this point: Thickness 25, Sides Two, Turned over Left to right with its diagram, the two lines under it, and on the Viewport the spoon in its stock with the work zero at the centre](figures/app/spoon-01-stock.png)

## 3. Put the spoon in the middle of the stock

On the **Design** step, click the spoon. Its Properties show **Top**,
how far its highest point is below the stock top, and, in a two-sided
project, **Centre in thickness** with a line under it that reads back
the stock left on each face. Click **Centre in thickness**. The spoon,
22 mm tall in 25 mm stock, moves down so that the line reads *1.50 mm
of stock above the model, 1.50 mm below it*. Each side then has a
little to finish into.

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
3. Set the finish's **Past the edge line**, in its **Boundary** group
   under *To the model's edge*, to 2 mm. At 0 the two sides meet
   exactly at the edge line and the ball leaves a fin a few tenths of a
   millimetre thick there; 2 mm a side overlaps them.
4. Drag the Drill to the head of the list, so the holes are drilled
   first, while the board is held all round.

## 7. The bottom side

Press **Bottom** on the switch. The Viewport now shows the stock as it
will lie on the machine once turned over: mirrored end for end, the
spoon's rounded underside up, a dashed flip line across the middle,
and the chip *Bottom side · turned over left to right*. The list says
*Nothing is cut from this side yet*.

1. Press **Top**, right-click the rough and choose **Copy to the other
   side**; the same for the finish. Each copy is the original's
   [twin](../user-guide/two-sided.md#twins): it has the same settings,
   *Past the edge line* 2 mm included, and keeps them equal to the
   top's, so a step-over changed on either side changes on both. Each
   top row now has a link glyph and *bottom* after its name. (Before
   this release the bottom's were made with **Duplicate** and **Move to
   the bottom side**, which makes plain copies that change apart.)
2. Press **Bottom**. Name the two *Rough the bottom* and *Finish the
   bottom*, so the programs' comments say which is which: a twin's
   name is its own.

<!-- TODO(v0.7.1 pictures): the Operations step on the Top side after Copy to the other side, each row with its link glyph and "bottom" after its name. -->

![The Operations step on the Bottom side: Rough the bottom and Finish the bottom in the list, the switch on Bottom, and the stock mirrored end for end with the bowl on the right and the four tabs](figures/app/spoon-02-bottom.png)

## 8. Tabs

When both sides have cut round the spoon it is held by nothing, so
give it four tabs.

Without tabs, the bottom side's operation that frees the spoon has an
error at the head of its editor, naming the spoon: *This cut would
leave … loose: add tabs round it, or leave a skin*, and nothing can be
exported. Its **Place tabs** selects the spoon and takes you to the
Design step with the Tab tool; or:

1. Choose **Shape ▸ Tab Tool** (T) and click the spoon's outline at
   the tip of the bowl, at each side of the bowl, and at the end of the
   handle. Each tab is 10 mm wide and 6 mm thick, half above the edge
   line and half below; click one to change them in its panel.
2. Press Escape.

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

![The Simulate step at the turn: the knob on the mark "Turn the stock over", the top side cut, the turn's row between the sides](figures/app/spoon-03-turn.png)

![The finished spoon from the Bottom view, its underside up, open through round it but at its four tabs; under Result, Top side, Bottom side and Both sides together](figures/app/spoon-04-bottom-view.png)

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

The same project, from the command line. Every step of the app above
has a command but two: the stock's thickness and work zero, and the
operations, which are edits to the project file.

Make an empty folder, put `spoon.stl` in it, and create the project:

<!-- doc-test: run -->
```sh
dreamcarve init spoon.stl --units mm
```

<!-- doc-test: prints -->
```text
Wrote spoon.dcv: stock 270.00 × 80.00 × 22.00 mm, post-processor grblhal, 1 model(s) from spoon.stl.
Added model m1 `spoon` to spoon.dcv: mesh, 250.000 × 60.000 × 22.000 mm, top 0.000 mm below the stock top, from spoon.stl.
Next: add a tool and the operations that cut the model, then run `dreamcarve check spoon.dcv`.
note: parts of `spoon` are hidden from above and will be cut as walls
```

In `spoon.dcv`, set the stock's thickness to your board's, and put
work zero at the stock's centre:

<!-- doc-test: edit spoon.dcv -->
```json
"thickness_mm": 25.0
```

<!-- doc-test: edit spoon.dcv -->
```json
"xy": "centre",
```

Then make the project two-sided, turned over left to right (the
default; `--flip front-to-back` turns it the other way), and centre the
spoon in the thickness:

<!-- doc-test: run -->
```sh
dreamcarve sides set spoon.dcv two
```

<!-- doc-test: prints -->
```text
spoon.dcv is cut from two sides, the stock turned over left to right.
```

<!-- doc-test: run -->
```sh
dreamcarve model set spoon.dcv spoon --centre
```

<!-- doc-test: prints -->
```text
Changed model m1 `spoon` in spoon.dcv: mesh, 250.000 × 60.000 × 22.000 mm, top 1.500 mm below the stock top.
```

Add the tools as in [Carve a relief](relief.md#3-add-the-tools). Save
this as `my-tools.json` in the folder, with your own bits' feeds,
plunge rates and spindle speeds (these are examples):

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

Then add them and the alignment holes. With no `--diameter` the holes
take the end mill's diameter, 6.35 mm, for 1/4 in dowels; give yours if
they differ:

<!-- doc-test: run -->
```sh
dreamcarve tools import my-tools.json
dreamcarve tools add spoon.dcv lt1
dreamcarve tools add spoon.dcv lt2
dreamcarve sides holes spoon.dcv
```

<!-- doc-test: prints -->
```text
Added `i2` (Alignment hole 1) at 10.000, 10.000 mm.
Added `i3` (Alignment hole 2) at 260.000, 10.000 mm.
Added `i4` (Alignment hole 3) at 10.000, 70.000 mm.
Added `i5` (Alignment hole 4) at 260.000, 70.000 mm.
Added 4 alignment holes of 6.350 mm and Drill `op1` (Drill 1) through them on the top side; spoon.dcv saved.
```

The Drill, `op1`, is the project's first operation, so the holes are
drilled first. No command adds an operation, so the four surface
operations go into the file by hand: replace the `"operations"` block
of `spoon.dcv` with this one, which is the Drill as `sides holes` wrote
it followed by the four, all on the top side for now:

<!-- doc-test: paste spoon.dcv operations -->
```json
"operations": [
  {
    "kind": "drill",
    "id": "op1",
    "name": "Drill 1",
    "enabled": true,
    "targets": [
      "i2",
      "i3",
      "i4",
      "i5"
    ],
    "tool": "t1",
    "cycle": "simple",
    "dwell_s": 0.0,
    "depth_mm": 25.0,
    "retract_mm": 1.0,
    "through_cut_allowance_mm": 0.0,
    "safe_z_mm": 5.0,
    "allow_tool_wider_than_hole": false
  },
  {
    "kind": "surface_rough",
    "id": "op2",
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
    "id": "op3",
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
    "id": "op4",
    "name": "Rough the bottom",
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
    "id": "op5",
    "name": "Finish the bottom",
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
  }
],
```

Move the last two to the bottom side (`dreamcarve sides copy
spoon.dcv op2` would instead make a twin of the top's rough on the
bottom side, linked to it, as the app's **Copy to the other side**
does), and give the spoon its four tabs,
at the tip of the bowl, at each side of it, and at the end of the
handle. Each stands at the point of the outline nearest the point given,
in the spoon's own coordinates, 10 mm wide and 6 mm thick unless
`--width` and `--thickness` say otherwise:

<!-- doc-test: run -->
```sh
dreamcarve sides move spoon.dcv op4 bottom
dreamcarve sides move spoon.dcv op5 bottom
dreamcarve tabs add spoon.dcv spoon --at 0,0
dreamcarve tabs add spoon.dcv spoon --at 42.5,30
dreamcarve tabs add spoon.dcv spoon --at 42.5,-30
dreamcarve tabs add spoon.dcv spoon --at 250,0
dreamcarve tabs list spoon.dcv
```

<!-- doc-test: prints -->
```text
Model tabs:
ID    INSTANCE  PROFILE  X_MM  Y_MM  WIDTH_MM  THICKNESS_MM
tab1  i1        0        0     0     10        6
tab2  i1        0        42.5  30    10        6
tab3  i1        0        42.5  -30   10        6
tab4  i1        0        250   0     10        6
```

Check the project:

<!-- doc-test: run -->
```sh
dreamcarve check spoon.dcv
```

`check` lists each side's programs with the turn between them and ends
`spoon.dcv: 0 error(s), 0 warning(s)`. Then simulate it:

<!-- doc-test: run -->
```sh
dreamcarve simulate spoon.dcv --out spoon.png
```

`simulate` reports each side and then both together, and writes
`spoon-top.png` and `spoon-bottom.png`, each side as the machine sees
it:

<!-- doc-test: prints -->
```text
Simulated the stock, 270.000 mm × 80.000 mm × 25.000 mm, cut from both sides, as 1024 × 304 cells of 0.264 mm a face.
Top side, the stock as set up:
3 operations in 3 tool runs, 50 min 2 s of moves.
Deepest cut: 25.000 mm by `Drill 1` (op1).
Cut through: 127.2 mm² by `Drill 1` (op1).
Removed: 100.19 cm³.
Uncut material, more than 0.300 mm above what the shapes ask for:
  `Finish the top` (op3): 5 places, 429.5 mm², up to 2.191 mm
A place narrower than about two cells (0.527 mm) is not found.
No gouges: nowhere is the stock more than 0.100 mm below what must stay.
Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.
Bottom side, the stock turned over left to right:
2 operations in 2 tool runs, 56 min 53 s of moves.
Deepest cut: 21.995 mm by `Finish the bottom` (op5).
Not cut through anywhere.
Removed: 126.21 cm³.
Uncut material, more than 0.300 mm above what the shapes ask for:
  `Finish the bottom` (op5): 4 places, 423.7 mm², up to 2.224 mm
A place narrower than about two cells (0.527 mm) is not found.
No gouges: nowhere is the stock more than 0.100 mm below what must stay.
Both sides together:
Open through the stock: 1502.3 mm².
Thinnest left between the two sides: 0.010 mm.
Removed from both sides, counted once: 224.65 cm³.
Wrote heightmap spoon-top.png (1024 × 304 px, 16-bit, the top side as the machine sees it: white is the face that is up, black the bed).
Wrote heightmap spoon-bottom.png (1024 × 304 px, 16-bit, the bottom side as the machine sees it: white is the face that is up, black the bed).
```

Neither side cuts through by itself but for the Drill's holes,
127.2 mm²; together they are open through round the spoon as well.
Export:

<!-- doc-test: run -->
```sh
dreamcarve export spoon.dcv
```

`export` writes the four programs and lists them in the order to run
them, each with its extents and estimated time (left out here):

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

<!-- doc-test: excerpt spoon-bottom-1-T1.nc -->
```gcode
( Project: spoon )
( Generated by DreamCarve on 2026-12-07 )
( Side 2 of 2: bottom )
( Stock turned over left to right )
```

Past the Drill, which goes through the stock, the deepest cut is
22 mm, from the bottom face beside the handle, where the edge line is
high in the stock and so far from the bottom face: check that your
bits reach it. `dreamcarve export spoon.dcv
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
