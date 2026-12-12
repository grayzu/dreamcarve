# The safety checks

A G-code program drives a real machine with a sharp bit turning fast. A
wrong number can break a bit, cut into a clamp or ruin a board.
DreamCarve checks every program it writes before it lets you have it.
This page explains what that check is, and where it stops.

## The program is read back

When you export, DreamCarve writes the program, then reads the text back
the way your controller will, move by move, and checks every line
against rules worked out from the project. It does not trust its own
toolpath: it works out again, from your shapes, models, stock and
tools, where each operation may cut.

If any line breaks a rule, the export fails and nothing is written.
There are no safety warnings, only errors. DreamCarve's own operations
are not expected to fail a rule; if one does, that is a bug worth
reporting with the project file.

## What the rules promise

The rules are numbered, and [Safety rules](../reference/safety-rules.md)
lists them all. In plain words, a program DreamCarve writes:

- **never cuts below the stock bottom**, except by the through-cut
  allowance you set on an operation, and never below a surface
  operation's floor;
- **moves fast only at a safe height**: rapid moves stay at or above
  safe Z, and drop only straight down into air;
- **uses only feeds you set**: every cut runs at the tool's feed rate or
  plunge rate, and nothing goes down faster than the plunge rate;
- **runs the spindle before it cuts**, and stops it at the end, or
  pauses for you to switch the router on and off;
- **stops only at a safe height**, and lifts again after every stop,
  since you may have touched the machine;
- **keeps the cut on the stock**: the bit's edge stays inside the stock
  you set;
- **cuts only each operation's own material**: a Pocket stays inside
  its outline and off its islands, a Profile in the waste, a V-bit's
  whole cone in its shapes, a surface operation out of its model and
  out of what it must keep;
- **keeps a two-sided job straight**: each program belongs to one side,
  the bottom side is the exact mirror of the top, and the part is never
  left loose.

It also checks that every line is plain text your controller will
accept, and that no command could mirror, scale or move the work in a
way the project did not ask for.

<!-- TODO(diagram): a pocket in section: the stock bottom and the
through-cut allowance below it; safe Z above the stock; the bit's
rapid straight down stopping above the stock top; the cut kept inside
the outline. -->

## What DreamCarve never guesses

Some values only you can know. DreamCarve has no default for the
stock's thickness, an operation's depth, or a tool's feed rate, plunge
rate and spindle speed. Until you type them, it will not export. That is
deliberate: a guessed thickness is a cut into the spoilboard, and a
guessed feed is a broken bit.

## What it cannot check

The check knows only what the project tells it. It cannot see your
workshop, so these are yours:

- **The stock**: that it is as thick as you typed, and sits where the
  origin says.
- **Work zero**: that you set X, Y and Z zero where the project says,
  with the bit you cut with.
- **The bit**: that the bit in the collet is the one in the project,
  with that diameter and angle.
- **Clamps and fixtures**: the bit cuts through anything in its path
  below safe Z. Export prints where the bit's edge reaches; keep clamps
  outside it.
- **The machine**: its travel, and whether it was homed.
- **The feeds**: DreamCarve uses your values exactly, but cannot tell
  whether they suit your bit and your wood.
- **The turn**: in a two-sided job, that the stock went back exactly
  where it was, the right way round.
- **Tabs**: whether a tab is strong enough to hold against the bit.

## A clean simulation is not a safety check

The [simulation](../user-guide/simulation.md) shows the stock as the
programs cut it, and points out uncut material and gouges. It reads the
programs; it never changes them, and no program depends on it. A clean
simulation and a passed export mean the program does what the project
says. Neither means the project is right for the board on your machine.

## What it means for you

- Measure the stock, and type every value DreamCarve asks for.
- Read what export prints: the programs in order, the bit for each, the
  extents and the pauses.
- Set work zero with the first bit, and Z zero again with every new bit.
- Air-cut every new program with Z zero well above the stock.
- Stay at the machine, with the emergency stop in reach.

The full checklist is [Before every cut](../user-guide/safety.md#before-every-cut).

## See also

- [Safety](../user-guide/safety.md), the guide page.
- [Safety rules](../reference/safety-rules.md), every rule by number.
- [Stock, work zero and heights](stock-origin-heights.md).
