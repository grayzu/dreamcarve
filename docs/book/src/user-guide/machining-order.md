# Machining order and cut order

A project is cut in the order its operations are listed, top first.
DreamCarve never reorders them and never groups them by tool, because
the order carries what only you know: rough before finish, holes and
pockets before the cut that frees the part. This page shows how to set
the order, and the one setting that orders the cuts inside an
operation. [Operations and their order](../concepts/operations-and-order.md)
explains why it matters.

## Put the operations in order

On the **Operations** step, drag a row up or down by its grip. The list
is the **cut order**: the machine cuts the top row first. Each move is
one step for **Undo**.

Order the list the way you would cut by hand:

1. Holes, pockets and carving first, while the stock is held all round.
2. Roughing before finishing.
3. The Profile that cuts the part out last.

For example, the [plaque](../quick-start/plaque.md) lists a Bore of the
screw holes and an Engrave with the small end mill, then two Pockets and
the Profile that cuts the plaque out, with the large one. Every cut is
made while the plaque is still part of the board.

An unticked operation is left out of the programs and keeps its
settings.

## Fewer bit changes

Consecutive operations with the same tool make one **tool run**. By
default each tool run is a program of its own, and export lists them in
the order to run. A list that goes T1, T2, T1 fits the first bit twice;
DreamCarve points that out, and you can drag the rows together if the
order allows. [Projects with more than one
tool](post-processors.md#projects-with-more-than-one-tool) has the
choice of one program with tool changes.

## Machining order

One operation often cuts several shapes. **Machining order**, in the
operation's **Order** group, says how their passes interleave:

- **Full depth first**, the default: each shape is cut to its full depth
  before the next. Fewer moves between shapes.
- **Pass first**: the first pass on every shape, then the second on
  every shape, and so on. Every part stays held by full-thickness wood
  until the last pass, which helps small parts, thin stock or a vacuum
  table.

The same cuts are made at the same depths either way. An operation with
one shape cuts exactly the same under both. A Drill and a Bore have no
machining order: each hole is cut to depth before the bit moves on.

Within an operation, DreamCarve starts with the first shape drawn and
then goes to the nearest. A shape inside another is always cut before
the shape around it: a part's holes before its outline, so the part is
freed only by its last cut.

## Two sides

In a [two-sided](two-sided.md) project, every top-side operation is cut
before any bottom-side one, since the stock is turned over once. Drag
rows to order each side.

## Check it

`check` and the Warnings drawer look at the order and warn when it is
probably a mistake. The program is still written as listed.

- A later operation cuts inside a part an earlier Profile has cut free:
  it works on a loose piece. Drag it above the Profile.
- A later operation cuts deeper than half the stock inside a part held
  only by tabs: the part can flex or break a tab. Drag it above the
  Profile, or cut a hole in the same Profile as its part, which cuts
  holes first.
- A tool is fitted more than once: a hint that you could group its
  operations.

[Messages](warnings.md#operation-order) says what each one means.

## From the command line

The order is the order of the project file's `operations` list; no
command reorders it.

| In the app | Command |
| --- | --- |
| The order checks | `dreamcarve check <dcv>` |
| See the order of the cuts | `dreamcarve check <dcv> --preview <svg>` |

The rules for the next shape, the links between cuts and each check are
in [Cut order rules](../reference/cut-order.md).
