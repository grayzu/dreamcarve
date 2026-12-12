# Stock, work zero and heights

Before DreamCarve can write a single move, it needs to know three
things: where the material is, where you will zero the machine, and how
high the bit may travel when it is not cutting. Those are the
**stock**, the **origin** (where **work zero** is) and the **heights**.
Every depth, every check and every number in the program is measured
from them.

## The stock is a box

DreamCarve sees your material as a box: a **width** along X (left to
right as you face the machine), a **height** along Y (front to back) and
a **thickness** along Z. On the Viewport it is the dashed rectangle.

The box is where the program expects material. Your real board can be
bigger, but it must not be smaller, and it must sit where the origin
says.

The thickness matters most. DreamCarve has no default thickness, and it
will not export until you type one, because every safety check on depth
rests on it: no cut may go below the bottom of the stock, except by the
**through-cut allowance** you set on an operation. If you type 12 mm and
your plywood is really 11.8 mm, a cut meant to stop at the bottom goes
0.2 mm into the spoilboard; type too much, and a cut-out is not cut
free. Measure the board.

<!-- TODO(diagram): the stock as a box, seen from the front-left
corner: X along the front edge, Y going back, Z up; the thickness
marked; the spoilboard under it; a through cut reaching the bottom and
the allowance below it. -->

## Work zero is where you touch off

A G-code program is a list of positions. The controller reads them
relative to **work zero**, the point you set on the machine before you
run the program. The project's **origin** says where on the stock that
point is, so DreamCarve can write the numbers to match.

- **XY zero** is a corner of the stock, its center, or a point you type.
- **Z zero** is the **Top** of the stock or its **Bottom**. With Top,
  the usual choice, you touch the bit off on the material and every cut
  has a negative Z. With Bottom, you touch off on the spoilboard beside
  the material, and the stock top is at Z equal to the thickness.

Changing the origin does not move the part. The shapes, the stock and
the toolpaths stay where they are; only the numbers in the program
change. That is why the origin in the project must be exactly the work
zero you set at the machine. Zero at the center when the project says
the front-left corner, and every move lands half a stock away.

Each bit is a different length in the collet, so set Z zero again with
every new bit, and keep X and Y zero. A two-sided project keeps one
origin for both sides: X and Y zero stay put through the turn, and Z
zero is set again on the face that is up (see [Two-sided
machining](two-sided.md)).

## Heights: how high the bit travels

Between cuts the bit lifts and moves through the air. Two kinds of
height say how high.

- **Safe Z** belongs to each operation: the height above the stock top
  at which the bit moves between that operation's cuts. A new operation
  gets 5 mm. Raise it above anything the bit crosses, such as a clamp
  inside the work area.
- **Clearance** belongs to the project, and is optional: a higher
  height for the moves between parts, between operations, at a tool
  change and at the end. Set, it must be at least every operation's
  safe Z.

Two more project heights are optional: a **tool-change machine Z**, a
lift in the machine's own coordinates before each tool change (on a
homed machine), and a **park point**, where the program leaves the bit
at the end.

## Depths are measured from the stock

An operation's depth is measured down from the face it is cut from:
the stock top, or for the bottom side of a two-sided job, the bottom
face. A depth can be a number, or one of three choices that follow the
thickness:

- **Through**: the whole thickness, and on by the through-cut allowance.
- **Leave at the bottom**: stop a set distance above the far face,
  leaving a skin.
- **To the middle**: half the thickness and past it by the allowance,
  so a cut from each side of a two-sided job meets in the middle.

These three are worked out from the thickness each time they are read.
Measure the board again, type the new thickness, and every such depth
moves with it. A typed number does not; when you change the thickness,
the Stock step lists each typed depth that no longer goes through, and
offers to make it Through.

Models have heights of their own: where their top sits below the stock
top. [Models and heightmaps](models-and-heightmaps.md) explains them.

## What it means for you

- Measure the stock's thickness and type it in before anything else:
  [Stock, origin and heights](../user-guide/stock-and-origin.md).
- Choose the origin you will really zero at, and zero there with each
  bit.
- Use **Through** for a cut-out, so it follows the board you measured.
- Raise safe Z above your clamps, or keep the clamps outside the area
  the program prints.
- Air-cut a new program before you cut wood: [Safety](../user-guide/safety.md#before-every-cut).

## See also

- [Stock, origin and heights](../user-guide/stock-and-origin.md), the
  task in the app.
- [Operations in the app](../user-guide/operations.md#depth-a-number-through-leave-or-to-the-middle),
  for setting a depth.
- [The project file](../user-guide/project-file.md#stock), for the
  fields.
