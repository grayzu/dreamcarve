# Operation settings

One page per operation: every setting, as the project file names it,
with a complete example, and the messages and safety rules that apply.
How to add and set an operation in the app is in [Operations in the
app](../../user-guide/operations.md); what the app does in each of the
parts all operations share is under [In the app](#in-the-app) below.

- [Profile](profile.md) and its [tabs](tabs.md)
- [Pocket](pocket.md)
- [Engrave](engrave.md)
- [Drill](drill.md)
- [Bore](bore.md)
- [V-Carve](v-carve.md)
- [Inlay](inlay.md)
- [Tapered ball nose](tapered-ball-nose.md), the bit V-Carve and Inlay
  can cut with
- [Photo V-Carve](photo-v-carve.md)
- [Two-sided machining](../two-sided.md): sides, twins, model tabs and
  their commands

The settings of Surface Rough and Surface Finish are still on their
guide pages: [Surface Rough](../../user-guide/surface-rough.md#settings)
and [Surface Finish](../../user-guide/surface-finish.md#settings).

The order everything is cut in is in [Cut order rules](../cut-order.md).

## In the app

The parts of the Operations step and the operation editor that every
kind shares, in full.

### The list

The step panel lists the project's operations in **cut order**: the
machine cuts the top one first. From the left, a row has:

| Part | What it does |
| --- | --- |
| A **grip** | Drag the row up or down by it to change the cut order |
| A **tick box** | Unticked, the operation is left out of the programs and its time out of the estimate, with the warning `operation_disabled` to remind you. It keeps all its settings |
| A **glyph** for the kind | Colored by the row's place in the list: blue, red, green, purple, orange, and so on for eight colors. The operation's toolpath is the same color |
| The **name**, and under it the kind and the tool | Click the row to open the operation in the Inspector |
| An **eye** | Hides the operation's toolpath on the Viewport. This is how you look at the job, not part of it: a hidden toolpath is still exported |
| A **status mark** at the right | A spinner while the toolpath is worked out, a warning mark with a count, or a red mark for an error. Nothing when the operation is clean |

Holding the pointer on a row marks the shapes it cuts, on the Viewport
and in the Design step's list.

A click on a shape on the Viewport opens an operation that cuts it in
the editor: the one already open if it does, otherwise the first in the
list that does. When nothing cuts the shape, the editor closes, so what
you type next never lands in an operation you were not looking at.

> **Toolpath colors.** Each toolpath has its row's color, whatever
> the operation is made of: a V-Carve's or an Inlay's clearing passes are
> the operation's color, drawn lighter than the V-bit's lines, and an
> Inlay is one color on both boards. Unticking an operation, or one
> that cannot be worked out, changes no other operation's color. The
> **Layers** key lists the same colors.

Over the list are three buttons:

- **Add** adds an operation ([Adding an operation](#adding-an-operation)).
- **Duplicate** copies the selected operation below itself, with its
  shapes and settings, as `<name> (2)`.
- **Delete** deletes the selected operation. Tabs you placed stay: they
  belong to the part, not to the operation ([Tabs](../../user-guide/tabs.md)).

Reordering, ticking, duplicating and deleting are each one step for
**Undo**: *Undo Reorder operations*, *Undo Disable “Panel”*, *Undo
Duplicate “Cut out”*, *Undo Delete “Cut out (2)”*.

A row whose second line reads **Cuts nothing** is an operation its tool
leaves with nothing to cut: a Pocket whose bit is wider than every
shape it was given, for instance. Its editor opens with the reason in a
banner. The program is still written, with nothing in it for that
operation, so look at it before you export.

The order matters. Cut the inside of a part before you cut the part
free, and cut holes and pockets while the stock is still held all round.
[Machining order and cut order](../../user-guide/machining-order.md) says more.

#### Two sides

In a project whose stock is cut from two sides
([Two-sided machining](../../user-guide/two-sided.md)), every operation belongs to the
**top side** or the **bottom side**. The switch at the right of the
step's title, **Top** and **Bottom**, says which side the list shows:
the list holds that side's operations in their order, **Add** adds to
that side, and the Viewport shows the stock as it lies for that side.
A row's right-click menu has **Move to the bottom side** (or **Move to
the top side**), which keeps every setting, one undo step. Every
top-side operation is cut before any bottom-side one, whatever their
places in the file; drag rows to order a side. A Photo V-Carve is cut
from the top side only. A project with one side has no switch.

An operation may have a **twin** on the other side, kept equal to it:
**Copy to the other side** on a row's menu makes one, and a twin's row
has a link glyph and the other side's name in gray
([Twins](../../user-guide/two-sided.md#twins)).

### Adding an operation

1. Select the shapes the operation is to cut: on the Viewport, or from
   the list on the **Design** step. The selection stays when you change
   step.
2. On the **Operations** step, click **Add** and choose the kind.


The menu lists the kinds the selection can take first. The others are
under a line, grayed, each with its reason. With nothing selected every
kind is grayed, and the menu says *Select shapes to add an operation*.

| Kind | Needs | Chapter |
| --- | --- | --- |
| **Profile** | Any shape. An open path is cut on the line, or to its left or right | [Profile](../../user-guide/profile.md#add-one) |
| **Pocket** | Closed shapes | [Pocket](../../user-guide/pocket.md#add-one) |
| **Drill** | Circles | [Drill](../../user-guide/drill.md#add-one) |
| **Bore** | Circles | [Bore](../../user-guide/bore.md#add-one) |
| **Engrave** | Any shape | [Engrave](../../user-guide/engrave.md#add-one) |
| **V-Carve** | Closed shapes | [V-Carve](../../user-guide/v-carve.md#add-one) |
| **Inlay** | Closed shapes | [Inlay](../../user-guide/inlay.md#add-one) |
| **Photo V-Carve** | A picture, not shapes | [Photo V-Carve](../../user-guide/photo-v-carve.md#add-one) |
| **Surface Rough** | A model, not shapes | [Surface Rough](../../user-guide/surface-rough.md) |
| **Surface Finish** | A model, not shapes | [Surface Finish](../../user-guide/surface-finish.md) |

In a project with a model, Surface Rough and Surface Finish are at the
head of the menu; in one without, they are listed grayed with *needs a
model*. A new surface operation cuts the selected models, or the
project's only model when none is selected, and starts with **No tool**:
its Tool picker lists only the bits it can cut with, and says why.

The new operation:

- cuts the selected shapes, in the order you selected them;
- is named for its kind and a number, `Engrave 1`;
- takes the project's first tool that suits the kind (a V-bit for a
  carve, an end mill for a Pocket), or **No tool** when the project has
  none;
- has the same starting values the command line gives that kind;
- opens in the Inspector, with its **Depth** saying **Required**.

A shape's row on the Design step has the same menu: right-click the row
and choose **Add operation**.

### The editor

The Inspector edits the selected operation. There is no OK button: each
field applies when you leave it, and is one step for Undo, *Undo Set
depth of “Panel”*.

- The **header** has the kind's glyph, the operation's name, and its
  kind. Click the name to change it, and press Enter. The name is written
  as a comment in the program.
- **Setup** is always open. It holds what the operation cannot cut
  without: its **Targets**, its **Tool**, and the one or two values that
  decide where the bit goes and how deep.
- Under it are **groups**, in the same order for every kind: **Depth**,
  **Strategy**, **Entry and leads**, **Corners and tabs**, **Order** and
  **Heights**. A kind has only the groups it has settings for. An Inlay
  adds **Male board** and **Cut-out**.

A group starts closed, and its header says what it holds: `Entry and
leads  Ramp 15°, lead`, `Heights  Safe Z 15 mm`. So the whole operation
reads at a glance, and nothing is set out of sight. Click a header to
open the group. The app remembers which groups you keep open, for each
kind of operation.

Hold the pointer on a row's label for a sentence on what it does, and
the name of the field it sets in the project file. Each kind's chapter
has a table of its rows beside those field names.

### Targets

The **Targets** row says what the operation cuts: the shape's name when
it is one, `outline`, or a count, `2 shapes`. While an operation is
selected its targets are outlined in its color on the Viewport and the
other shapes fade, and on the Design step each target's row has a mark.

There are three ways to change them.

**Edit targets.** Click the pencil in the Targets row. A bar across the
top of the Viewport says what you are doing, and the step panel shows
the Design step's list with a tick box on every row:


Click a shape on the Viewport, or its row, to add it or take it out. A
box dragged on the stock adds every shape it touches; with Alt (⌥ on
macOS) held it takes them out. Nothing else can be selected or moved
meanwhile. **Done**, or Enter, writes the new targets as one step for
Undo. **Cancel**, or Escape, leaves the operation as it was.

**The row's menu.** Select shapes first, then click **⋯** in the Targets
row: **Use selection** makes the selection the targets, and **Add
selection** adds it to them.

**A shape's menu.** While the operation is selected, right-click a
shape's row on the Design step: **Add to “Panel”**, or **Remove from
“Panel”**. Removing a shape from an operation deletes nothing.

An operation takes any shape you give it. A shape its kind cannot cut,
such as an open path in a Pocket or a square in a Drill, is skipped when
the toolpath is worked out, with a warning that names it.

A [Photo V-Carve](../../user-guide/photo-v-carve.md#add-one) has a **Picture** row in
place of Targets.

### The tool

The **Tool** row lists the project's tools that suit the kind, each with
its number and diameter. A V-Carve, an Inlay and a Photo V-Carve offer
carving bits only. **Add from library…**, at the foot of the list, opens
the [Tool Library](../../user-guide/tool-library.md#the-tool-library-sheet) to bring
another tool into the project. Tick one tool there and click **Add 1
tool to project**: it is added and chosen for this operation, in one
step. Several ticked tools are added and the operation keeps the tool
it had.

To change a tool's feed or speed, go to the
[Tools step](../../user-guide/tool-library.md#the-tools-step): they belong to the tool,
and every operation that uses it gets them.

### Required values, and values from the tool

A value DreamCarve will not guess is outlined in red and says
**Required** until you type it: a cut's **Depth**, a Photo V-Carve's
**Max depth**, an Inlay's four values. An operation with one missing
draws no toolpath, and nothing can be exported.

A value the **tool** can give is empty to begin with and shows the tool's
in gray: **Step-down** reads `tool's: 4 mm`, a Pocket's **Stepover**
`tool's: 40 %`. Leave it empty to follow the tool. Type a value to give
this operation its own; a small arrow then appears in the field, **Use
the tool's value**, which empties it again.


### Depth: a number, Through, Leave or To the middle

The **Depth** of a Profile, a Pocket, an Engrave, a Bore or a plain
Drill is one of four things. It stays one field: you see the depth in
millimeters (or inches), with the choice in front of it in gray.

| Choice | The field reads | It cuts |
| --- | --- | --- |
| A number | `12` | that far below the face it is cut from, as typed |
| **Through** | *Through ·* `18.2` | the stock's thickness, and on by the **Through-cut allowance** (Depth group) |
| **Leave at the bottom** | *Leave 0.50 mm ·* `17.5` | to that far above the far face of the stock, a skin |
| **To the middle** | *To the middle ·* `9.2` | half the thickness and past it by the through-cut allowance; two-sided projects only |

Through, Leave and To the middle are worked out from the **Thickness**
on the Stock step each time they are read, so they follow it: measure
the board again, type its thickness, and every such depth moves with
it. A number does not.

The choices are behind the **⋯** button at the right end of the Depth
row. Its menu lists **Depth** (a number), **Through**, **Leave at the
bottom** and, in a two-sided project, **To the middle**, each with what
it means, the one chosen ticked. **Leave at the bottom** starts at
0.5 mm (1/32 in in an inch project) and puts the cursor in the field
to change it. Typing a number into the field makes the depth that
number again; **Undo** brings the choice back.

The field also takes words:

| Type | It sets |
| --- | --- |
| `through` or `stock` | Through |
| `stock - 0.5`, `stock − 1/32 in` | Leave 0.5 mm, Leave 1/32 in |
| `middle` or `mid` | To the middle (two-sided projects only) |

`stock + 1` is refused: how far past the stock a cut goes is the
through-cut allowance's to say. So is `middle + 1`. No other name or
formula is read, and the file keeps the choice, not the words.

A depth is never filled in for you. A new operation's depth is empty
and says **Required**; under it, one click sets **Through** or, in a
two-sided project, **To the middle**, offered first.

A countersink Drill's depth follows its tool and takes none of the
choices. A V-Carve's, an Inlay's and a Photo V-Carve's depths are
carving depths and take none either; nor does an Engrave take To the
middle.

**With no thickness** a Through, Leave or To the middle depth cannot
be worked out. The field says *needs the stock's thickness*, nothing
is drawn for the operation, and the one error is the unset thickness.

**What is checked at the field.** A number deeper than the stock and
its allowance is an error, `depth_past_stock`, with **Make it Through**.
A Leave of the whole thickness is an error, `depth_leave_past_stock`. A
number that leaves less than 1 mm (0.04 in) above the far face is a
warning, `depth_short_of_through`, with **Make it Through** and **Leave
this much**: it is either a through cut that no longer reaches, or a
skin a Leave would keep. To the middle with an allowance of half the
thickness or more would cut through from one side; it is an error,
`depth_middle_through`.

When you change the **Thickness** on the Stock step, the step lists
under the field each operation whose plain depth went through at the
old thickness and does not at the new one, *`Cut out` went through at
12.00 mm and now leaves 0.70 mm*, with **Make it Through** for each
and, for several, **Make all Through**. Each is one undo step.

### Problems at a field

A warning or an error that is about one value marks that value's field,
as above: the field is outlined in amber for a warning and red for an
error, with a small mark inside it at the right, a triangle or a circled
cross. Nothing is written under the field, so the rows do not move when
a problem comes or goes. To read what is wrong:

- rest the pointer on the mark, or on the field. A tooltip gives the
  message, and the code of a warning;
- click in the field, or Tab to it. The line at the foot of the
  Inspector shows the message, above the field's help;
- click the mark. The [Warnings drawer](../../user-guide/warnings.md#in-the-app) opens
  with that row selected.

The group that holds the field opens by itself, and the editor's header
and the operation's row carry the mark too. A field with more than one
problem shows the worst, and its tooltip lists them all.

The app keeps a value that is out of range, so that you can see what you
typed, and says what is allowed:

```text
error: operations[op3].entry.helix.angle_deg is 60, expected an angle greater than 0 and at most 45 degrees
```

An error stops export until it is fixed. Text that is not a number is
not kept: the field goes back to the value it had, outlined in red with
the circled cross, whose tooltip says why and what the field takes, and
the project is unchanged.

Some problems belong to the whole operation, not to one field: a cut
deeper than the stock allows, or a shape too small for the bit. Those
are in the Warnings drawer, and mark the row and the header.

### When the toolpath is worked out

There is no Generate button. A moment after any change, the app works
out the toolpath of each operation the change affects, and only those.
The row shows a spinner, the old toolpath stays on the Viewport, faded,
and the status bar says *Generating 2 of 5…* with a **Stop** button. An
operation with an error that stops it, such as no shape left to cut or a
tool with no feed, draws nothing until the error is fixed.

The status bar's **Est.** is the estimated time of every enabled
operation. Hold the pointer on a row for the estimated time of the
program that operation is cut in.

[Toolpath preview](../../user-guide/toolpath-preview.md) says how to read what the
Viewport draws, and [Checking and exporting](../../user-guide/exporting.md) what happens
next.

### Stop after

Every kind has **Stop after** at the end of its **Order** group, and
**Note** under it while it is ticked. They are each operation's own: a
[twin](../two-sided.md) does not share them, and **Duplicate** does not
copy them.

| App label | File key | Default | Values | Notes |
| --- | --- | --- | --- | --- |
| **Stop after** | `stop_after` | absent | absent, or an object | The program ends after the operation. Absent from the file when off |
| **Note** | `stop_after.note` | `""` | text, at most 64 characters on one line | Left out of the file when empty |

```json
"stop_after": { "note": "Pin the stock through the four holes" }
```

How the programs are divided:

- The stop ends the program after the operation's last run on the
  stock. The enabled operations after it on the same side start a new
  program. This holds with **One program per tool** and with **One
  program for all tools**: a stop always ends the file, and tool
  changes inside each file are as before.
- Nothing is moved across a stop: the programs follow the list.
- The stock is not moved at a stop. The next program starts like any
  program: it rises to safe Z and starts the spindle, and it assumes
  nothing about where the bit was left. Its tools are numbered as any
  program's are.
- The first program after the stop has a comment line in its header,
  `( Stopped after op3 Screw holes: Pin the stock through the four
  holes )`, written in the characters a comment may hold. The export's
  steps, Program Details and the setup sheet say *Stop after op3 `Screw
  holes`: Pin the stock through the four holes. Leave the stock where it
  is.* before it. When it starts with the bit the program before ended
  with, its step is to keep that bit and work zero.
- File names number on through the stop: `plaque-1-T1.nc`,
  `plaque-2-T1.nc`; a two-sided project's are `-top-1-`, `-top-2-`.
- A stop composes with the turn of a two-sided project and with an
  Inlay's glue-up: each ends programs where it is. A stop on the Inlay
  itself adds no program, and the first program after the glue-up
  carries its note.
- Simulate pauses once at each stop, as at the turn.
- The operation-order hint `tool_change_avoidable` reads each stretch
  between stops alone.

| Code | Kind | Means |
| --- | --- | --- |
| `stop_note_invalid` | Error | The note is longer than 64 characters or has a line break |
| `stop_after_disabled` | Hint | The operation is unticked, so its stop is ignored |
| `stop_after_last` | Hint | Nothing enabled follows it on its side, so it ends no program |

[Rule 27](../safety-rules.md) holds every program to the stops.

