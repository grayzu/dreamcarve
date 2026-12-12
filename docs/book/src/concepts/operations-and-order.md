# Operations and their order

A drawing says what the part looks like. An **operation** says how to
cut it: one kind of cut, on some shapes or models, with one tool, to a
depth. A project holds as many operations as the job needs, and cuts
them in the order you list them.

## What an operation is

Every operation has the same parts:

- **a kind**, which says how the bit moves;
- **targets**: the shapes, pictures or models it cuts;
- **a tool**, whose diameter, shape and feeds it uses;
- **a depth**, and how many passes to reach it;
- **heights**: its safe Z, and how far below the stock it may cut.

The kinds, by what they cut:

| Kind | Cuts |
| --- | --- |
| **Profile** | round an outline, inside, outside or on the line: a cut-out or a hole through |
| **Pocket** | everything inside an outline, to a flat floor, leaving islands |
| **Engrave** | along a line, with the bit's center on it |
| **Drill**, **Bore** | holes: a plunge the bit's size, or a spiral to the size you drew |
| **V-Carve**, **Inlay**, **Photo V-Carve** | with a V-bit or a tapered ball nose: lettering, an inlay pair, a picture |
| **Surface Rough**, **Surface Finish** | a 3D model: clear the stock above it, then follow its surface |

The tool gives the operation its feed rate, plunge rate and spindle
speed. DreamCarve never invents one: a tool without them stops the
export until you set them.

## Passes

A bit cannot take a deep cut in one go. An operation goes down in
**passes**, each at most the **step-down** deeper than the last. You
choose how the passes are divided: **Even**, where every pass is the
same depth, or **Full steps first**, where every pass is a whole
step-down and the remainder comes last. The number of passes is the
same either way.

A Pocket also steps sideways, by the **stepover**: how far apart its
rings or lines are, as a share of the bit's width.

## The order of operations

Operations run in the order of the list, top first. DreamCarve never
reorders them and never groups them by tool, because the order carries
your intent: rough before finish, holes and pockets before the cut that
frees the part.

That last one matters most. Once a Profile cuts a part free, a later
cut inside the part works on a loose piece; with tabs, on a piece held
by a few small bridges. Cut the details first and the outline last.
DreamCarve warns you when a later operation cuts inside a part an
earlier one freed, or deep inside one held only by tabs.

<!-- TODO(diagram): an operation list, Engrave, Pocket, Drill, then
Profile outside with tabs; arrows showing the details cut while the
board is whole, and the Profile last. -->

## Tool runs and programs

Consecutive operations with the same tool make one **tool run**. Two
tools used as T1, T2, T1 make three tool runs, and the bit is fitted
twice; DreamCarve points that out, but never moves an operation for you.

By default each tool run is a program of its own, and export lists them
in the order to run. Before each later program you fit the bit it names
and set Z zero with it. If your controller and sender stop reliably at a
tool change, you can choose one program with tool changes instead.

An unticked operation is left out of the programs, keeps its settings,
and does not split a tool run.

## The order inside an operation

One operation often cuts several shapes. Its **machining order** says
how their passes interleave:

- **Full depth first**: each shape is cut to its full depth before the
  next. Fewer moves between shapes.
- **Pass first**: the first pass on every shape, then the second on
  every shape, and so on. Every part stays held by full-thickness wood
  until the last pass, which helps small parts and thin stock.

Either way, the same cuts are made at the same depths; only the order
changes. Shapes are visited nearest first, starting from the first one
drawn, and a shape inside another is always cut before the shape around
it.

Between two cuts the bit **links**: it lifts to safe Z, moves across and
comes down again, or, where the whole move lies in material this
operation has already cut, it stays down and cuts across. It never moves
through uncut material below safe Z.

## Two sides

In a project cut from two sides, every operation belongs to the top
side or the bottom side. All of the top side's operations are cut
first, in list order, then all of the bottom side's. An operation can
have a **twin** on the other side that keeps the same settings. See
[Two-sided machining](two-sided.md).

## When the toolpath is worked out

There is no Generate button. A moment after you change anything, the
app works out again the toolpath of each operation the change affects,
and the Viewport shows it. Export writes the programs from the same
toolpaths, then checks every line of them.

## What it means for you

- Add operations on the Operations step, and drag rows to reorder them:
  [Operations in the app](../user-guide/operations.md).
- Put the cut-out last: [Machining order and cut
  order](../user-guide/machining-order.md).
- Give every tool its feeds before export: [Tool
  library](../user-guide/tool-library.md).
- Run the programs in the order export lists, with the bit each one
  names: [Checking and exporting](../user-guide/exporting.md).

## See also

- [Shapes, holes and islands](shapes-holes-islands.md), for which shapes
  an operation cuts.
- [Post-processors](../user-guide/post-processors.md#projects-with-more-than-one-tool),
  for one program or several.
