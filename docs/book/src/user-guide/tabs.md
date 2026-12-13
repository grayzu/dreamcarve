# Tabs

When a [Profile](profile.md) cuts a part all the way through, the part
comes loose on the last pass. A loose part can be thrown by the bit, or
catch it and spoil the edge. **Tabs** are short bridges of material left
uncut along the outline. They hold the part in the stock until the
program ends, and you cut them by hand afterwards.

A tab belongs to the part, not to an operation. Every Profile that cuts
its outline rises over it, and it moves with its shape when you move,
turn or resize the shape. On the Viewport a tab is a heavy white mark
across the cut, as long as the tab is wide. The **Design** step lists
the tabs under **Tabs**, grouped by outline.

## Place tabs from a Profile

A new Profile has a **Tab request** in its Setup: the switch is on, with
a **Count** of 4. A request is cut as the tabs it describes, and they
are worked out again whenever the shape or the operation changes.
**Place tabs** turns them into tabs you can see, select and drag.

1. On the **Operations** step, select the Profile.
2. In **Setup**, set **Placement** to **Count** and type how many tabs
   each outline gets. Or choose **Distances** and type where each tab
   goes, measured along the bit's path from its start, separated by
   commas.
3. Open **Corners and tabs** to set the **Tab width**, **Tab height** and
   **Tab shape**.
4. Click **Place tabs**.

On the plaque's `Cut out` this places four tabs, *Undo Place 4 tabs*.
The **Tab request** switch goes off, since the request is now placed.
The program does not change: the estimated time is the same. To start
again, delete the tabs, turn **Tab request** back on, and place them
again.

Two switches in **Corners and tabs** decide where the tabs land:

- **Avoid corners**, on for a new Profile, slides a tab that lands on a
  corner of the cut along to a straight stretch. A tab on a corner is
  hardest to cut off cleanly.
- **On holes**, off for a new Profile, gives holes tabs too. Without it,
  each hole's slug comes loose, which is what you usually want: it is
  waste.

On a short outline, such as a small hole, tabs could cover most of the
cut and the part would never come free. A Count then places fewer tabs
there, but always at least one on a part, and DreamCarve tells you.

## Set a tab's size

Click a tab's mark on the Viewport, or its row on the Design step. A
click on a mark selects the tab, not the shape under it. Its
**Properties** show:

![The Design step of the plaque with a tab selected: under Tabs, "outline · 4 tabs" and the four tabs with where they are, tab1 selected; on the Viewport tab1's mark at the top of the cut-out in the accent color and the other three in white; in the Inspector "Properties · tab1", Width 8 mm, Height 3 mm, Shape Rect, Position 82.85, 113.17, "Crossed by: Cut out." and a Delete button](figures/app/tabs-selected.png)

- **Width**: how long the tab is along the outline.
- **Height**: how high the tab's top stands above the bottom of the
  stock. A new Profile's tabs are 3 mm.
- **Shape**: **Rect**, with square shoulders, or **Smooth**, a ramp up
  and down. The bit never stops over a smooth tab, which leaves fewer
  marks, but the tab holds less: make it wider or taller for a heavy
  part.
- **Position**: where the tab is. Drag the tab to change it.
- **Crossed by**: the Profiles that rise over the tab.

Shift-click another tab's row, or its mark, to select several. The
Properties then set them all at once, *Undo Edit 2 tabs*.

## Move and delete tabs

**Drag** a tab's mark along the cut. It stays on its outline, and lands
at the point of the outline nearest the pointer when you let go: *Undo
Move tab*.

Press **Delete** with tabs selected, or click **Delete** in their
Properties, to remove them. Deleting a shape deletes the tabs on it.

## The Tab tool

The **Tab tool** adds one tab at a time, where you click. It is
**Shape ▸ Tab Tool**, and the T key. In a one-sided project it has no
button on the Viewport, since **Place tabs** places most tabs for you;
in a two-sided project it is in the tool strip, for the parts' own tabs.

1. Choose **Shape ▸ Tab Tool**, or press T.
2. Click an outline where you want a tab. Each click adds one, *Undo Add
   tab*, and selects it.
3. Press Escape, or T again, when you are done.

A new tab has the width, height and shape you last gave a tab, so set
one tab as you want them and the rest follow.

![The plaque with the Tab tool on and two tabs added with it: a fifth tab on the cut-out's left side, and "tab6" on the square, selected; the list shows "outline · 5 tabs" and "square · 1 tab"; the Inspector says of tab6 "No enabled Profile crosses it, so nothing is left there; it is drawn hollow."; the status bar counts 1 warning](figures/app/tabs-tool.png)

A tab holds something only where a Profile cuts through. The square in
the picture is a pocket, so no Profile crosses the tab on it: the tab
does nothing, is drawn hollow, and has a warning. Delete it, or cut that
outline with a Profile.

The Tab tool and a drag put a tab's **Position** on the outline you
drew; **Place tabs** puts it on the bit's path, half a bit outside the
outline. Both are cut the same way.

## Tabs in a two-sided project

In a [two-sided](two-sided.md) project a tab belongs to the shape, not
to a side. It sits in the middle of the stock's thickness, and every
Profile of either side that cuts the outline leaves it. You set its
**Thickness**, not a Height.

1. Select the shape on the **Design** step.
2. Under **Tabs** in its Properties, set **Count** and click **Add
   evenly**. Or click **Place tabs** and click the outline where each
   tab goes, from the Top or the Bottom view.
3. Click a tab to set its **Width**, **Shape** and **Thickness**. The
   panel says the bridge both sides leave: *Leaves a bridge of 3.00 mm:
   Cut out (top), Cut out (bottom)*.

A new tab is 3 mm thick, or a third of thinner stock. With both
Profiles cut *To the middle*, the bridge is exactly that thick. A
Through cut from one side alone leaves the tab from the far face up to
its top, since a bit from above cannot pass under it.

A Profile in a two-sided project has no **Tab request**: its Setup says
that tabs belong to the shape, with **Place tabs**. A model has tabs of
its own too: see [Tabs on a model](two-sided.md#tabs-on-a-model).

## Check it

On the **Simulate** step, check that each tab stands in the cut before
you export. Export checks it too: a program that would cut into a tab,
such as a Pocket that clears across one or a second Profile of the same
outline that does not rise over it, is not written
([safety rule 28](../reference/safety-rules.md)). Nor is a cut into a
model's tab by anything but a surface operation: a Profile round a
model does not rise over the model's tabs. The warnings you are most likely to see:

- *Tabs on … touch or overlap*: they are joined into one longer tab. Use
  fewer or narrower tabs.
- *Tabs on … would cover more than half of its tool path*: the outline
  is too short for its tabs, so fewer are cut.
- *The tab top is … but the deepest pass stops at …*: the cut does not
  reach the tab's top, so the tabs change nothing.
- *Tab … is on …, which this operation cuts as a hole*: the tab holds a
  slug of waste. Delete it unless you mean to keep the slug.

## Cut the tabs off

With the machine stopped, cut each tab with a sharp knife, a chisel or
a flush-cut saw, then sand the stub flush. Tabs on thin or brittle
material can be lower; tabs on a heavy part can be wider or more
numerous. A model's tabs are thick: cut them with a hand saw.

## From the command line

| In the app | Command |
| --- | --- |
| **Place tabs** | `dreamcarve tabs place <dcv> <op>` |
| **Place tabs** with a **Count** | `dreamcarve tabs place <dcv> <op> --count 4` |
| **Place tabs** at **Distances** | `dreamcarve tabs place <dcv> <op> --at <d1,d2,…>` |
| The list under **Tabs** | `dreamcarve tabs list <dcv>` |
| **Delete** | `dreamcarve tabs clear <dcv> --tab <id>` |
| **Place tabs** on a shape, two-sided | `dreamcarve tabs add <dcv> <shape> --at <X,Y> --thickness 3` |
| **Add evenly**, two-sided | `dreamcarve tabs place <dcv> <op> --count 4` |

Every field, option, rule and message is in the [Tabs
settings](../reference/operations/tabs.md) reference.
