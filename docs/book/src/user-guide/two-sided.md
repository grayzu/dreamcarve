# Two-sided machining

Some parts have shape on both faces: a spoon, a spatula, a handle, a
bowl with a foot, a plaque with a pocket on its back. DreamCarve cuts
them from one piece of stock in two goes. You cut the **top side**,
turn the stock over about one of its center lines, put it back in the
same place, and cut the **bottom side**. Tabs you place hold the part
in the stock until you cut it free by hand.

This chapter explains each part of that: the sides and the turn, work
zero, placing a model in the thickness, alignment holes, operations on
each side, how far each side cuts round a model, tabs on a model, what
holds the part, the simulation, and the programs. [Carve a spoon from
both sides](../quick-start/spoon.md) walks through a whole job.

What it does not do: more than two sides, a rotary axis, turning the
stock about any line but its two center lines, a different stock or
work zero for each side, and anything neither face can see (a hollow
under an overhang on both faces is left as walls). Nothing DreamCarve
writes cuts the tabs or the part free.

![The Stock step of the two-sided spoon: Thickness 25, Sides Two (off, with the reason under it), Turned over Left to right with its diagram beside Front to back, the two lines on what stays put for work zero at the center, Hole diameter 6.35 mm with Add alignment holes, and on the Viewport the four holes near the corners](figures/app/two-sided-stock.png)

## Sides and the turn

A project has one side, as every project had before this, or two. On
the **Stock** step, under Thickness:

| Row | Choices | Means |
| --- | --- | --- |
| **Sides** | **One** (the default), **Two** | Whether the stock is cut from its top face alone, or turned over once and cut from both faces |
| **Turned over** | **Left to right** (the default), **Front to back** | Shown with Two. How the stock is turned over between the sides: left to right turns it about its center line that runs front to back; front to back, about the one that runs left to right. Each choice has a small drawing of the stock and its line |

The line the stock is turned over about is the **flip line**. A point
on it is where it was after the turn; every other point goes to its
mirror image across it. Two sides need the stock's thickness, since the
stock is turned about the middle of it: without one the row is marked
with the error `two_sided_needs_thickness`.

Turning on Two is one step for **Undo**. Turning it off again is
refused while anything in the project means something only with two
sides, and the reason is under the row, with the control off: an
operation on the bottom side (*move it to the top side, or delete it*),
a tab on the bottom side, a tab on a model, or a *Past the edge line*
that is not 0. Nothing is deleted for you.

A two-sided project is still one project. The shapes, the models and
the tools belong to the project; each **operation** belongs to one
side, and so does each tab placed for a Profile. A shape or a model is
one thing on both sides: move it while you look at the bottom side and
it has moved on the top side too.

## Work zero across the turn

Work zero is set once, with the first top-side program, and must not
be touched again in X and Y. The bottom side's programs are written
for the stock lying turned over on the same rectangle of the table,
measured from the same work zero. Under **Turned over** the Stock step
says what must stay put for the origin you chose:

| XY zero | The Stock step says |
| --- | --- |
| **Center** | *Work zero is on the flip line. Put the stock back on the same holes; do not touch X and Y zero.* |
| A corner | *Work zero stays at the table's bottom-left corner. The stock must go back in the same place: use the alignment holes. Do not touch X and Y zero.* (with the corner you chose) |
| **Custom** | *Work zero stays at the same point of the table. The stock must go back in the same place: use the alignment holes. Do not touch X and Y zero.* |

and always *Set Z zero again after turning.*

With zero at the center the turn leaves it where it was, so it is the
easiest to keep. With zero at a corner, the corner is the machine's:
bottom-left stays bottom-left, which is a different corner of the
wood once it is turned over, and it is the same point of the table
only if the stock goes back exactly where it was.

Z zero is set again on the bottom side, on the face that is then up
(or on the bed, with Z zero at the stock's Bottom). Everything the
bottom side's programs do is measured from that face: a depth of 3 mm
on the bottom side is 3 mm into the bottom face.

## Placing a model in the thickness

A model's **Top** (its Properties, [Models](models.md#placing-a-model))
says where it is in the stock's thickness. In a two-sided project the
model must lie wholly inside the stock: a top above the stock top or a
bottom below the stock bottom is the error `model_outside_stock`
(with one side these are warnings), since both faces are cut. Leave a
little stock above and below the model, a millimeter or two, so each
side has something to finish into.

In a two-sided project the model's Properties have, under the bottom's
depth, **Center in thickness** and a line that reads back the stock
above the model and below it (*… of stock above the model, … below
it*). **Center in thickness** moves the model up or down, keeping its
height, so that as much stock is left above it as below it: a spoon
22 mm tall in 25 mm stock gets 1.5 mm above and 1.5 mm below. It works
whenever the model is no taller than the stock; one taller is refused,
by name: *model `spoon` is … mm tall, taller than the stock's … mm:
make the stock thicker, or the model smaller*.

A **heightmap** in a two-sided project is a picture of a surface with
nothing under it: seen from below it is its own flat base. A surface
operation on the bottom side cuts it as a plane. Center in thickness
centers it as it does a mesh. It has no edge line, so it cannot carry
tabs of its own. A [contour heightmap](models.md#contour-heightmaps)
is the same: the twin of its Surface Rough cuts its flat base, and a
Profile round it from both faces holds it with the Profile's tabs.

## Alignment holes

The bottom side is cut right only if the stock goes back exactly where
it was. The usual way is **alignment holes**: pairs of holes, each the
mirror image of the other across the flip line, through the stock and
into the board under it. Dowels or screws through them hold the stock,
and because each hole has its partner where the turn puts it, the same
dowels hold it in the same place both ways up.

On the Stock step, with two sides, type the **Hole diameter** (your
dowel's or screw's; it starts at the diameter of the first end mill or
drill in the project, or 1/4 in) and click **Add alignment holes**. In
one undo step DreamCarve adds:

- two pairs of circles, in a group named *Alignment holes*. Each hole
  and its partner are mirror images across the flip line. They are
  kept clear of the stock's edge, and of every model's and every
  closed shape's outline (construction geometry aside), by half the
  diameter and then the diameter or 6 mm, whichever is more. The pairs
  are far apart along the flip line and as far from it as there is
  room, which holds the stock best against turning. Where there is
  room for only one pair, there is one.
- one **Drill** on the top side for all of them, as deep as the stock
  is thick, with the tool a new Drill takes (the project's first end
  mill or drill) and its through-cut allowance, 0 for a new Drill: so
  it stops at the bed. It is added after the top side's last operation.

They are ordinary circles and an ordinary Drill: move them, add more,
draw your own, or change the Drill. Where there is no room the field
says so and nothing is added: make the stock larger, or the holes
smaller. Drag the Drill to the head of the list if you want the holes
drilled first, while the stock is held all round; then the dowels can
hold it for the top side too. Check that the Drill's tool fits the
hole: a Drill skips a circle smaller than its bit, with a warning
([Drill](drill.md#holes-smaller-than-the-bit)).

While a two-sided project has no pair of holes of one diameter, drilled
from the top side and mirror images across the flip line, the Stock
step says so under the button: *No pair of holes is drilled from the
top side as mirror images across the flip line. Add alignment holes,
or set the stock against a fence on both sides.* It is a hint, not an
error: a fence or stops on two sides of the stock also put it back.
`check` and the Warnings drawer list it among the hints, as
`no_alignment_holes` ([Warnings](warnings.md)).

**The holes in the board under the stock.** DreamCarve never drills
below the stock bottom by more than the Drill's through-cut allowance
([Safety](safety.md), rule 1), so it does not drill the holes into the
board under it. Two ways to get them there:

- **Finish them by hand.** Run the Drill program, then, without moving
  the stock, drill on down into the board through each hole with a
  hand drill, the stock's own holes guiding the bit. Put the dowels in.
- **Drill the board first.** Give the Drill a through-cut allowance as
  deep as the dowels need to go into the board, run its program with no
  stock on the table and Z zero set where the stock's top will be, then
  set the allowance back and clamp the stock down on the dowels. A
  through-cut allowance that deep cuts into your spoilboard on purpose:
  check it twice.

## Operations on each side

### The side switch

In a two-sided project a two-way control, **Top** and **Bottom**, says
which side you are looking at. It is in the title row of the
Operations, Simulate and Export steps, at the right, and over the
Viewport as a pill at its bottom right on every step that shows the 2D
Viewport. They are one switch: change it in one place and it changes
everywhere. A project with one side shows no switch.

![The Design step on the Bottom side of the spoon: the stock in its cooler fill, mirrored end for end with the bowl on the right, the dashed flip line across the middle, the bottom side's toolpaths, and at the bottom right the chip "Bottom side · turned over left to right" beside the switch](figures/app/two-sided-bottom.png)

On **Bottom** the 2D Viewport draws the stock as it will lie on the
machine once it is turned over: mirrored across the flip line, models
seen from below, shapes where they will be. The stock is a cooler
tint, the flip line is drawn dashed across it, and a chip beside the
switch reads *Bottom side · turned over left to right*. The pointer's
read-out, the origin mark, the grid and the grid snap are the
machine's for the side shown. You can draw, move, edit nodes and place
tabs on the bottom side as on the top.

What you see on the bottom side is what is cut there. Text drawn on
the top side reads backwards on the bottom side, as it would be
carved into the bottom face. To carve readable text on the back, look
at the bottom side and flip the text so that it reads there: **Arrange
▸ Flip Horizontal** for a stock turned left to right, **Flip Vertical**
for one turned front to back.

### The Operations list

The list shows the operations of the side shown, in their order.
**Add** adds an operation to the side shown. A row's right-click menu
has **Move to the bottom side** (or **Move to the top side**), one undo
step, which keeps every setting; a Profile takes with it the tabs
placed on its outlines that no other Profile of the side it leaves
cuts round. Moved across, an operation is cut in the same
place of the stock from the other face. A Profile's side, a raster's
or a Parallel finish's angle and a path's left and right are read as
the machine sees the stock on that side, so the same angle lies
mirrored in the wood on the other side.

A side with no operations says *Nothing is cut from this side yet. Add
an operation here, or move one over from the other side.*

**Cut order** is every top-side operation, in its order, then every
bottom-side one, whatever the list says: there is one turn. Drag rows
to order the operations within a side.

### What each kind does on the bottom side

Every kind of operation may be on either side, with two exceptions:

- **A Photo V-Carve** is cut from the top side only: a picture has no
  mirrored form. On the bottom side it is the error
  `photo_on_bottom_side`; move it to the top side.
- **A rest Pocket** (one that rests on another Pocket) cannot rest on
  a Pocket of the other side: what that Pocket left is on the other
  face. It is an error on the rest Pocket.

A 2.5D operation on the bottom side cuts its shapes where they lie
once the stock is turned over, with its depth measured from the bottom
face: a pocket on the back of a part profiled from the top lands under
the part. A hole drilled from both sides meets itself. A climb cut is
a climb cut on either side. A Pocket cleared on one side does not
count as a cleared floor for a V-Carve on the other side.

### Twins

A two-sided job usually needs the same strategy on both faces: a
Surface Rough and a Surface Finish from the top, and the same from the
bottom. Make the bottom's as **twins** of the top's, and set them up
once.

A twin is an operation of the same kind on the other side whose
settings are kept equal to its own. Change the step-over of either
and the other changes too, in the same undo step; so does a tool
replaced or a target added or removed. Each twin is still an
operation of its own side: it has its own place in that side's list,
is generated, checked, simulated and written to that side's programs
as any operation is, and no program holds moves of both sides.

**What each twin keeps as its own:** its side, its name, its on/off
box, its place in the list, and a Profile's tabs and tab request.
Everything else is shared: tool, targets, depth, step-down, step-over,
strategy, direction, leaves, boundary, *Past the edge line*, entry,
leads, corners, last pass, start point, through-cut allowance and
safe Z. Two settings are copied with a change, because the bottom is
a mirror of the top: **Left** and **Right** of an open path swap, so
both cut the same side of the line in the wood; and a rest Pocket's
*rest of* names the twin of the Pocket it rests on, and a rest
rough's the twin of the Surface Rough it rests on ([Rest
roughing](surface-rough.md#rest-roughing)): copy the rough across
before its rest. Climb stays climb.

**Which kinds.** Surface Rough, Surface Finish, Profile, Pocket, Drill
and Bore may have a twin. A V-Carve, an Engrave or an Inlay may not:
its twin would carve the drawing's mirror image on the back. Nor may a
Photo V-Carve, which is cut from the top side only. An operation has
at most one twin.

**Making twins.** A row's right-click menu has **Copy to the other
side**: the twin goes to the end of the other side's list with the same
name, in one undo step, and the side switch stays where it was. In a
two-sided project the Operations step's **Add** also lists **Surface
Rough on both sides** and **Surface Finish on both sides**, which add
the operation and its twin together. When the top side has surface
operations with no twin, a note above the list says *2 surface
operations have no twin on the bottom side*, with **Add twins**, one
undo step, and a button that closes it for the session.

**Seeing them.** A twin's row has a link glyph before its name and the
other side, in gray, after it; resting the pointer on the glyph names
the twin, and clicking it turns the side switch and opens the twin.
Under a twin's editor header a line says *Twin of “Surface Rough 1” on
the bottom side. Changes here change both, except the name, on/off,
list place and tabs.*, with **Go to twin** and **Unlink**. The Design
Tree's hover lists the operations that cut a shape with their side,
*Surface Rough 1 (top), Surface Rough 1 (bottom)*.

<!-- TODO(v0.7.1 pictures): the Operations step on the Top side with a twin's row (link glyph, "bottom" after its name) and its editor's strip with Go to twin and Unlink; and a row's menu with Link to… open, each item's line saying what it changes. -->

**Ending and making a link.**

- **Unlink**, on the row's menu or the editor's line, keeps both
  operations with their settings; from then on they change apart.
- **Delete** removes that twin only; the other stays, unlinked.
  **Delete both**, on the row's menu, removes the pair.
- **Duplicate**, Copy and Paste make a plain operation, not a twin.
- **Move to the other side** is refused for a twin: *it is linked to
  `<name>` on the bottom side: unlink it first*.
- **Link to…**, on the row's menu of an operation with no twin, lists
  the other side's operations of the same kind. Under each, in gray, it
  says what linking changes on it (*Changes 3 settings: tool, depth,
  step-over*, or *Nothing changes*). The operation whose menu you
  opened wins: the one you choose takes its settings and keeps its own
  name, on/off, place and tabs. One undo step. An operation that
  already has a twin is listed grayed out with the reason.

**A file that does not agree.** A twin link that names no operation,
is not named back, is named by two operations, joins two operations on
one side or of two kinds, or is in a one-sided project, is the error
`twin_broken`; a twin of a V-Carve, Engrave, Inlay or Photo V-Carve is
`twin_kind_refused`; twins whose shared settings differ (a file edited
by hand) are `twin_differs`, naming the first setting. Each stops
export. The operation's editor shows the error under its header with
**Unlink**, and for `twin_differs` **Take the top's** and **Take the
bottom's**. Nothing is put right without your click.

**To the middle.** A Profile or a Pocket cut from both faces to meet
uses the depth **To the middle** ([Operations in the
app](operations.md#depth-a-number-through-leave-or-to-the-middle)):
half the thickness, and past it by the through-cut allowance from each
side, so a twin pair overlaps by twice the allowance and leaves no
ridge; with an allowance of 0 they meet exactly. *Copy to the other
side* of a Through Profile or Pocket reads *Copy to the other side, to
the middle* and makes both To the middle: a Through cut from the top
would free the part before the turn.

### Surface operations from both faces

A Surface Rough or a Surface Finish on the top side cuts the model as
it is seen from above; on the bottom side, as it is seen from below.
Every setting means what it means with one side
([Surface Rough](surface-rough.md), [Surface
Finish](surface-finish.md)). With two sides, the boundary *To the
model's edge* works differently round the model: each side cuts down
to the model's edge line and stops, so that after both sides the
stock round the model is cut through (below).

## The edge line

The **edge line** is where the two sides meet round a model: where the
top side stops and the bottom side takes over. Along each stretch of
the model's outline DreamCarve reads the highest and the lowest the
model reaches there:

- on a rounded edge (a spoon, a lens), where the two faces meet at the
  model's widest line, the two are one height, and the edge line is
  that line;
- on an upright edge (a slab, a part with a vertical wall at its
  outline) the wall is a band of heights, and the edge line is the
  middle of the stock's thickness wherever the wall crosses it. Where
  the wall lies wholly above or below the middle of the stock, it is
  the end of the wall nearest the middle: the foot of a wall that is
  all in the top half, the top of one that is all in the bottom half.

Taking the middle of the stock keeps both sides' deepest cut round the
model as shallow as it can be: neither side has to reach further than
half the thickness unless the wall is out of its reach. For example, a
block 16 mm tall from 8 to 24 mm above the bed of 26 mm stock is cut
round to 13 mm from both faces, 13 mm deep from each; a block from 15
to 24 mm is cut round to its foot, 15 mm, so the top side cuts 11 mm
deep and the bottom side 15 mm.

With the boundary *To the model's edge*, outside the model's outline
each side's surface operations go down to the edge line and no lower,
never below their floor and never above the stock top. The other side
reads the same line from its face, so the two meet at it. The other
boundaries (*Around the model, down to its base*, *The whole stock*,
*Inside shapes*) do on two sides what they do on one: they cut to the
model's lowest point as that side sees it, so the two sides overlap by
the model's whole height.

### Past the edge line

**Past the edge line** (`past_edge_mm`, 0 by default) lets a side's
surface operation go that much further down round the model than the
edge line: more than 0 overlaps the two sides, less than 0 stops short
and leaves a band of stock in the middle. It is read with the boundary
*To the model's edge* in a two-sided project only, and may go no
further than the tool's flute length where the tool records one (a
tapered ball nose), or the stock's thickness otherwise, nor further
back than the thickness. A side whose tool cannot reach the edge line
can stay at 0, or stop short with a negative value; Simulate then
shows the band left as uncut material on both faces.

In the app the field is in the surface operation's **Boundary** group,
under the Boundary row, in a two-sided project with *To the model's
edge*: *0 meets the other side at the model's widest line. More
overlaps the two sides. Less leaves a ridge to sand.* A value out of
range, or one set with another boundary (where the row stays while it
is not 0, so it can be cleared), is said at the field. In the project
file it is `past_edge_mm`, after `boundary` ([The project
file](project-file.md#two-sides)).

**Why not 0?** At 0 the two sides meet exactly at the line, and a ball
nose leaves a thin **fin** there: the ridges between passes where the
edge is rounded, and a fillet of the ball's radius beside an upright
edge, since a ball cannot cut a square corner. Measured with a 1/8 in
(3.175 mm) ball nose: 0.04 mm on a model whose edge is rounded all
round, up to 0.76 mm beside an upright edge, and 0.43 mm round
DreamCarve's own test spoon. A flat end mill's square corner leaves
none beside an upright edge (measured: nothing between the sides on
the ball at 0). With the ball's tip radius and a little more
on each side, about 1.6 to 1.8 mm with that ball, nothing is left. A
fin of a few tenths breaks off with the tabs and sands away; set a
value when you want the edge clean off the machine and your bit is
long enough.

A **Parallel** finish reaches the foot of an upright wall only where a
pass's center happens to be a radius out from it, and leaves up to
1.5 mm there whatever *Past the edge line* says. A Waterline finish, or
the cleanup of *After roughing*, follows the wall and finishes it, as
with one side ([Surface Finish](surface-finish.md#strategy)).

A Surface Rough's ring round the model stops at its last level above
the edge line, up to a step-down short of it; the finish takes the
rest.

## Tabs on a model

A Profile's tabs ([Tabs](tabs.md)) hold a part a Profile cuts out. A
model cut from both sides is freed by the surface operations
themselves, where the two sides meet round it, so it needs tabs of its
own: a **model tab** is a bridge of stock from the model across the
cut round it to the stock standing beyond. It belongs to the model,
not to a side: the surface operations of both sides leave it standing.
It has:

| Setting | Default | Means |
| --- | --- | --- |
| **Width** | 10 mm | How wide the bridge is, along the outline |
| **Thickness** | 6 mm | How thick it is, half above the edge line and half below. At most the stock's thickness |

![The spoon's four model tabs on the Top side: a bar across the cut at the tip of the bowl, at each side of the bowl and at the end of the handle](figures/app/two-sided-tabs-top.png)

On the Bottom side the same four tabs stand where the turned stock has them (the picture under [The side switch](#the-side-switch)).

Select the model on the **Design** step: in a two-sided project its
Properties have a **Tabs** group, under the model's sizes and turns:

| Control | What it does |
| --- | --- |
| How many | *4 tabs*, or *No tabs yet* |
| **Place tabs** | Selects the model and takes the Tab tool, to place tabs one at a time where you click |
| **Clear tabs** | Deletes every tab of the model, one undo step. Off while it has none |
| **Count** and **Add evenly** | Replaces the model's tabs with Count tabs (4 to start with) spaced equally round its outer outline, at the default width and thickness, one undo step, *Undo Add 4 tabs evenly round “Spoon 1”*. The model stays selected |

*Add evenly* spaces the tabs by length round the outline as the model
is placed: the first half a spacing past the outline's first point,
then one spacing apart, as a Profile's *Count* lays its tabs. It does
not move a tab off a corner (a model's outline is its silhouette, not
a bit's path). It needs room: when the tabs would cover more than half
of the outline, or stand less than 2 mm apart, the Count field says so
as you type, with how many fit, and *Add evenly* is off. Change the
count, or add evenly and then narrow them all at once (select the
tabs, type a Width).

The **Tab tool** places one tab where you click: **Place tabs**, the
**Tab Tool** button in the Viewport's tool strip (under *Edit nodes*,
in a two-sided project), **Shape ▸ Tab Tool**, or T. Click the model's
outline where the tab goes, from the Top view or the Bottom view, and
it stands on the outline at that place of the part. Click a tab to
select it, drag it along the outline to move it, and Delete removes
it; each is one undo step. Its panel has **Width** and **Thickness**,
each with what is wrong with it said at the field, where it stands,
and the surface operations that leave it standing. A model tab is
drawn across the cut round the model, a bar from the outline outward,
on both sides; it is drawn hollow while no surface operation cuts
round the model. Four tabs spaced round the outline are usual: one
tab lets the part swing. A model's tabs go on its outer edge: a click
on the edge of a hole in it is refused, and *Add evenly* puts none
there, since what is cut in a hole is cut inside the part.

A model's tabs are listed on the Design step under **Tabs**, on the
model's row with a Profile's tabs (*Spoon 1 · 4 tabs*), each with its
id and where it stands. Click the model's row to select all of them,
or a tab's row to select it, as a click on its mark does; Delete
removes what is selected.

In the project file model tabs are the list `model_tabs`, each with
its instance, outline, point, width and thickness ([The project
file](project-file.md#two-sides)).

**What is left.** Every surface operation of either side, with every
strategy and every boundary, leaves each of its models' tabs standing
as a straight bar: as wide as the tab, square to its stretch of the
outline, from the model outward across the whole cut, and as thick as
the tab about the edge line where it stands. The cutter rides over it
and comes no nearer its sides than its own radius, so the bar is left
about a cutter's diameter wider than asked, never narrower. With a
1/8 in ball nose the thickness left was measured within 0.06 mm of the
tab's, and the width up to the cutter's diameter and 1 mm more. A
ball nose leaves a small fillet along the bar's sides. The safety pass
refuses any written move into a tab.

A tab that cannot stand is said at its fields, and `check` lists it:
a width or thickness that is no size or a thickness above the stock's,
a tab on no outline of its model or on the edge of a hole, a tab as
wide as the whole outline (to hold the part all round, leave a skin
with a negative *Past the edge line* instead), or a tab on a
heightmap, which has no edge line, so it cannot carry model tabs:
delete them. Its surface operations are not cut at all, with an error
that names the tab.

Other operations do not know a model's tabs: a Profile or a Pocket
that crosses one cuts it away.

A model's tabs move with it, and through an update from its file each
tab keeps its place round the outline, as a fraction of the way round
([Linked models](linked-models.md#what-an-update-keeps)). A copy of the
model (Duplicate, an array, Paste) gets tabs of its own at the same
places, in a two-sided project.

## What holds the part

After the bottom side's cuts, a model that both sides cut round must
still be joined to the stock that stays clamped: by tabs, or by a
**skin**, a web of stock round the model that the two sides leave
between them (a negative *Past the edge line* on the surface
operations, or a Profile that leaves an onion skin). DreamCarve works
this out from the project before anything is written, never from the
simulation, in `check`, in the Warnings drawer and again in every
export, with or without `--side`:

- **Nothing holds it**: an error on the operation that would free the
  part, *this cut would leave `spoon` loose: add tabs round it, or
  leave a skin*. Nothing is written for either side until there are
  tabs or a skin. In the window the error is on that operation's row,
  and at the head of its editor with **Place tabs**, which selects the
  model and arms the Tab tool on the Design step.
- **One place holds it**: the warning `part_on_one_tab`. The part can
  swing on one tab. It exports.
- **Two places or more, or a skin all round**: nothing is said.

How it is worked out. The stock is divided into cells of 0.5 mm seen
from above, and every enabled operation of both sides is cut into
them in cut order (the top side's in list order, then the bottom
side's), whatever it names: a surface operation to the height it may
cut to there, the others as far as their bit may sweep round their
shapes, to their depth (a V-Carve, an Inlay and a Photo V-Carve are
taken right through, since how deep a V-bit goes is not read). The
stock that holds the part is the uncut cells round the stock's edge,
where the clamps or the board hold it. Round the model's outline, a
place holds where a cell beside it is joined to that border through
cells that keep at least 0.2 mm of stock between the two sides and
share 0.2 mm of height with the next. A stretch that holds must be
2 mm long or more, and stretches nearer each other than 2 mm are one
place. One place shorter than a quarter of the outline is one tab.
The part must be held after every operation, not only at the end; the
operation named is the first after which nothing holds it (the bottom
side's finish, when its rough leaves a skin and the finish cuts it).

What follows from that:

- **A fin holds nothing.** With *Past the edge line* 0 the two sides
  meet at the edge line and a ball nose leaves a thin fin there; it
  never counts. Only stock no bit may cut does.
- **A Profile's tabs do not outlast surfacing from both sides.** A
  Profile's tab stands at the face its Profile cuts towards, and the
  other side's surface operations do not know it: they cut the stock
  round the model down to their edge line, through the tab. So after
  surfacing both sides to the edge line (*Past the edge line* 0 or
  more), only the model's own tabs, which both sides leave, hold it.
  Where the surfaces leave a skin, a Profile through it holds where its
  tabs reach at least 0.2 mm into the skin.
- **A cut that crosses a tab** frees what the tab held: a Profile, a
  Pocket or a Drill across a model's tab is counted, whether or not it
  names the model.
- **A Profile round a drawn outline** that encloses the model cuts the
  whole island free unless that Profile has tabs.

**Parts made of drawn shapes** are asked the same, in a project with
operations on both sides. A drawn part is a closed drawn outline that
an operation cuts round from outside: the target of a Profile set
*Outside* or *On the line*, or an island inside a Pocket's outline that
the Pocket clears round. Twin Profiles To the middle, a Through Profile
from either face and Pockets all cut round one. It is held only where
the stock beside its outline is joined, through 0.2 mm of web, to the
stock's uncut border. A Profile's tabs count where they stand, on their
own side and at their own height, and so does a tab request, placed as
the Profile places it; a skin left under the cut (Leave, or a depth
short of the far face) holds it all round. A drawn part nothing holds is
an error on the operation that frees it, `shape_loose`: *`Profile 2`
would leave `Panel` loose: add tabs to `Profile 2`, or leave a skin*.
Nothing is exported for either side until it is held. Its **Place
tabs** opens the Profile that cuts round the part, its tabs to set,
not a model's. A project with one side, or with every operation on one
side, is asked nothing new: a through Profile there is held by its tabs
as always.
- **Facing the whole stock** leaves no uncut border, so nothing holds
  the part and it is refused.
- A model with a hole is held by its outer edge; a tab on the hole's
  edge holds nothing. Each model is asked on its own.
- **A tab aimed at another model.** A tab's bar runs out from its
  model and ends where it first meets another model. What stands
  between the two holds neither: a tab holds the model it belongs to,
  never a neighbor, and never the stock beyond a neighbor. Every
  surface operation that names the tab's model leaves the bar standing,
  a Surface Rough that cuts several models one area at a time included,
  and the export checks every written move against it. A model whose
  only hold would be a neighbor's tab is loose, an error.

What it does not check, so you must:

- **How strong a tab is.** 0.2 mm and 2 mm are the least that counts;
  whether your tabs hold the part against your bit in your wood is
  yours to judge. Keep them thick and wide.
- **A cut-out as large as the board.** A drawn part whose cut reaches
  the stock's edge (a Profile round an outline the size of the stock)
  leaves no uncut border round it, so it is held by what holds the
  board, your clamps or screws, and the check does not ask of it.
  Make sure they hold it after the second side.
- **What it takes as removed.** A cut is taken where its bit may be,
  grown by half a cell, so it errs towards saying loose; a V-bit is
  taken through. The simulation shows what is really left.
- **Stock a neighbor leaves.** A part joined to the stock only
  through another model, or only by stock a neighbor's tab leaves
  beside it, is loose to the check, though the simulation may show it
  hanging on. Give every model tabs of its own.

The order warning `side_order` says when the list puts a bottom-side
rough of a model before the top side's finish of it: the top side is
cut first all the same, so the list shows an order that is not the one
cut. Roughing the bottom before the top is finished would leave only
the tabs holding the part while the top is finished, which is not
offered.

## Seeing both sides

The Simulate step cuts the top side's operations into the stock from
above and the bottom side's from below, and shows what is left between
them, open where the two sides meet. Playback stops at a mark, *Turn
the stock over*, before the bottom side; the **Bottom** view (key 9)
looks up at the underside; gouges and uncut material are listed for
each side. [Simulation](simulation.md#a-two-sided-project) has the
details, and `dreamcarve simulate` reports both sides
([Overview](overview.md#a-two-sided-project)).

## The programs

Export writes the top side's programs and the bottom side's as
separate files: no program holds moves of both sides, even when one
tool cuts both. They are named after their side,
`<stem>-top-<k>-T<n>.<ext>` and `<stem>-bottom-<k>-T<n>.<ext>`, each
side split by tool as the project's **Programs** setting says. Each
program's header says its side and how the stock lies:

```gcode
( Side 2 of 2: bottom )
( Stock turned over left to right )
```

The Export step's **Program Details**, the export's result, `export`'s
list and the setup sheet give the programs in the order to run them,
with the turn between the sides as its own line: *Turn the stock over,
left to right, and put it back in the same place. Keep X and Y zero;
set Z zero again.* The bottom side's first program says to set Z zero
and keep X and Y. `dreamcarve export --side top` or `--side bottom`
writes one side's programs; both sides are still built and checked.
[Post-processors](post-processors.md#programs-by-side) has the rest.

## At the machine

1. Mount a board under the stock that the dowels can go into, and
   clamp the stock, clamps outside the top side's extents.
2. Fit the first bit and set work zero (X, Y and Z) where the project's
   origin says.
3. Run the alignment holes' Drill, and take the holes into the board
   ([above](#alignment-holes)). Put in the dowels.
4. Run the top side's programs in order, setting Z zero with each new
   bit. Rough and finish this side completely.
5. Stop the spindle. Take the stock off and turn it over the way the
   project says, left to right or front to back, and put it back on
   the same dowels. Do not touch X and Y zero.
6. Set Z zero on the face that is now up, with the bottom side's first
   bit.
7. Run the bottom side's programs in order. Clamp only where the
   bottom side's extents are clear.
8. With the machine stopped, cut the tabs with a hand saw or a
   flush-cut saw, and sand the stubs and any fin at the edge line.

Air-cut the first program of each side ([Safety](safety.md#before-every-cut)).

## Troubleshooting

**A fin or a ridge round the edge.** The two sides met at the edge line
and a ball nose left its fillet or its ridges there
([Past the edge line](#past-the-edge-line)). Sand it, or raise *Past
the edge line* on both sides' finishes if your bit reaches. Beside an
upright wall, finish with a Waterline, or *After roughing*: a Parallel
pass leaves up to 1.5 mm there.

**A step at the edge line.** The two faces do not meet: the stock did
not go back where it was, or Z zero was set on a different surface.
A step all along one side, or one that changes from one end to the
other, is a stock shifted or turned on the table; DreamCarve cannot
measure how well the stock went back. Use alignment holes with
close-fitting dowels, and keep X and Y zero; with zero at a corner,
the stock must go back exactly. A step the same all round is Z: set Z
zero on the face that is up, with the bit you cut with.

**The bottom side cuts in the wrong place.** Check that the stock was
turned the way the project says (left to right is about the line that
runs front to back), and that X and Y zero were not changed.

**A part refused as loose.** The operation named would cut the model
free ([What holds the part](#what-holds-the-part)). Add tabs round it,
or give the bottom side's surface operations a negative *Past the edge
line* to leave a skin. A tab that a Profile or a Pocket crosses holds
nothing: that operation cuts it away. The operation's editor says the
error at its head, with **Place tabs**, which selects the model and
takes you to the Design step with the Tab tool.

**Center in thickness is refused.** The model is taller than the stock
is thick, so it cannot be inside it however it is placed. Use thicker
stock, or make the model smaller.

**Sides cannot go back to One.** Something in the project belongs to
two sides only; the line under the row names it. Move or delete it.

**The bit does not reach.** Each side cuts from its own face to the
edge line and past it, and where the edge line climbs (along a
handle, say) one side cuts much deeper than the other. Read each
program's Z range in `export`'s output, or on the Export step, and
check it against your bits' cutting length.

## The command line

Everything this chapter does in the app has a command, which makes the
same change by the same code and refuses what the app refuses in the
same words ([Overview](overview.md#dreamcarve-sides)):

| In the app | On the command line |
| --- | --- |
| **Sides** and **Turned over** on the Stock step | `dreamcarve sides set <dcv> one\|two [--flip left-to-right\|front-to-back]` |
| **Center in thickness** in the model's Properties | `dreamcarve model set <dcv> <model> --center` |
| **Add alignment holes** | `dreamcarve sides holes <dcv> [--diameter <MM>] [--tool <ID>] [--allowance <MM>]` |
| *Move to the bottom side* (or *top*) | `dreamcarve sides move <dcv> <op> top\|bottom` |
| *Copy to the other side* | `dreamcarve sides copy <dcv> <op>`; with `--unlinked`, a plain copy, not a twin |
| *Link to…* | `dreamcarve sides link <dcv> <op> <other>`: `<other>` takes `<op>`'s settings |
| *Unlink* | `dreamcarve sides unlink <dcv> <op>` |
| The Tab tool on a model | `dreamcarve tabs add <dcv> <shape> --at <X,Y> [--width <MM>] [--thickness <MM>]` |
| A model tab's Delete | `dreamcarve tabs clear <dcv> --tab <id>`; `tabs list <dcv>` lists them |

No command adds an operation: add the surface operations in the app,
or to the project file ([The project file](project-file.md#two-sides)),
on the top side, and move the bottom side's with `sides move`.
`dreamcarve export --side` and `dreamcarve simulate --side` work on one
side ([Overview](overview.md#dreamcarve-export-dcv)); `check`, `export`
and `simulate` cover both sides otherwise. [Carve a spoon from both
sides](../quick-start/spoon.md#on-the-command-line) does the whole job
from the command line.
