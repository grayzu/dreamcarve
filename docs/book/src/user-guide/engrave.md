# Engrave

An **Engrave** follows lines with the center of the bit on the line: a
border, a signature, a guide line, the outline of a letter. It cuts open
paths as well as closed ones, and never offsets the path, so the groove
is centered on the line you drew. For lettering that grows wider where
the shape is wider, use a [V-Carve](v-carve.md) instead.

![The plaque's Border and squiggle Engrave in the Inspector: Targets 2 shapes, Tool 1/8 end mill (T2), Depth 1 mm; the Depth group open with Step-down 1 mm, Depth passes Even and Through-cut allowance 0 mm; the Strategy group open with Alternate direction unticked and Enter at and Leave at both Auto; the Order group open with Machining order Full depth first; and the Heights group open with Safe Z 15 mm; on the Viewport the red cut follows the border and the squiggle](figures/app/op-engrave.png)

## Add one

1. Select the lines on the **Design** step, closed or open.
2. On the **Operations** step, click **Add ▸ Engrave**. Engrave is one
   of the two kinds the menu offers for an open path; the other is a
   [Profile](profile.md).
3. Choose the **Tool**. Any bit will do: a V-bit, an engraving bit, a
   ball nose or an end mill.
4. Set the **Depth**. It says **Required** until you do.

An Engrave comes straight down at the start of each line, cuts along
it, and lifts at the end. It has no ramp and no tabs; for a cut along an
open path that needs either, use a Profile cut **On line**.

## Settings that matter

- **Depth**: how deep the groove is, from the stock top.
- **Step-down** (Depth group): the most cut in one pass. Leave it empty
  for the tool's. A deep groove takes several passes.
- **Alternate direction** (Strategy group): cuts an open path's passes
  back and forth, so the bit goes straight down where the last pass
  ended instead of lifting and going back. The groove is the same.
- **Enter at** and **Leave at** (Strategy group): where the bit goes
  into each line and comes out. See [Move the plunge mark](#move-the-plunge-mark).

## With a V-bit

With a V-bit the groove gets wider as it gets deeper: a 60° V-bit 1 mm
deep cuts a groove 1.15 mm wide; a 90° V-bit, 2 mm wide. Choose the
depth for the width you want.

A V-bit can only cut as deep as its cone is tall. Below that the
straight shank cuts, and the walls are no longer V-shaped, so DreamCarve
warns you. Use a shallower depth or a wider bit.

## Move the plunge mark

A line is normally entered at one end and left at the other, and the
plunge leaves its mark there. **Enter at** and **Leave at** move those
two points along the line. Each is one of:

- **Auto**: an end of the line.
- **Percentage along**: that share of the line's length from its first
  point.
- **From the start** or **From the end**: that distance along the line.
- **Near a point**: the point of the line nearest one you choose. Click
  **Pick on the view** beside **Enter on the view** (or **Leave on the
  view**), then click the Viewport.

The whole line is still cut: the bit cuts out to one end and back along
the rest. With several lines in one Engrave, the point applies to each,
at the same share or distance along each. Turn on **Start points** in
the Viewport's **Layers** to see where each cut begins.

While **Enter at** or **Leave at** is set, every pass lifts at the exit
and comes back to the entry, so **Alternate direction** is not shown.

## Check it

The Viewport shows the cut along each line in the operation's color.
The messages you are most likely to see:

- The V-bit's cone is shorter than the depth: use a shallower depth or
  a wider bit.
- A distance is longer than a line: the bit enters or leaves at that
  line's far end, and still cuts it whole. Use a percentage for lines of
  different lengths.
- A path has fewer than two distinct points: there is nothing to trace.
  Delete it from the drawing.

An Engrave cuts every line as drawn, so lines that cross or meet, as in
lettering or a border, are never reported as too close.

## From the command line

No command adds an Engrave: add it in the app, or by hand in the
project file.

| In the app | Command |
| --- | --- |
| See the toolpath | `dreamcarve check <dcv> --preview <svg>` |
| **Export G-code** | `dreamcarve export <dcv>` |

Every setting, with its file key, how the lines are cut, and every
message, is in the [Engrave settings](../reference/operations/engrave.md)
reference.
