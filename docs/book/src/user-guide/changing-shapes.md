# Changing shapes

The **Shape** menu makes new outlines from the ones you have: a border
round a shape, two shapes made one, a hole taken out of another shape,
a corner rounded or cut off. The **Trim** tool cuts outlines where they
cross.

Each of these is also in the tool strip at the Viewport's left, in five
groups like the drawing tools: **Weld**, **Subtract** and **Intersect**
(with the **Keep Tool Shapes** box under them); **Chamfer** and
**Fillet**; **Array** and **Mirror**; **Join**, **Trim** and **Repair
Outline**; and **Offset**. A group's button shows the command of the
group you used last; the small triangle at its corner means it holds
more, listed beside it when you click. A click on a button whose
command takes values in the tool bar (Chamfer, Fillet, Array, Mirror,
Join, Trim, Offset) also starts that command. **Weld**, **Subtract**,
**Intersect** and **Repair Outline** change the selection at once, so
a click on their button only opens the list: choose the one you want
there. A command with too little
selected is dimmed, and its tooltip says what it needs: **Weld**,
**Subtract**, **Intersect** and **Join** need two shapes selected;
**Offset**, **Array**, **Mirror** and **Repair Outline** need one;
**Chamfer**, **Fillet** and **Trim** pick on the Viewport and need
none. When the command a group's button shows cannot act yet, a click
opens its list, where you can choose another.

The commands that need a value, **Offset…**, **Fillet or Chamfer
Corners…** and **Join…**, take it in the
[tool bar](drawing-shapes.md#the-tool-bar): select the shapes, choose
the command, set the value, and click **Done** or press Enter.
**Escape** leaves with nothing changed.

## Offset

**Shape ▸ Offset…** (**Shift+O**, or **Offset** in the tool strip)
makes an outline a set distance from a shape: a border, a recess a little larger than a part, a line to engrave
beside an edge.

![Shape ▸ Offset… on the plate: Distance, Side with Inward chosen, Original with Keep chosen, and the offset outline previewed inside the plate](figures/app/draw-offset.png)

| Setting | What it is |
| --- | --- |
| **Distance** | How far from the shape |
| **Side** | **Outward**, **Inward** or **Both**. An open path has **Left** and **Right**, as seen along the direction it was drawn. |
| **Original** | **Keep** it, or **Replace** it with the offset |

The result is previewed as you change the values. Arcs stay arcs, and
an outside corner is rounded, as a toolpath is. A shape with a hole
grows outward while its hole shrinks.

Each selected shape is offset on its own. The new shapes are named
`<name> offset`. An inward offset by more than half a shape's width
leaves nothing, and the status bar says so.

## Weld, Subtract and Intersect

Select two or more **closed** shapes and choose from the **Shape**
menu:

| Command | Result |
| --- | --- |
| **Weld** | One shape covering everything the selected shapes cover |
| **Subtract** | The first shape you selected, with the others taken out of it |
| **Intersect** | Only what all the selected shapes share |

The result takes the place of the shapes it was made from. It is a new
path, named for the first shape, and an operation that cut the first
shape cuts the result.

Notes:

- The order you select in matters to **Subtract**: the first shape is
  the one that is kept.
- Curved edges stay curved. Where the result follows an arc of a shape
  it was made from, it has that arc, on the same centre and radius, so
  two welded circles are four nodes and four arcs, easy to edit in
  **Edit nodes**. A node is added only where the shapes cross; the
  circles' own nodes that are left are kept. An ellipse is made of arcs
  too, pairs of them meeting smoothly, so two welded ellipses are a few
  dozen arcs with corners only where they cross, ready for
  [Fillet or Chamfer Corners…](#fillet-and-chamfer-corners).
- If the first shape you selected was stretched more one way than the
  other, its curves cannot stay arcs: they come out as short straight
  pieces within the project's flatten tolerance. The program still has
  arcs where they fit.
- Welded shapes that do not touch become one shape with several
  outlines.
- When there would be nothing left, nothing changes and the status bar
  says why.

Lettering whose letters overlap is a common use of **Weld**: script
letters imported as separate outlines carve as one once they are welded.

### Keeping the tool shapes

To use a shape as a tool and keep it, tick **Shape ▸ Keep Tool
Shapes**, under the three commands. With it ticked, **Weld**,
**Subtract** and **Intersect** replace only the **first** shape you
selected; the others stay where they are, unchanged, and the
operations that cut them still do. Subtract a circle from a plate this
way and you have the plate with a hole and the circle, to cut a plug
that fits it.

The box is remembered from one session to the next. It also applies
to the tool strip's Weld, Subtract and Intersect, and is at the foot of
their list there too, and in the strip's **Sketch options**
([The app](the-app.md)). Ticking it leaves the menu or list open. The first shape is always the
one replaced: to keep it too, copy it first (**Edit ▸ Copy**, then
**Paste**) and select the copy first.

## Trim

Choose **Trim** from the tool strip's path tools (the button with
**Join**, **Trim** and **Repair Outline**). Move the pointer over an
outline: the part under the pointer, between the two nearest crossings,
is highlighted. Click to remove it.

- A closed outline opens. An open one gets shorter, or becomes two
  shapes when you take a piece from its middle.
- An outline that nothing crosses has no part to trim, and the status
  bar says *Nothing crosses this outline*.
- A shape that keeps its sizes becomes a path when it is trimmed.

**Escape** puts the tool down.

## Join

A path drawn from the end of another is joined to it as it is drawn
([Carrying a path on](drawing-shapes.md#carrying-a-path-on)). For
paths already apart, **Shape ▸ Join…** (**Ctrl+J**, **⌘J**) makes one
path of open paths whose ends meet. Ends within the **Tolerance**, 0.1 mm at first, are
joined, with a straight piece across any gap. A chain whose two ends
meet becomes a closed outline.

This is what the DXF importer does to a file's loose lines when you
import it. Use it when a drawing arrives as pieces that should be one
outline: a Pocket and an Outside Profile need a closed one.

Paths that reach nothing are left alone, and the status bar counts
them.

## Repair Outline

An outline that crosses or touches itself cannot be cut: no bit can
follow it round, and the Warnings drawer says *the outline crosses
itself*. The Viewport marks where with a red ring, and a click on the
row in the drawer selects the shape and zooms to the spot.

**Shape ▸ Repair Outline** fixes the selected shapes:

- an outline that ends a hair's breadth short of where it began is
  closed on its start;
- a spike, where the line runs out and straight back on itself, goes;
- an outline that still crosses itself, such as a figure of eight, is
  untangled into the simple outlines it encloses.

Each shape keeps its name, its place and the operations that cut it, and
the repair is one step for **Undo**. Nothing moves further than the
project's flatten tolerance, 0.01 mm unless you changed it, except where
an outline really crosses itself.

Drawings imported now are closed and despiked this way as they come in,
so a drawing from Inkscape or a Cricut file seldom needs it; a project
made with an earlier version may.

## Fillet and chamfer corners

**Shape ▸ Fillet or Chamfer Corners…** rounds corners with an arc, or
cuts them off straight, on any shape. Choose it, then:

1. Point at a corner of any shape on the Viewport: a square marks it.
   Click to pick it. **Shift**-click to pick more, on the same shape or
   on others; click a picked corner to unpick it.
2. In the tool bar choose **Fillet** or **Chamfer**, and type the
   **Radius** of the fillet or the **Distance** of the chamfer, cut back
   the same distance along both sides. The shapes are previewed as they
   will be.
3. Click **Done** or press Enter. Every picked corner is cut in one step
   for **Undo**.

To round every corner of some shapes, the way an inside pocket is made
ready for a round bit, select the shapes first: the tool starts with
**Corners** set to **All of selected**. An inside corner rounded to at
least the radius of your bit is one the bit can follow without a
[dogbone](pocket.md).

Notes:

- A shape that keeps its sizes, such as a rectangle or a polygon,
  becomes a plain path when a corner of it is cut, as it does when you
  trim it. To round or chamfer all four corners of a rectangle and keep
  its sizes, use its own **Corners** in Properties instead.
- A corner between straight lines, between a line and an arc, or
  between two arcs can be cut: the corners where two welded circles
  cross, for example. An arc that is cut keeps its centre and radius. A
  chamfer's **Distance** is measured along each side, round an arc
  rather than straight across.
- A side runs on to the next corner. Where lines and arcs meet smoothly,
  with no corner between them, as the arcs of an ellipse do, a fillet or
  chamfer carries on round them, so the corner where two welded ellipses
  cross takes a fillet as large as the ovals allow, not one held to the
  short arc next to the corner. Points where a shape goes on smoothly,
  such as round an ellipse, are not corners and are not offered.
- A corner on a curve (a smooth curve drawn with the Spline tool, or
  one made curved in **Edit nodes**) cannot be cut yet, nor can a
  corner whose sides are too short for the size. Point at one and its
  square is grey, not highlighted; the tool bar and the status bar say
  why, for example *A 5 mm fillet is too large for this corner: its
  sides are 4 mm and 4 mm long, and it takes less than 4 mm*. Clicking
  it does not pick it.
- If you make the size larger after picking, a picked corner it no
  longer fits stays picked but turns grey, and the tool bar says how
  many and why where **Done** was. Make the size smaller, or click the
  corner to unpick it.
- With **All of selected**, corners that cannot be cut are skipped: the
  tool bar says how many and why before you click **Done**, and the
  others are cut.
- Open paths have corners too; their two ends are not corners.
- A [linked copy](copies-and-arrays.md#linked-copies) follows, since
  the copies are one shape placed several times. Use **Make Unique**
  first to change one copy alone.
- Operations that cut the shape still cut it, from the new outline.

**Escape** drops the corners you picked; a second **Escape** puts the
tool down. [Editing nodes](editing-nodes.md#fillet-and-chamfer) has
**Fillet** and **Chamfer** too, for the corners of the path you are
editing.

## Convert to Path

**Shape ▸ Convert to Path** turns a shape that keeps its sizes into a
plain path with the same outline. See
[Drawing shapes](drawing-shapes.md#shapes-that-keep-their-sizes).
