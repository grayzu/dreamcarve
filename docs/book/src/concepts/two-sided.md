# Two-sided machining

A router cuts from above. A part with shape on both faces, such as a
spoon, a handle or a bowl with a foot, needs the stock turned over once.
DreamCarve plans both halves of that job in one project, so the two
sides meet where they should and the part stays held until you cut it
free.

## Two sides, one stock

A project has one side, the **top side**, unless you choose two. With
two, the same stock is cut from its top face, turned over, and cut from
its other face: the **bottom side**.

The shapes, models and tools belong to the project, not to a side. A
model is one thing on both sides: move it while you look at the bottom
side and it moves on the top side too. Each **operation** belongs to one
side, and all of the top side's operations are cut before any of the
bottom side's.

On the bottom side, the Viewport shows the stock as it lies once turned
over. What you see there is what is cut there. A depth on the bottom
side is measured from the bottom face.

## The turn

The stock is turned over once, about one of its two center lines:

- **Left to right**: about the center line that runs front to back.
- **Front to back**: about the center line that runs left to right.

That line is the **flip line**. A point on it stays where it was; every
other point goes to its mirror image across it. So the bottom side is
the same part, seen mirrored in plan. Text drawn on the top side reads
backwards from the bottom.

<!-- TODO(diagram): the stock seen from above with the flip line dashed
down its middle; a curved arrow turning it left to right; a mark near
one corner and where it lands after the turn. -->

## Work zero stays put

Both sides are written from the same work zero. Set X and Y zero once,
with the first top-side program, and never touch them again. After the
turn, set Z zero again on the face that is now up.

So the stock must go back exactly where it was. **Alignment holes** do
that: pairs of holes, each the mirror of its partner across the flip
line, drilled through the stock from the top side. Dowels through them
into the board underneath put the stock back in place. A fence on two
sides of the stock works too. With work zero at the stock's center,
the turn leaves zero where it was, which makes it the easiest to keep.

## The model in the thickness

Both faces of a model are cut, so the model must lie wholly inside the
stock, with a millimeter or two of stock above and below.
**Center in thickness** leaves as much above as below: a spoon 22 mm
tall in 25 mm stock gets 1.5 mm on each face.

## The edge line

Round a model, each side cuts down to the **edge line**, and the two
meet there.

- On a **rounded edge** (a spoon, a lens), the edge line is the model's
  widest line, where the two faces meet.
- On an **upright wall**, it is the middle of the stock's thickness, so
  neither side cuts deeper than it has to. A wall wholly above or below
  the middle gets the end of the wall nearest the middle.

**Past the edge line** moves where each side stops. At 0 the sides meet
exactly, and a ball nose leaves a thin fin you can sand away. More than
0 overlaps the sides and leaves no fin. Less than 0 stops each side
short and leaves a band of stock between them: a **skin** that holds
the part.

<!-- TODO(diagram): a spoon in section, in the stock: the edge line at
its widest point; the top side's cut from above down to it, the bottom
side's from below up to it; a second sketch with a negative value and
the skin left between. -->

A heightmap has nothing under it, so seen from below it is its own flat
base, and it has no edge line.

## Twins

A two-sided job usually cuts the same way on both faces: a rough and a
finish from the top, and the same from the bottom. A **twin** is an
operation on the other side whose settings are kept equal to its own.
Change the stepover of one, and the other follows. Each twin keeps its
own name, on/off box, place in the list and tabs, and each is still cut
in its own side's programs.

A Profile or Pocket that should cut right through from both faces uses
the depth **To the middle**: half the thickness from each side, so the
two cuts meet.

Carving that has a reading direction, such as a V-Carve, an Engrave or
an Inlay, can be on either side but has no twin, since its twin would
carve the mirror image. A Photo V-Carve is cut from the top side only.

## Never loose

When both sides cut round a part, something must still join it to the
stock that stays clamped: **tabs**, or a skin. DreamCarve checks this
from the project before it writes anything, after every operation of
both sides in cut order. If nothing holds the part, the operation that
would free it shows an error, and nothing is exported for either side.
If only one place holds it, you get a warning: the part can swing.

A model cut from both sides needs **model tabs**: bridges of stock from
the model across the cut round it, centered on the edge line. They
belong to the model, not to a side, so the surface operations of both
sides leave them standing. A Profile's tabs do not survive surfacing
from both faces, because the other side cuts down through them; a
Profile or Pocket that crosses a model tab cuts it away.

DreamCarve never cuts the tabs or the part free. You saw through the
tabs by hand, with the machine stopped.

## What it means for you

- Set the thickness, then **Sides** and **Turned over** on the Stock
  step: [Two-sided machining](../user-guide/two-sided.md).
- Add alignment holes, and put work zero at the center if you can.
- Copy each top-side rough and finish to the other side as a twin.
- Give a model four tabs, spaced round it.
- Turn the stock the way the project says, and set only Z zero again.

## See also

- [Carve a spoon from both sides](../quick-start/spoon.md), a whole job.
- [Safety](../user-guide/safety.md#turning-the-stock-over), for what
  DreamCarve checks across the turn and what it cannot.
