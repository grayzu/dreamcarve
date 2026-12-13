# Operations in the app

An **operation** is one kind of cut on a set of shapes with one tool: a
Profile round an outline, a Pocket inside one, a Drill at some circles.
The **Operations** step is where you add them, put them in order and set
each one. Each kind has a page of its own; this one describes the parts
of the app they all share. [Operations and their
order](../concepts/operations-and-order.md) explains what an operation
is.

The examples use the plaque of the
[app quick start](../quick-start/app.md#the-plaque-a-second-tool).

![The Operations step of the plaque: five operations in the list, each with a grip, a ticked box, a colored glyph, its name, its kind and tool, and an eye; "Cut out" is selected and its editor is in the Inspector, with Setup's rows (Targets outline, Tool 1/4 end mill (T1), Side Outside, Depth 12 mm, Tab request on with a count of 4) over six closed groups that each say what they hold](figures/app/operations-step.png)

## Add an operation

1. Select the shapes the operation is to cut: on the Viewport, or from
   the list on the **Design** step. The selection stays when you change
   step.
2. On the **Operations** step, click **Add** and choose the kind.

![The Add menu with the plaque's squiggle, an open path, selected: Profile and Engrave at the top, and under a line, grayed, Pocket "An open path cannot take a Pocket", Drill "A Drill needs circles", Bore "A Bore needs circles", V-Carve, Inlay, and Photo V-Carve "A Photo V-Carve needs a picture"](figures/app/operations-add-menu.png)

The menu lists the kinds the selection can take first; the others are
grayed, each with its reason. A shape's row on the Design step has the
same menu: right-click it and choose **Add operation**.

| Kind | Needs | Page |
| --- | --- | --- |
| **Profile**, **Engrave** | Any shape, open paths included | [Profile](profile.md#add-one), [Engrave](engrave.md#add-one) |
| **Pocket**, **V-Carve**, **Inlay** | Closed shapes | [Pocket](pocket.md#add-one), [V-Carve](v-carve.md#add-one), [Inlay](inlay.md#add-one) |
| **Drill**, **Bore** | Circles | [Drill](drill.md#add-one), [Bore](bore.md#add-one) |
| **Photo V-Carve** | A picture, not shapes | [Photo V-Carve](photo-v-carve.md#add-one) |
| **Surface Rough**, **Surface Finish** | A model, not shapes | [Surface Rough](surface-rough.md), [Surface Finish](surface-finish.md) |

The new operation cuts the selected shapes, is named for its kind and a
number (`Engrave 1`), and takes the project's first tool that suits the
kind, or **No tool** when the project has none. It opens in the
Inspector with its **Depth** saying **Required**. A new surface
operation cuts the selected models, or the project's only model, and
starts with **No tool**.

## The list

The step panel lists the operations in **cut order**: the machine cuts
the top one first. From the left, a row has a **grip** to drag it by, a
**tick box**, a **glyph** in the row's color, the **name** with its kind
and tool under it, and an **eye**. A mark at the right shows a spinner
while the toolpath is worked out, or a warning or an error.

- **Drag** a row by its grip to change the cut order. Cut holes and
  pockets before the Profile that frees the part: [Machining order and
  cut order](machining-order.md).
- **Untick** an operation to leave it out of the programs; it keeps its
  settings, and DreamCarve reminds you with a warning.
- The **eye** hides the operation's toolpath on the Viewport. A hidden
  toolpath is still exported.
- **Duplicate** copies the selected operation below itself, and
  **Delete** deletes it. Tabs you placed stay: they belong to the part.

Holding the pointer on a row marks the shapes it cuts. A row reading
**Cuts nothing** has nothing its tool can cut, such as a Pocket whose bit
is wider than every shape; its editor says why.

In a [two-sided](two-sided.md) project the list shows the side the
**Top** and **Bottom** switch shows, and **Add** adds to that side.

## The editor

The Inspector edits the selected operation. There is no OK button: each
field applies when you leave it, and is one step for **Undo**.

- The **header** has the operation's name. Click it to change it; it is
  written as a comment in the program.
- **Setup** is always open. It holds what the operation cannot cut
  without: its **Targets**, its **Tool**, and the one or two values that
  decide where the bit goes and how deep.
- Under it are **groups**, in the same order for every kind: **Depth**,
  **Strategy**, **Entry and leads**, **Corners and tabs**, **Order** and
  **Heights**. A closed group's header says what it holds, `Heights
  Safe Z 15 mm`, so nothing is set out of sight. Click a header to open
  it.

Hold the pointer on a row's label for a sentence on what it does. Each
kind's settings reference lists its rows beside the project file's
names for them.

## Stop after an operation

Tick **Stop after** at the end of an operation's **Order** group to end
the program there. What follows on the same side starts a new program,
with the stock where it is: work zero stays as it was. Use it to bore
alignment holes, pin the stock through them, and then cut the part.

1. Open the operation that comes before the pause, such as the Bore.
2. In **Order**, tick **Stop after**.
3. Type what to do at the stop in **Note**, such as `Pin the stock
   through the four holes`.

The list shows a line under the operation, *Stop:* and your note. The
next program says the note in its header, and the export's steps say it
before that program. Simulate pauses there. A stop on an unticked
operation, or on the last operation of its side, ends no program, and a
hint says so. Every setting is in [Stop
after](../reference/operations/index.md#stop-after).

<!-- TODO(v0.7.1 pictures): the Bore's editor with Stop after ticked and its note, and the Stop line under it in the list -->

## Targets

The **Targets** row says what the operation cuts. While the operation is
selected, its targets are outlined in its color on the Viewport. To
change them:

- Click the pencil in the row, then click shapes on the Viewport, or
  their rows, to add or take them out. **Done** (Enter) keeps the
  change; **Cancel** (Escape) leaves the operation as it was.

![Editing the targets of the Panel pocket: the bar "Editing targets of “Panel”: click shapes to add or remove them" with Cancel and Done; the Design step's list with ticks on pocket, island and square; and the square outlined in the operation's color on the Viewport](figures/app/operations-targets.png)

- Or select shapes first and click **⋯** in the row: **Use selection**
  or **Add selection**.
- Or right-click a shape's row on the Design step: **Add to “Panel”**,
  or **Remove from “Panel”**.

A shape its kind cannot cut, such as an open path in a Pocket, is
skipped with a warning that names it.

## The tool

The **Tool** row lists the project's tools that suit the kind. **Add
from library…**, at the foot of the list, opens the [Tool
Library](tool-library.md#the-tool-library-sheet): tick one tool and it
is added and chosen for this operation. A tool's feed and speed belong
to the tool: change them on the [Tools
step](tool-library.md#the-tools-step).

## Required values, and values from the tool

A value DreamCarve will not guess is outlined in red and says
**Required** until you type it: a cut's **Depth**, a Photo V-Carve's
**Max depth**, an Inlay's four values. An operation with one missing
draws no toolpath, and nothing can be exported.

A value the **tool** can give is empty to begin with and shows the
tool's in gray: **Step-down** reads `tool's: 4 mm`. Leave it empty to
follow the tool, or type a value for this operation alone; the small
arrow in the field, **Use the tool's value**, empties it again.

![The Panel pocket with a step-down of 8 typed: the Step-down field outlined in amber, with the arrow that goes back to the tool's value and a warning triangle inside it; the pointer rests on the triangle, and its tooltip reads "warning", then "operation `Panel` (`op3`) cuts 8 mm per pass, deeper than the 6.35 mm diameter of tool `1/4 end mill`; passes that deep can break the bit, so use a step-down of at most 6.35 mm", then the code step_down_above_diameter; a warning mark in the editor's header](figures/app/operations-field-warning.png)

## Depth: a number, Through, Leave or To the middle

The **Depth** of a Profile, a Pocket, an Engrave, a Bore or a plain
Drill is a number, or one of three choices that follow the stock's
thickness: **Through**, **Leave at the bottom** and, in a two-sided
project, **To the middle**. [Depths](../concepts/depths.md) explains
them.

- Under an empty Depth, one click sets **Through** or, in a two-sided
  project, **To the middle**.
- The **⋯** button at the right of the row lists every choice with what
  it means. **Leave at the bottom** starts at 0.5 mm and puts the cursor
  in the field to change it.
- The field reads the choice in gray before the depth it comes to,
  *Through ·* `18.2`. Typing a number makes it a number again.
- You can also type `through`, `stock - 0.5` or `middle`.

<!-- TODO(v0.7.1 pictures): a Profile's Depth row reading "Through · 18.2" with its ⋯ menu open: Depth, Through (ticked), Leave at the bottom and To the middle, each with its line. -->

When you change the **Thickness** on the Stock step, the step lists
each operation whose typed depth went through before and no longer
does, with **Make it Through** for each.

<!-- TODO(v0.7.1 pictures): the Stock step after the thickness is raised from 11.8 to 12.7 mm, the list under the field with Make it Through · Cut out. -->

## Problems at a field

A warning or an error about one value outlines its field, amber for a
warning and red for an error, with a mark inside it. To read it, rest
the pointer on the mark, click in the field to see the message at the
foot of the Inspector, or click the mark to open the [Warnings
drawer](warnings.md#in-the-app). The app keeps a value that is out of
range, so you can see what you typed, and says what is allowed. An
error stops export until it is fixed.

## When the toolpath is worked out

There is no Generate button. A moment after any change, the app works
out the toolpath of each operation the change affects. The row shows a
spinner, and the status bar says *Generating 2 of 5…* with a **Stop**
button. The status bar's **Est.** is the estimated time of every enabled
operation. [Toolpath preview](toolpath-preview.md) says how to read what
the Viewport draws, and [Checking and exporting](exporting.md) what
comes next.

## From the command line

No command adds an operation: add it in the app, or by hand in the
project file. `dreamcarve init` writes one Profile that cuts every
closed shape, or a Photo V-Carve of a picture.

| In the app | Command |
| --- | --- |
| The marks in the list and at the fields | `dreamcarve check <dcv>` |
| The toolpaths on the Viewport | `dreamcarve check <dcv> --preview <svg>` |

Each operation's settings, in the app and in the file, are in
[Operation settings](../reference/operations/index.md), with the rules
the list and the Depth field follow.
