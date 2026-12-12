# Placing shapes

DreamCarve does not draw, but it does let you put what you imported where
you want it on the stock. This is the **Design** step's work: select
shapes, move, resize, rotate and flip them, copy them, hide and lock
them, and delete the ones you do not want cut.

The examples in this chapter use the plaque of the
[app quick start](../quick-start/app.md#the-plaque-a-second-tool): a
170 × 120 mm stock, and a 30 mm square whose center is at X 85, Y 33
(its bottom-left corner at X 70, Y 18).

## The Design step

The step panel lists what the project holds, in three sections.
**Shapes** has a row for each outline of the drawing, **Tabs** lists the
[placed tabs](tabs.md#in-the-app), and **Pictures** the
[pictures](importing.md#a-picture-on-the-stock).

![The Design step's list on the plaque with a copy of the square: an eye at the left of each row, crossed out on the island; a padlock on "square (2)", whose row is selected; a glyph for a closed outline, a circle or an open path; the name; a linked-copy mark on "square" and "square (2)"; and the number of operations that cut each shape](figures/app/place-list.png)

From the left, a shape's row has:

- An **eye**. Click it to hide the shape, and again to show it.
- A **padlock**, drawn only while the shape is locked or the pointer is
  on the row. Click it to lock or unlock the shape.
- A **glyph** for what the shape is: a closed outline, a circle, or an
  open path (a line that does not close; an Engrave, or a Profile on the
  line, can cut it).
- The **name**.
- A **linked-copy mark**, on a row that shares its outline with another
  row.
- The number of operations that cut the shape. Hold the pointer on it to
  see their names.

The eye and the padlock in a section's header act on every row of the
section.

## Selecting

Click a row, or click the shape on the Viewport. Shift-click adds to the
selection; Ctrl-click (⌘-click on macOS) adds a shape or takes it out. A
drag on empty stock draws a box and selects every shape it touches, and
so does a drag that starts inside a shape that is not selected, away from
its outline: you can box the holes inside a board without moving the
board.
Ctrl A (⌘A) selects every visible shape, and every visible picture that
is not locked; Escape clears the selection.
[The app](the-app.md#selecting) has the full rules, and
[Shapes and pictures together](#shapes-and-pictures-together) what you
can do with both selected.

A selected shape is drawn in the accent color inside a box with a handle
at each corner and one more above it, and the **Inspector** opens at the
right with the selection's **Properties**:

![The plaque with the square selected: a box round it on the Viewport with a handle at each corner and a round handle above; in the Inspector, "Properties · square", the Arrange buttons, the heading "Path", X 85 mm, Y 33 mm, W 30 mm, H 30 mm with a link between W and H, and "Targeted by: Square recess"](figures/app/place-selected.png)

| Field | What it is |
| --- | --- |
| The heading | What the shape is: **Rectangle**, **Circle**, **Hexagon**, **Text** and the other [shapes that keep their sizes](drawing-shapes.md#shapes-that-keep-their-sizes); **Line**, **Arc** or **Spline** for one open path drawn all of lines, arcs or curves; **Path** for any other path, such as an imported outline or a converted shape. Several shapes are headed with the kind they share (**Rectangles**), the family (**Polygons**, **Paths**), or **Mixed shapes** |
| **X**, **Y** | Where the selection's [origin](#the-origin) is, measured from the stock's bottom-left corner: the middle of its box, until you choose another of the nine points |
| **W**, **H** | The box's width (along X) and height (along Y) |
| The link beside W and H | **Keep proportions**. Closed, typing one of W and H changes the other to match. Click it to open it |
| **Targeted by** | The operations that cut the selection |

With several shapes selected the fields describe the box round all of
them, and the shapes move and turn together as one.

The buttons in the Inspector's header are the **Arrange** group: rotate,
flip horizontal and flip vertical. The **Arrange** menu has the same
commands.

## Moving

- **Drag** the shape on the Viewport: a selected shape from anywhere on
  it, one that is not selected by its outline. The status bar shows how
  far it has traveled, and the shape moves when you let go.
- Press an **arrow key** to nudge it 1 mm. With Shift held a nudge is
  10 mm; with Alt (⌥ on macOS), 0.1 mm. The arrows nudge while nothing
  else has the keyboard: not while you are typing in a field, and not
  after Tab has taken the focus to a list, where they move between rows.
- Type **X** or **Y**. Typing 95 into X moves the square 10 mm to the
  right: its center goes to 95.
- **Arrange ▸ Center on Stock** puts the middle of the selection's box
  on the middle of the stock. The square goes to X 85, Y 60.

To make the stock fit the shapes instead, use **Fit to shapes** on the
[Stock step](stock-and-origin.md#fit-to-shapes).

## Shapes and pictures together

A selection can hold shapes and [pictures](images.md) at once. Shift-click
or Ctrl-click (⌘-click) a picture to add it to the shapes selected, or a
shape to add it to the pictures, on the Viewport or in the step panel's
lists. A box drawn on the Viewport takes the shapes and the pictures it
touches together, and Ctrl A takes every visible shape and picture. A
locked picture is left out of all three: it is a backdrop to draw over
([Tracing a picture](tracing.md)), and its row still selects it.

With both selected:

- **Drag** any of them, or press an **arrow key**, and they all move by
  the same distance, as one step for Undo.
- Type **X** or **Y** in the Inspector: they say where the
  [origin](#the-origin) of the box round all of them is, and typing one
  moves them all.
- **W** and **H** show the size of that box but cannot be typed. A
  picture keeps its proportions and is resized about its own center, so
  shapes and pictures cannot be scaled as one; select only the shapes to
  scale them, or one picture to resize it. There are no corner handles
  on the Viewport either.
- **Rotate** and the flips are grayed out, since a picture cannot turn.
  **Center on Stock**, **Align** and **Distribute** work, each picture
  moving by its own outline as a shape does.
- **Delete**, **Hide** (H), **Show** (Shift H) and **Lock** (L) act on
  all of them, as one step for Undo. Duplicate, Cut, Copy and Group act
  on the shapes, as a picture has none of them.

If a shape or a picture in the selection is locked, nothing moves and
the status bar names it.

## The origin

A resize, a turn and a flip are each made about one point of the
selection's box, its **origin**. That point stays where it is and the
rest of the selection moves round it.

The origin is the center of the box until you choose another. The
**Origin** row of the Properties panel has nine dots, laid out as the
box is: its four corners, the middles of its four sides and its center.
Click one to make it the origin. The Viewport marks it on the
selection with a small ring.

- With the origin at the **center**, typing a larger W grows the shape
  to the left and to the right alike.
- With the origin at the **bottom-left corner**, the same W grows it to
  the right only, and a quarter turn swings it round that corner.

**X** and **Y** are the origin's too. With the center chosen they say
where the middle of the box is, and typing X 50 puts the middle at 50;
choose the bottom-left dot and they are that corner's, as in most drawing
programs.

The origin is a setting of the app. It stays as you set it for whatever
you select next, and it is not saved with the project.

## Resizing

A shape is resized about its [origin](#the-origin): the center of its
box, unless you chose another point.

- Type **W** or **H**. With the link closed, typing 20 into W makes the
  30 mm square 20 × 20 mm, still centered at X 85, Y 33. With the link open, typing 40
  into H leaves W at 30.
- **Type 0 into H to lay a line level**, or into **W** to stand it
  upright. A line drawn a little askew has a small height; 0 puts its
  ends on one horizontal, through the origin, and leaves its width as
  it was, whatever the link says. This is for one open path of straight
  pieces at a time: a closed shape cannot have no height, and a line
  that would be left with no length is refused.
- **Drag a corner handle.** The shape keeps its proportions while the
  link is closed. Hold Alt (⌥) while you drag to stretch it freely. The
  origin stays where it is; a corner that is itself the origin resizes
  the shape from the opposite corner.
- **Drag a side handle**, the one at the middle of a side, to stretch
  the shape one way. That side follows the pointer and the opposite
  side stays where it is, whatever the link and the origin say. A side
  too short on screen to carry a handle has none: zoom in.

A [linked copy](copies-and-arrays.md#linked-copies) resizes with its
others, each about its own counterpart of the origin and the way it
faces.

Resizing changes what is cut: a 20 mm square pocket is a different
pocket. A circle stretched with the link open is no longer a circle, so a
Drill or a Bore skips it, with a warning.

## Rotating

- Click **Rotate 90° clockwise**, the first Arrange button, or press R.
  Shift R turns the other way.
- Click the arrow beside that button, or choose **Arrange ▸ Rotate…**,
  to type an **Angle** in degrees. A positive angle turns counterclockwise.
  Press Enter or click **Rotate**.

  ![The Rotate popover under the Arrange buttons: an Angle field holding 30, and a Rotate button](figures/app/place-rotate.png)

- **Drag the round handle** above the box. Hold Shift to turn in steps of
  15°.

The selection turns about its [origin](#the-origin). After a turn that is
not a multiple of 90°, W and H are the size of the box round the turned
shape: the square turned by 30° reads 40.9808 × 40.9808 mm.

## Flipping

**Flip horizontal** mirrors the selection left to right, and **Flip
vertical** top to bottom, each about its [origin](#the-origin): with the
origin on the left side, Flip horizontal lays the shape over to the left
of where it was. The keys are
Ctrl Shift H and Ctrl Shift V (⇧⌘H and ⇧⌘V on macOS).

Flip lettering only when you mean to: mirrored text cuts mirrored. An
[Inlay](inlay.md) mirrors its own male board; you do not flip anything
for it.

## Mirroring

**Arrange ▸ Mirror…** mirrors the selection about a line you give. It
is how you draw half of a symmetric design and make the other half.

1. Select the shapes and choose **Arrange ▸ Mirror…**. The tool bar
   shows Mirror.
2. Click two points on the Viewport: the line runs through both. Each
   click snaps as any point does, so a line through two nodes of a
   shape, the center of a circle, the middle of the stock or a grid
   point is easy to hit. After the first click the mirrored shapes and
   the line follow the pointer; the second click mirrors.

For the common cases there are two buttons in the bar. **Vertical**
mirrors left to right about the upright line through the selection's
[origin](#the-origin), and **Horizontal** top to bottom about the level
one, at once. With the origin on the right side, Vertical lays the
mirrored half against the selection's right edge.

To give the line by numbers, type **X** and **Y** for a point it runs
through, measured from the origin of the project, and an **Angle** in
degrees, counterclockwise from +X: 90 is upright, 0 is level. Press Enter
or click **Done**. With only the Angle typed, one click on the Viewport
gives the point and mirrors.

![The Mirror tool bar over the plaque: Original Keep, X 110, Y 15, Angle 90, the Vertical and Horizontal buttons and Done; on the Viewport a dashed upright line right of the square, and the mirrored square previewed on its other side](figures/app/place-mirror.png)

**Original** chooses what happens to the shapes you selected:

- **Keep** (the first time) leaves them where they are and adds the
  mirrored shapes as new copies, named as Duplicate names them
  (`square (2)`) and selected. They are in the same groups. Like any
  [copy](#copies), they are cut by the operations that cut the
  originals and have their tabs. While Keep is chosen the tool bar also
  has **Linked Copies**: **Linked** makes them linked copies,
  **Independent** shapes of their own. It starts at the Linked Copies
  setting of Sketch options and is for this mirror alone
  ([Linked copies](copies-and-arrays.md#linked-copies)).
- **Move** mirrors the shapes themselves.

The choice stays for the next mirror while the app runs. Escape takes
back the first point, and a second Escape leaves the tool with nothing
changed.

A mirror keeps a shape what it was: an arc stays an arc, turning the
other way, and a rectangle, a circle or a text keeps its sizes. A
mirrored linked copy is still linked to the others. Locked shapes stay
where they are and the status bar names them (`“square (2)” is locked,
so it was not mirrored`). Pictures do not mirror: with a picture
selected, Mirror… is grayed, as the flips are.

## Renaming

Double-click a shape's name in the list, or select the shape and press
F2. Type the new name and press Enter; Escape keeps the old one. The
name is what the Design step, the Warnings drawer and an operation's
**Targets** row call the shape. It does not appear in the G-code.

## Hiding and locking

**Hide** a shape (its eye, or H with it selected) to get it out of the
way. A hidden shape is not drawn and cannot be selected on the Viewport,
and **Fit to shapes** ignores it. Shift H shows the selected shapes
again.

**Lock** a shape (its padlock, or L with it selected) so that it cannot
be moved by accident. A locked shape can still be selected, and its
Properties say why the fields are off:

![The copy of the square, locked and selected: gray handles and a small padlock on the Viewport; in the Inspector the X, Y, W and H fields are read-only over the note "Locked: cannot be moved or resized. Operations still cut it." and an Unlock button, and the Arrange buttons are grayed](figures/app/place-locked.png)

A drag or a nudge of a locked shape does nothing, and the status bar says
`shape “square (2)” is locked`. **Unlock**, or L again, unlocks it.

With some of the selected shapes locked, a drag or a nudge moves none of
them. The Arrange commands turn, flip or center the ones that are not
locked, and the status bar names the rest: `“square (2)” is locked, so it
stayed where it was`.

> Hiding and locking are for your convenience only. **Neither changes a
> cut.** An operation still cuts a shape it targets when the shape is
> hidden or locked. To stop a shape being cut, take it out of the
> operation's targets, turn the operation off, or delete the shape.

## Copies

**Edit ▸ Duplicate** (Ctrl D, ⌘D on macOS) makes a copy of each selected
shape, 10 mm to the right and 10 mm up, and selects it. The copy of
`square` is named `square (2)`.

The copy is cut as the original is: every operation that cuts the
original cuts it too, so its row counts the same operations, and it has
the original's tabs.

While **Linked Copies** is ticked, as it is until you untick it, the
copy is a **linked copy**: it shares its outline with the original, and
both rows carry the linked-copy mark. A resize, a change to the
operations that cut it, its tabs or **Construction** is made to both.
Each has its own place, rotation, name, eye and padlock, so you can move
and turn one without the other
([Linked copies](copies-and-arrays.md#linked-copies)).

To change one copy without the others, choose **Shape ▸ Make Unique**.
**Alt**-drag a shape to drag a linked copy out of it, whether Linked
Copies is ticked or not. Cut, copy and
paste, copies in rows and rings, and **Align** and **Distribute**, which
line shapes up with each other or with the stock, are in
[Copies, arrays and alignment](copies-and-arrays.md).

A copy 10 mm from its original lies over it, unless the shape is smaller
than that. The app says so while it does. Because the copy is cut by
the same operations, two outlines one operation cuts that cross are an
error, which the Warnings drawer names (*shapes `square` … and
`square (2)` … cross each other*), with a red dot on the Design step;
a `shapes_overlap` warning lists it with any other shape it lies over.
Drag the copy clear of the original and both go
([Warnings](warnings.md#what-the-drawing-holds)).

## Deleting

Select the shapes and press Delete or Backspace, or choose **Edit ▸
Delete**.

Deleting a shape also takes it out of every operation that cut it, and
deletes the tabs placed on it. An operation left with nothing to cut
stays in the list, and is an error that stops export until you give it
shapes, turn it off or delete it:

```text
error: operation `Square recess` (`op4`) is enabled but has no targets, so it would cut nothing; add targets or disable it
```

## The row's menu

Right-click a row for the same commands in one place:

![The menu of the pocket's row: Rename, Hide, Lock, Duplicate, Delete, Zoom to, and Add operation with an arrow](figures/app/place-menu.png)

**Zoom to** fits the Viewport to the shape. **Add operation** opens the
Operations step's **Add** menu for it. While an operation is selected on
the Operations step, the menu also offers to add the shape to that
operation's targets or to remove it from them.

Right-clicking a row that is part of the selection acts on the whole
selection.

## Undo

Every change in this chapter is one step for **Undo** (Ctrl Z, ⌘Z on
macOS), and the **Edit** menu names the step it would take back:

| You did | The Edit menu says |
| --- | --- |
| Dragged, nudged or typed X or Y | *Undo Move “square”* |
| Typed W or H, or dragged a corner | *Undo Scale “square”* |
| Clicked Rotate 90° clockwise | *Undo Rotate “square” 90° clockwise* |
| Typed an angle of 30 | *Undo Rotate “square” 30° counterclockwise* |
| Flipped it | *Undo Flip “square” horizontally* |
| Mirrored it, or two shapes | *Undo Mirror “square”*, *Undo Mirror 2 shapes* |
| Centered it | *Undo Center “square” on stock* |
| Duplicated it | *Undo Duplicate “square”* |
| Hid or locked it | *Undo Hide “square”*, *Undo Lock “square”* |
| Deleted it | *Undo Delete “square”* |

Undoing a delete puts the shape back into the operations that cut it.

## What a change does to the cut

The toolpaths follow the shapes. A moment after you move, resize, turn
or flip a shape, every operation that cuts it is worked out again, and
the status bar's estimated time follows.

A cut may not leave the stock. With the square moved to X 165, its pocket
runs past the stock's right edge, which is an error that stops export:

```text
error: operation `op4` cuts off the stock: 10.930 mm past the +X (right) edge
```

The **Stock** step is marked too, and says that a shape reaches past the
stock. Move the shape back, or make the stock fit with
[Fit to shapes](stock-and-origin.md#fit-to-shapes) if your material
really is that big.

Out there the square also lies across the plaque's outline. Shapes that
cross are a warning, `shapes_overlap`, which the drawer lists under the
error and which names the first pair; click its row to select the two.
It goes when the shapes no longer cross.

In the project file, each row of the list is an entry of
[`instances`](project-file.md#definitions-and-instances), and what this chapter changes
is its `transform`, `name`, `visible` and `locked`.
