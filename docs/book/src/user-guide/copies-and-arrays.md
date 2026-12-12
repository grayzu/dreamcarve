# Copies, arrays and alignment

This chapter covers making more of a shape, and lining shapes up.

## Copies are cut as the original is

**Edit ▸ Duplicate** (**Ctrl+D**, **⌘D**) copies the selected shapes,
10 mm to the right and up. **Alt**-drag a shape to drag a copy out of
it, leaving the original where it was. The copy an Alt-drag leaves is
always a [linked copy](#linked-copies).

Every way of copying a shape (**Duplicate**, **Paste**, an **Alt**-drag,
an [array](#arrays) and a [mirror](placing-shapes.md#mirroring) that keeps
its original) gives copies that are cut as the shape they were copied
from:

- Each copy is added to every operation that cuts the original, after
  the shapes it cuts already. A shape in an Inlay's drawn boundary puts
  its copy in the boundary too.
- Each copy gets the original's [tabs](tabs.md), at the same places on
  its outline. In a two-sided project a copy of a model also gets its
  own [model tabs](two-sided.md#tabs-on-a-model), and Paste brings
  them into any two-sided project.

So a part with its Profile and its tabs, arrayed into a row of five,
is five parts ready to cut. The copies are made in one step, which one
**Undo** takes back. A copy of
[construction geometry](groups-and-construction.md#construction-geometry)
is construction geometry, and nothing cuts it.

## Linked copies

While **Linked Copies** is ticked, which it is until you change it, a
copy is a **linked copy**: the same shape placed again. An **Alt**-drag
always makes one, ticked or not. Linked copies
change together. A change to any one of them is made to them all:

| A change to one copy | Is made to every copy |
| --- | --- |
| Its outline: a typed size, a [node edit](editing-nodes.md), a fillet | Yes |
| A resize: **W** or **H** in Properties, or a handle drag | Yes, each copy about its own middle or corner, the way it faces |
| Adding it to an operation, or taking it out | Yes |
| Placing, moving, resizing or deleting a [tab](tabs.md) on it | Yes, at the same place on each outline |
| **Construction** | Yes |
| Moving, turning or flipping it | No: each has its own place |
| Its name, eye, padlock and group | No |

That is what you want for four identical feet or a row of slots: one
edit changes them all, and the operations cut them all.

A resize reaches each copy in its own frame. A copy turned a quarter
turn grows upright when you make the original wider, and a mirrored copy
grows the other way; each keeps its place. A
[stretched rectangle, circle or slot](changing-shapes.md) changes the
sizes the copies share, so every copy gets the new width about its own
middle. If one of the copies is locked, the resize is refused and the
status bar names it.

In the Shapes list a linked copy has a small mark at the right of its
row.

### Where the option is

**Linked Copies** is one setting, kept between sessions, for
Duplicate, Paste, arrays and mirrors. It is in two places:

- the tool strip's **Sketch options** list ([The app](the-app.md));
- **Shape ▸ Linked Copies**, under **Make Unique**.

Untick it and each copy is a shape of its own: an edit to it changes
nothing else. It is still cut by the original's operations and has its
tabs.

The **Array** and **Mirror** tool bars have a **Linked Copies** choice
too, **Linked** or **Independent**, for that array or mirror alone. It
starts at the setting each time you open the tool, and changing it
leaves the setting as it was. So you can keep Linked Copies unticked
and still choose **Linked** for one array of parts that should change
together.

### Make Unique

To change one linked copy alone, select it and choose **Shape ▸ Make
Unique**. It gets an outline of its own. It keeps the operations that
cut it and its tabs, and from then on an edit to it, or to the others,
changes nothing else.

### Projects made before

A project from an earlier version opens as it was saved. If its linked
copies differ, for example one is in an operation and the other is not,
they stay that way until you change one of them in that respect: add
one to an operation, and the others take its operations; move a tab on
one, and the others take its tabs.

## Cut, copy and paste

**Edit ▸ Cut**, **Copy** and **Paste** (**Ctrl+X**, **C**, **V**; **⌘**
on a Mac) work on the selected shapes.

- **Paste** puts the copies under the pointer when it is over the
  Viewport. Otherwise it puts them 10 mm from the originals, and 10 mm
  further each time.
- Pasted shapes are cut by the operations that cut what you copied, with
  its tabs, and are linked copies while **Linked Copies** is ticked.
  What you cut pastes back into its operations.
- The clipboard is the app's. It survives opening another project in
  the same window, so you can carry shapes from one project to another.
  Pasted into another project, they are shapes of their own, cut by
  nothing until you add them to an operation there.

A right-click on a shape opens the same menu as its row in the Shapes
list, with Cut, Copy, Paste, Duplicate and Delete in it.

## Arrays

**Array** makes copies in a pattern. Select what to copy, then click
**Array** in the tool strip at the Viewport's left (the copy tools
button, with **Mirror** in its list; it is grayed until something is
selected), or choose **Arrange ▸ Array…**, or **Array…**
in the menu a right-click on a shape opens. Set the values in the tool
bar, and click **Done**.
The copies are previewed as you type.

![Arrange ▸ Array… on a screw hole: Kind Grid, Columns 2, Rows 2, Spacing Pitch, Spacing X 144, Spacing Y 64, and the three copies previewed at the plate's other corners](../quick-start/figures/app/design-13-array-holes.png)

A **Grid** is rows and columns:

| Setting | What it is |
| --- | --- |
| **Columns**, **Rows** | How many across and up, the selection among them |
| **Spacing** | **Gap**: from one copy's side to the next copy's near side. **Pitch**: from one copy to the same point of the next. |
| **Spacing X**, **Spacing Y** | The spacing across and up. A negative spacing goes left or down. |

A **Circular** array is copies round a center:

| Setting | What it is |
| --- | --- |
| **Count** | How many, the selection among them |
| The center | Click it on the Viewport, where it snaps, or type its **X** and **Y** |
| **Angle** | The angle the copies are spread over; 360 is all the way round, counterclockwise |
| **Copies** | **Turn** each copy to face the center as the selection does, or **Keep upright** |

The selection is the first of the array and stays where it is. The
copies are cut as it is, with its tabs, and filed with it in a
[group](groups-and-construction.md#groups) named `<name> array`. The
tool bar's **Linked Copies** chooses, for this array, whether they are
**Linked** copies of it or **Independent** shapes; it starts at the
setting in Sketch options ([Linked copies](#linked-copies)).

An array is not remembered as an array. Once made, it is copies: to
change the spacing, undo and make it again, or move the copies.

## Align

Select shapes, and the **Properties** panel has an **Align** row under
the placement fields. **Arrange ▸ Align** has the same commands.

![A shape's Properties, with the six Align buttons under X, Y, W and H](../quick-start/figures/app/design-16-slot-properties.png)

| Command | Moves each shape so that |
| --- | --- |
| **Left**, **Center**, **Right** | Its left side, middle or right side meets the selection's |
| **Top**, **Middle**, **Bottom** | Its top, middle or bottom meets the selection's |

- With **one** shape selected, it aligns to the **stock**. **Center**
  and then **Middle** put a shape in the middle of the board.
- With several selected, turn **To stock** on to align them to the
  stock and not to each other.
- A locked shape does not move, but the others can be aligned to it.

## Distribute

With three shapes or more selected, **Distribute** spaces them evenly
between the two outermost, **Horizontally** or **Vertically**, by equal
gaps or by equal distances between centers.
