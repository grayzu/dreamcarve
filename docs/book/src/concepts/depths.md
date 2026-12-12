# Depths

Every cut has a depth: how far below the face it is cut from the bit
goes. You can type a number, or choose one of three depths that follow
the stock's thickness. This page explains the three choices, so each
operation's page can simply name them.

## Measured from the face you cut

A depth is measured down from the face the operation is cut from: the
stock top, or, for the bottom side of a
[two-sided](two-sided.md) job, the face that is up once the stock is
turned over. A depth of 6 mm in 18 mm stock stops 6 mm below that face
and leaves 12 mm under the cut.

## Four kinds of depth

| Choice | Cuts to |
| --- | --- |
| A number | that far below the face, as typed |
| **Through** | the whole thickness, and on by the **Through-cut allowance** |
| **Leave at the bottom** | a set distance above the far face, leaving a skin |
| **To the middle** | half the thickness, and on by the through-cut allowance |

**Through** is the depth of a cut-out. With the allowance at 0 it stops
exactly at the stock bottom, and plywood often leaves a thin skin of
fibers there. Set an allowance, typically 0.2 mm, and the cut goes that
much further, into the spoilboard under the stock. You never add the
allowance to the depth yourself, and no cut goes further below the
stock than it.

**Leave at the bottom** keeps a skin of a set thickness, 0.5 mm to
start, however thick the board is: a pocket that must not break
through, or a cut-out you finish by hand.

**To the middle** is for a two-sided job: a Profile or a Pocket cut
halfway from each face, so the two cuts meet. The allowance carries
each one a little past the middle, so the two overlap and nothing is
left between them.

<!-- TODO(diagram): a section through 18 mm stock with four cuts side by
side: a 6 mm number, Through reaching 0.2 mm into the spoilboard, Leave
0.5 mm above the far face, and two To the middle cuts from each face
overlapping by the allowance. -->

## Why the choices follow the thickness

Boards are never quite the size printed on them. You measure the
stock, type its **Thickness** on the Stock step, and every Through,
Leave and To the middle depth is worked out from it again. Measure the
next board, type 18.4 instead of 18, and every cut-out still goes
through.

A typed number does not follow. A cut-out typed as `18` in a board you
later measure at 18.4 mm leaves 0.4 mm uncut at the bottom. When you
change the thickness, the Stock step lists each typed depth that went
through before and no longer does, and offers to make it Through.

The choices need a thickness to work from. Until the stock has one, an
operation with such a depth draws nothing, and the only problem shown
is the missing thickness.

## Which operations take a choice

A Profile, a Pocket, a Bore, a Drill and an Engrave take all three
choices, except that an Engrave never goes To the middle, and To the
middle is offered only in a two-sided project. A countersink Drill's
depth follows its bit. A V-Carve, an Inlay and a Photo V-Carve have
carving depths, measured into the face they carve, and take no
choice.

## What is checked

DreamCarve never fills in a depth for you: a new operation's depth is
empty until you set it. Then it checks the depth against the stock:

- A number deeper than the stock and its allowance is an error.
- A number that leaves less than 1 mm above the far face is a warning:
  it is either a through cut that no longer reaches, or a skin you
  meant to keep. The field offers to make it Through, or to leave that
  much on purpose.
- A Leave as thick as the stock, or To the middle with an allowance of
  half the thickness or more, is an error.

Whatever the depth, no move goes below the stock bottom by more than
the through-cut allowance. [Safety rules](../reference/safety-rules.md)
lists that check as rule 1.

## What it means for you

- Use **Through** for every cut-out, and set a small through-cut
  allowance: [Profile](../user-guide/profile.md).
- Use **Leave at the bottom** for a skin you want to keep on purpose.
- Use **To the middle** for a cut made from both faces: [Two-sided
  machining](../user-guide/two-sided.md).
- Measure the board and type its thickness before you export:
  [Stock, origin and heights](../user-guide/stock-and-origin.md).

## See also

- [Operations in the app](../user-guide/operations.md#depth-a-number-through-leave-or-to-the-middle),
  for the Depth field, its ⋯ menu and the words it takes.
- [Stock, work zero and heights](stock-origin-heights.md), for where
  depths are measured from.
- [Messages](../user-guide/warnings.md#depths-and-twins), for the
  depth checks' messages.
