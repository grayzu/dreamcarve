<!--
Sample for docs/research/docs-review-2026-12.md, not part of the book.
Proposed home: docs/book/src/guide/two-sided.md (replaces most of
user-guide/two-sided.md; the rest moves to reference/two-sided.md).
Every fact is taken from the current user-guide/two-sided.md; image paths
point at the current figures so the sample renders where it is.
-->

# Two-sided machining

Some parts have shape on both faces: a spoon, a handle, a bowl with a
foot, a plaque with a pocket on its back. DreamCarve cuts them from one
piece of stock in two goes. You cut the **top side**, turn the stock
over, put it back in the same place, and cut the **bottom side**. Tabs
hold the part until you cut it free by hand.

[Carve a spoon from both sides](../quick-start/spoon.md) walks through
a whole job. You need a board under the stock for dowels, and dowels
for the alignment holes (or a fence).

## 1. Turn on two sides

On the **Stock** step, set the **Thickness** first: two sides need it.
Set **Sides** to **Two**. Then choose how you
will turn the stock over: **Left to right** (the default) or **Front to
back**. The line it turns about is the **flip line**.

![The Stock step of the two-sided spoon: Thickness 25, Sides Two, Turned over Left to right, the lines on what stays put for work zero, Hole diameter with Add alignment holes, and the four holes on the Viewport](../../book/src/user-guide/figures/app/two-sided-stock.png)

Under **Turned over**, the step says what must stay put for your work
zero. Work zero at the **Centre** is the easiest to keep: the turn
leaves it where it was. Whatever you choose, set X and Y zero once and
never touch them again. Set Z zero again after the turn.

## 2. Centre the model in the thickness

Both faces are cut, so the model must lie wholly inside the stock.
Select the model and click **Centre in thickness** in its Properties: a
spoon 22 mm tall in 25 mm stock then has 1.5 mm of stock above it and
1.5 mm below. Leave a millimetre or two each way.

## 3. Add alignment holes

Alignment holes put the stock back where it was: pairs of holes, each
the mirror image of the other across the flip line, with dowels through
them.

1. On the **Stock** step, type the **Hole diameter**: your dowel's.
2. Click **Add alignment holes**.

DreamCarve adds the holes and one top-side Drill for them. They are
ordinary circles and an ordinary Drill: change them as you like.
Drag the Drill to the top of the list to drill the holes first.

The Drill stops at the bottom of the stock. To take the holes into the
board underneath, run the Drill program and then, without moving the
stock, drill on through each hole with a hand drill.

A fence on two sides of the stock also works.

## 4. Add the operations for each side

The **side switch**, **Top** and **Bottom**, says which side you are
looking at. It is beside the titles of the Operations, Simulate and
Export steps, and at the bottom right of the Viewport. On **Bottom**,
the Viewport shows the stock as it will lie once turned over: mirrored
across the dashed flip line. What you see there is what is cut there.
Shapes and models belong to both sides: move one while you look at the
bottom side and it moves on the top side too.

![The Design step on the Bottom side of the spoon: the stock mirrored end for end, the dashed flip line, the bottom side's toolpaths, and the chip "Bottom side · turned over left to right" beside the switch](../../book/src/user-guide/figures/app/two-sided-bottom.png)

- **Add** adds an operation to the side shown. **Add ▸ Surface Rough on
  both sides** and **Surface Finish on both sides** add one to each.
- To cut the same way on the other face, right-click the row and choose
  **Copy to the other side**. The copy is a **twin**: change either and
  the other follows, except the name, the on/off box, the place in the
  list and the tabs.
- To cut through from both faces, give a Profile or Pocket and its twin
  the depth **To the middle**. Copying a **Through** cut does this for
  you.

The top side is always cut first. A Photo V-Carve is cut from the top
side only, and a V-Carve, Engrave or Inlay cannot have a twin.

Text drawn on the top side reads backwards from the bottom. To carve
readable text on the back, switch to **Bottom** and flip it with
**Arrange ▸ Flip Horizontal** (or **Flip Vertical** for a stock turned
front to back).

## 5. Choose where the sides meet

With the boundary **To the model's edge** (the default), each side's
surface operations cut round the model down to its **edge line**, and
the two sides meet there. On a rounded edge that is the model's widest
line; beside an upright wall it is the middle of the stock.

**Past the edge line**, in the **Boundary** group, moves where each side
stops:

| Value | Result |
| --- | --- |
| 0 | The sides meet exactly. A ball nose leaves a thin fin, which sands away |
| More than 0 | The sides overlap. A little more than the ball's radius on both finishes leaves no fin |
| Less than 0 | A band of stock, a **skin**, is left between the sides and holds the part |

Beside an upright wall, finish with a **Waterline** or turn on **After
roughing**: a **Parallel** finish leaves material at the foot of the
wall.

## 6. Hold the part with tabs

After both sides are cut, tabs or a skin must still hold the part.

1. Select the model on the **Design** step.
2. Under **Tabs** in its Properties, set **Count** (4 is usual) and
   click **Add evenly**. Or click **Place tabs** and click where each
   one goes.

![The spoon's four model tabs on the Top side: a bar across the cut at the tip of the bowl, at each side of the bowl and at the end of the handle](../../book/src/user-guide/figures/app/two-sided-tabs-top.png)

If nothing holds the part, the operation that would free it shows an
error and nothing is exported. If only one tab holds it, you get a
warning: the part can swing.

A Profile, Pocket or Drill that crosses a model tab cuts it away.
DreamCarve cannot tell whether your tabs are strong enough: keep them
thick and wide.

## 7. Check, export and cut

On the **Simulate** step, playback stops at *Turn the stock over*
before the bottom side, and the **Bottom** view (key 9) shows the
underside. Check each program's Z range on the **Export** step against
your bits' cutting length: where the edge line climbs, one side cuts
much deeper.

**Export G-code** writes each side's programs as separate files,
`…-top-…` and `…-bottom-…`, listed in order with the turn between.

At the machine:

1. Clamp the stock over a board for the dowels. Fit the first bit and
   set work zero.
2. Run the alignment holes' Drill, take the holes into the board, and
   put in the dowels.
3. Run the top side's programs. Set Z zero with each new bit.
4. Stop the spindle. Turn the stock over the way the project says and
   put it back on the dowels. Do not touch X and Y zero.
5. Set Z zero on the face that is now up, and run the bottom side's
   programs.
6. With the machine stopped, saw through the tabs and sand the stubs.

Air-cut the first program of each side
([Safety](safety.md#before-every-cut)).

## If something goes wrong

| You see | What to do |
| --- | --- |
| A step all round the edge line | Z zero was set on another surface. Set it on the face that is up, with the bit you cut with |
| A step along one side, or one that grows end to end | The stock moved. Use alignment holes with close-fitting dowels, and keep X and Y zero |
| The bottom side cuts in the wrong place | Turn the stock the way the Stock step says, and never reset X and Y |
| A fin round the edge | Sand it, or raise *Past the edge line* on both finishes |
| "would leave … loose" | Add tabs to the model, or a negative *Past the edge line* |

## From the command line

Each control above has a command that makes the same change:

| In the app | Command |
| --- | --- |
| **Sides**, **Turned over** | `dreamcarve sides set <dcv> two --flip left-to-right` |
| **Centre in thickness** | `dreamcarve model set <dcv> <model> --centre` |
| **Add alignment holes** | `dreamcarve sides holes <dcv> --diameter <MM>` |
| **Copy to the other side** | `dreamcarve sides copy <dcv> <op>` |
| Model tabs | `dreamcarve tabs add <dcv> <shape> --at <X,Y>` |
| Export one side | `dreamcarve export <dcv> --side top` |

No command adds an operation: add it in the app or in the project file.
The fields, options, rules and messages are in the
[Two-sided machining reference](../reference/two-sided.md).
