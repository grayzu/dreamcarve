# Two-sided machining

Some parts have shape on both faces: a spoon, a handle, a bowl with a
foot, a plaque with a pocket on its back. DreamCarve cuts them from one
piece of stock in two goes. You cut the **top side**, turn the stock
over, put it back in the same place, and cut the **bottom side**. Tabs
hold the part until you cut it free by hand.

[Carve a spoon from both sides](../quick-start/spoon.md) walks through a
whole job; [Two-sided machining](../concepts/two-sided.md) explains why
it works. You need a board under the stock, and dowels (or a fence).

## Turn on two sides

On the **Stock** step, set the **Thickness** first: two sides need it.
Set **Sides** to **Two**. Then choose how you will turn the stock over:
**Left to right** (the default) or **Front to back**. The line it turns
about is the **flip line**.

![The Stock step of the two-sided spoon: Thickness 25, Sides Two (off, with the reason under it), Turned over Left to right with its diagram beside Front to back, the two lines on what stays put for work zero at the center, Hole diameter 6.35 mm with Add alignment holes, and on the Viewport the four holes near the corners](figures/app/two-sided-stock.png)

<!-- TODO(v0.7.1 pictures): retake two-sided-stock.png: it shows XY zero "Centre", which the app now spells "Center". -->

Under **Turned over**, the step says what must stay put for your work
zero. Work zero at the **Center** is the easiest to keep: the turn
leaves it where it was. Whatever you choose, set X and Y zero once and
never touch them again. Set Z zero again after the turn, on the face
that is then up.

## Center the model in the thickness

Both faces are cut, so a model must lie wholly inside the stock. Select
the model and click **Center in thickness** in its Properties: a spoon
22 mm tall in 25 mm stock then has 1.5 mm of stock above it and below.

## Alignment holes

Alignment holes put the stock back where it was: pairs of holes, each
the mirror image of the other across the flip line, with dowels through
them.

1. On the **Stock** step, type the **Hole diameter**: your dowel's.
2. Click **Add alignment holes**.

DreamCarve adds the holes and one top-side Drill for them, ordinary
circles and an ordinary Drill. Drag the Drill to the top of the list to
drill the holes first.

The Drill stops at the bottom of the stock. To take the holes into the
board underneath, run the Drill program and then, without moving the
stock, drill on through each hole with a hand drill. A fence on two
sides of the stock also works.

## Add the operations for each side

The **side switch**, **Top** and **Bottom**, says which side you are
looking at. It is beside the titles of the Operations, Simulate and
Export steps, and at the bottom right of the Viewport. On **Bottom**,
the Viewport shows the stock as it will lie once turned over: mirrored
across the dashed flip line. What you see there is what is cut there.

![The Design step on the Bottom side of the spoon: the stock in its cooler fill, mirrored end for end with the bowl on the right, the dashed flip line across the middle, the bottom side's toolpaths, and at the bottom right the chip "Bottom side · turned over left to right" beside the switch](figures/app/two-sided-bottom.png)

**Add** adds an operation to the side shown. The top side is always
cut first. A Photo V-Carve is cut from the top side only. Text drawn on
the top reads backwards from the bottom: to carve readable text on the
back, switch to **Bottom** and use **Arrange ▸ Flip Horizontal** (or
**Flip Vertical** for a stock turned front to back).

### Twins

A two-sided job usually cuts the same way on both faces: a rough and a
finish from the top, and the same from the bottom. A **twin** is an
operation on the other side whose settings are kept equal to its own.

- **Add ▸ Surface Rough on both sides** and **Surface Finish on both
  sides** add an operation and its twin together.
- To twin an operation you already have, right-click its row and choose
  **Copy to the other side**. When top-side surface operations have no
  twin, a note above the list offers **Add twins**.
- **Link to…** on a row's menu pairs two operations you already have;
  **Unlink** ends a link and keeps both.

Change either twin and the other follows, except its name, its on/off
box and its place in the list. Tabs belong to the shape, so both twins
leave the same tabs. A V-Carve, an Engrave or an
Inlay cannot have a twin: it would carve the mirror image.

<!-- TODO(v0.7.1 pictures): the Operations step on the Top side with a twin's row (link glyph, "bottom" after its name) and its editor's strip with Go to twin and Unlink; and a row's menu with Link to… open, each item's line saying what it changes. -->

To cut right through from both faces, give a Profile or a Pocket and
its twin the depth **To the middle** ([Depths](../concepts/depths.md)).
Copying a Through cut does this for you: the menu reads **Copy to the
other side, to the middle**, since a Through cut from the top would free
the part before the turn.

## The edge line

With the Boundary **To the model's edge** (the default), each side's
surface operations cut round the model down to its **edge line**, and
the two sides meet there. On a rounded edge that is the model's widest
line; beside an upright wall it is the middle of the stock.

### Past the edge line

**Past the edge line**, in the surface operation's **Boundary** group,
moves where each side stops:

| Value | Result |
| --- | --- |
| 0 | The sides meet exactly. A ball nose leaves a thin fin, which sands away |
| More than 0 | The sides overlap. A little more than the ball's radius on both finishes leaves no fin |
| Less than 0 | A band of stock, a **skin**, is left between the sides and holds the part |

Beside an upright wall, finish with a **Waterline** or turn on **After
roughing**: a **Parallel** finish leaves material at the foot of the
wall.

## Tabs on a drawn shape

After both sides are cut, tabs or a skin must still hold the part. A
drawn shape's tabs belong to the shape, not to a side. Each sits in the
middle of the stock's thickness, and the Profiles of both sides leave
it. Add them on the shape: [Tabs in a two-sided
project](tabs.md#tabs-in-a-two-sided-project).

With twin Profiles cut *To the middle*, the bridge each tab leaves is
its **Thickness**. The tab's panel says how thick, and which Profiles
leave it.

## Tabs on a model

A model's tabs are bridges of stock across the cut, which both sides
leave standing.

1. Select the model on the **Design** step.
2. Under **Tabs** in its Properties, set **Count** (4 is usual) and
   click **Add evenly**. Or click **Place tabs** and click the model's
   outline where each one goes.
3. Click a tab to set its **Width** and **Thickness**, or drag it along
   the outline.

![The spoon's four model tabs on the Top side: a bar across the cut at the tip of the bowl, at each side of the bowl and at the end of the handle](figures/app/two-sided-tabs-top.png)

Only the surface operations leave a model's tabs. A Profile round the
model, or a Pocket, Drill, Engrave or V-Carve across a tab's bar, does
not rise over it: if it would cut into the tab below its top, export
stops and names the operation and the tab
([safety rule 28](../reference/safety-rules.md)). Keep that cut above
the tab's top, cut round the model with surface operations, or move the
tab.
DreamCarve cannot tell whether your tabs are strong enough: keep them
thick and wide.

## What holds the part

Before every export DreamCarve checks that something still holds each
part after every operation of both sides. If nothing does, the
operation that would free it shows an error, *this cut would leave …
loose*, with **Place tabs**, and nothing is exported. If one tab alone
holds it, you get a warning: the part can swing. Once the project has
operations on both sides, drawn parts that a Profile or a Pocket cuts
round are checked too; for them **Place tabs** selects the shape and
takes the Tab tool.

## Check, export and cut

On the **Simulate** step, playback stops at *Turn the stock over*
before the bottom side, and the **Bottom** view (key 9) shows the
underside. On the **Export** step, check each program's Z range against
your bits' cutting length.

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
| A fin round the edge | Sand it, or raise **Past the edge line** on both finishes |
| A part refused as loose | Add tabs to the model or the shape, or a negative **Past the edge line** |

## From the command line

Each control above has a command that makes the same change:

| In the app | Command |
| --- | --- |
| **Sides**, **Turned over** | `dreamcarve sides set <dcv> two --flip left-to-right` |
| **Center in thickness** | `dreamcarve model set <dcv> <model> --center` |
| **Add alignment holes** | `dreamcarve sides holes <dcv> --diameter <MM>` |
| **Copy to the other side** | `dreamcarve sides copy <dcv> <op>` |
| **Link to…**, **Unlink** | `dreamcarve sides link <dcv> <op> <other>`, `dreamcarve sides unlink <dcv> <op>` |
| **Place tabs** on a model or a shape | `dreamcarve tabs add <dcv> <shape> --at <X,Y>` |
| **Add evenly** on a shape | `dreamcarve tabs place <dcv> <op> --count 4` |
| Export one side | `dreamcarve export <dcv> --side top` |

No command adds an operation: add it in the app or in the project file.
The fields, options, rules and messages are in the [Two-sided machining
reference](../reference/two-sided.md).
