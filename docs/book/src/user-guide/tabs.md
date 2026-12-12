# Tabs

When a Profile cuts a part all the way through, the part comes loose on the
last pass. A loose part can be thrown by the bit or catch it and spoil the
edge. **Tabs** are short bridges of material left uncut along the outline.
They hold the part in the stock until the program ends. You cut them by
hand afterwards.

A tab belongs to the part, not to an operation. Each one is placed on one
outline of one shape, at one point, and has its own width, height and
shape. Every enabled Profile that cuts that outline rises over it. The
project keeps its tabs in one list, `tabs`, after the operations. A tab
moves with its shape: move, rotate, mirror or scale the instance and the
tab goes with it.

In the app you place tabs with **Place tabs** or the **Tab tool**, and
drag them where you want them ([In the app](#in-the-app)). From the
command line you place tabs with `dreamcarve tabs place`, look at them
with `tabs list`, and remove them with `tabs clear`. `init` writes the coaster's four
tabs as a [tab request](#tab-requests) on its Profile, which is cut as the
tabs it places. The first `tabs` command that saves the project writes
them as placed tabs.

## In the app

In the app a tab is something you can see, select and drag. Tabs are
drawn on the Viewport as heavy white marks across the cut, as long as the
tab is wide, and listed under **Tabs** on the **Design** step, grouped by
the outline they are on.

There are two ways to make them.

### Place tabs

A new Profile has a **Tab request** in its Setup: the switch is on, with
a **Count** of 4. The request is cut as the tabs it describes, and they
are worked out again whenever the shape or the operation changes.

**Place tabs**, beside the switch, turns the request into placed tabs,
which then stay where they are until you move them:

1. On the **Operations** step, select the Profile.
2. In **Setup**, set **Placement** to **Count** and type the count, or to
   **Distances** and type where each tab goes, measured along the bit's
   path from its start, separated by commas.
3. Open **Corners and tabs** to set the **Tab width**, **Tab height** and
   **Tab shape**, and whether to put tabs **On holes** and to **Avoid
   corners** ([Tab requests](#tab-requests) says what each does).
4. Click **Place tabs**.

On the plaque's `Cut out` this places four tabs, *Undo Place 4 tabs*. The
**Tab request** switch goes off, since the request is now placed, and the
program is the same program: the estimated time does not change. It is
what `dreamcarve tabs place` does for that operation
([Placing tabs](#placing-tabs)).

To start again, delete the tabs, turn **Tab request** back on, and place
them again.

### A tab's Properties

Click a tab's mark on the Viewport, or its row on the Design step. A
click on a mark selects the tab, not the shape under it.

![The Design step of the plaque with a tab selected: under Tabs, "outline · 4 tabs" and the four tabs with where they are, tab1 selected; on the Viewport tab1's mark at the top of the cut-out in the accent color and the other three in white; in the Inspector "Properties · tab1", Width 8 mm, Height 3 mm, Shape Rect, Position 82.85, 113.17, "Crossed by: Cut out." and a Delete button](figures/app/tabs-selected.png)

| Row | What it is | In the project file |
| --- | --- | --- |
| **Width** | How long the tab is along the outline | `width_mm` |
| **Height** | How high the tab's top stands above the bottom of the stock | `height_mm` |
| **Shape** | **Rect**, with square shoulders, or **Smooth**, a ramp up and down | `shape` |
| **Position** | Where the tab is on the stock. It is not typed: drag the tab | `x_mm`, `y_mm` |
| **Crossed by** | The enabled Profiles that rise over the tab | |

Shift-click another tab's row, or its mark, to select several. The
Properties then set them all at once, *Undo Edit 2 tabs*.

### Moving and deleting

**Drag** a tab's mark along the cut. It stays on its outline, and lands
at the point of the outline nearest the pointer when you let go. A drag
is one step for Undo, *Undo Move tab*.

Press **Delete** with tabs selected, or click **Delete** in their
Properties, to remove them. Deleting a shape deletes the tabs on it.

A tab belongs to its shape. Move, turn or resize the shape on the Design
step and its tabs go with it.

### The Tab tool

The **Tab tool** adds one tab at a time, where you click. It is
**Shape ▸ Tab Tool**, and the T key. In a one-sided project it has no
button on the Viewport, since a Profile's **Place tabs** places most
tabs for you; in a two-sided project it is in the tool strip, for a
model's own tabs ([Two-sided machining](two-sided.md#tabs-on-a-model)).

1. Choose **Shape ▸ Tab Tool**, or press T.
2. Click an outline where you want a tab. Each click adds one, *Undo Add
   tab*, and selects it.
3. Press Escape, or T again, when you are done.

A new tab has the width, height and shape you last gave a tab, so set one
tab as you want them and the rest follow.

![The plaque with the Tab tool on and two tabs added with it: a fifth tab on the cut-out's left side, and "tab6" on the square, selected; the list shows "outline · 5 tabs" and "square · 1 tab"; the Inspector says of tab6 "No enabled Profile crosses it, so nothing is left there; it is drawn hollow."; the status bar counts 1 warning](figures/app/tabs-tool.png)

A tab holds something only where a Profile cuts through. The square in
the picture is a pocket, so no Profile crosses the tab on it: the tab
does nothing, is drawn hollow, and has the warning `tab_not_crossed`
([Which cuts rise over a tab](#which-cuts-rise-over-a-tab)). Delete it,
or cut that outline with a Profile.

The Tab tool, and a drag, put a tab's **Position** on the outline you
drew. **Place tabs** puts it on the bit's path, half a bit outside the
outline. Both are cut the same way: a tab is cut at the point of its
outline nearest its Position.

## Placing tabs

### Evenly round each outline

```sh
dreamcarve tabs place coaster.dcv op1 --count 4
```

This spaces four tabs evenly along each tool path Profile `op1` cuts, and
saves the project. It prints one line per new tab, then a total:

```text
Placed `tab1` on `coaster` (instance `i1`, profile 0) 35.343 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
Placed `tab2` on `coaster` (instance `i1`, profile 0) 106.029 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
Placed `tab3` on `coaster` (instance `i1`, profile 0) 176.715 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
Placed `tab4` on `coaster` (instance `i1`, profile 0) 247.4 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
4 tab(s) placed; coaster.dcv saved with 4 tab(s).
```

| Option | Meaning |
| --- | --- |
| `--count N` | Tabs per tool path, spaced evenly. 1 to 255. |
| `--width MM` | Length of each tab along the outline, as it is left on the part. Default 8. |
| `--height MM` | Height of the tab top above the stock bottom. A rect tab is this thick all along; a smooth tab is this thick at its middle. Default 3. |
| `--shape rect\|smooth` | `rect` (square shoulders, the default) or `smooth` (a triangle: straight ramps up and down). See [What the bit does over a tab](#what-the-bit-does-over-a-tab). |
| `--on-holes` | Put tabs on holes too. Without it holes get none. See [Parts with holes](#parts-with-holes). |
| `--allow-corners` | With `--count`, leave each tab where the even spacing puts it, on a corner too. Without it a tab on a corner slides off it, as a request with `avoid_corners` does. See [Tabs off corners](#tabs-off-corners). |
| `--replace` | Remove the tabs the operation cuts round first, as `tabs clear <dcv> <op>` does, and place the new ones instead. See [Changing an operation's tabs](#changing-an-operations-tabs). |

`--count` follows the rules below: tabs slide off corners unless
`--allow-corners` ([Tabs off corners](#tabs-off-corners)), no tabs on holes
unless `--on-holes`, and fewer tabs on an outline too short for them, but
at least one on a part ([Outlines too short for the
tabs](#outlines-too-short-for-the-tabs)). The spacing starts from where
the Profile's cut starts, its [start point](../reference/operations/profile.md#start-point) when
it sets one.
The tabs are placed for that Profile's bit and side: each one is on the
tool path, the bit's radius off the outline for an Inside or Outside cut.

On a project `init` wrote, the Profile already asks for four tabs, and
`tabs place` places that request first ([What every `tabs place`
does](#what-every-tabs-place-does)), so the command above places just
those four. To have three instead, give `--replace`:

```sh
dreamcarve tabs place coaster.dcv op1 --count 3 --replace
```

### At distances along the outline

```sh
dreamcarve tabs place coaster.dcv op1 --at 0,70.686 --replace
```

This puts one tab at each distance, in millimeters, along every outline
the operation cuts, measured from the outline's first vertex as you drew
it. The distance is measured on the shape as drawn, before any scale in
its instance's transform. A distance longer than a closed outline wraps
round; on an open path it stops at the ends. Holes are skipped unless
`--on-holes` is given. `--width`, `--height` and `--shape` work as with
`--count`.

These tabs are on the outline itself, and they are cut as placed: none is
dropped because the outline is short, and none moves off a corner. `tabs place` warns when they touch
or overlap (`tabs_overlap`) or cover more than half of a tool path
(`tabs_cover_most_of_contour`). The coaster's circle starts at its
rightmost point, so the two tabs above go there and a quarter of the way
round, at its bottom.

### An operation's own request

```sh
dreamcarve tabs place coaster.dcv op1
```

With neither `--count` nor `--at`, `tabs place` places the operation's
[tab request](#tab-requests) and sets it to `null`. An operation with no
request is a usage error (exit code 2):

```text
error: operation `op1` has no tab request to place; give --count or --at
```

### What every `tabs place` does

- It adds tabs, unless you give `--replace` ([Changing an operation's
  tabs](#changing-an-operations-tabs)). A tab exactly like one already
  there, on the same outline at the same point with the same size and
  shape, is not added again. When new tabs go on an outline that already
  had tabs, it says so after the total:

  ```text
  Note: `coaster` (instance `i1`, profile 0) already had 4 tab(s); this adds 6 more. To swap them instead, give --replace.
  ```

- New tabs take the next free id: `tab5` after `tab4`, even when `tab2`
  was removed, or when `--replace` removed `tab1` to `tab4`.
- It first places the tab request of every enabled Profile, so the file
  it saves holds placed tabs only.
- It works only on a Profile. Another kind fails (exit code 1), and so
  does an operation the project does not have:

  ```text
  error: operation `o2` is a pocket operation; only a Profile cuts tabs
  error: operation `op9` is not in coaster.dcv
  ```

### Changing an operation's tabs

```sh
dreamcarve tabs place coaster.dcv op1 --count 6 --replace
```

`--replace` removes the tabs the operation cuts round, the same ones
`tabs clear coaster.dcv op1` removes, then places the new ones, and saves
once. Tabs on outlines the operation does not cut round stay. It prints
each tab it removed, then each it placed, then a total:

```text
Removed `tab1` on `coaster` (instance `i1`, profile 0) 35.343 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
...
Removed `tab4` on `coaster` (instance `i1`, profile 0) 247.4 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
Placed `tab5` on `coaster` (instance `i1`, profile 0) 23.562 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
...
Placed `tab10` on `coaster` (instance `i1`, profile 0) 259.181 mm along it: 8 mm wide, top 3 mm above the stock bottom, rect
4 tab(s) removed and 6 placed; coaster.dcv saved with 6 tab(s).
```

A tab is on the part, so every Profile that cuts its outline rises over
it: replacing a finish pass's tabs replaces the cut-out's too. When the
new tabs leave a part that an enabled Profile cuts through the stock with
no tab, `--replace` prints the same note as `tabs clear` ([Removing
tabs](#removing-tabs)). A new tab on a hole (`--on-holes`) warns
`tab_on_hole` once, as with any `tabs place` ([Parts with
holes](#parts-with-holes)). `--replace` needs `--count` or `--at`;
without either it is a usage error (exit code 2).

## Listing tabs

```sh
dreamcarve tabs list coaster.dcv
```

```text
ID    INSTANCE  PROFILE  AT_MM    OFF_MM  X_MM    Y_MM    WIDTH_MM  HEIGHT_MM  SHAPE  HOLDS_SLUG  CUT_BY
tab1  i1        0        35.343   3.175   84.065  15.935  8         3          rect   no          op1
tab2  i1        0        106.029  3.175   15.935  15.935  8         3          rect   no          op1
tab3  i1        0        176.715  3.175   15.935  84.065  8         3          rect   no          op1
tab4  i1        0        247.4    3.175   84.065  84.065  8         3          rect   no          op1
1 operation(s) hold a tab request, listed as the tabs it places; any `tabs` command that saves the project writes them.
```

| Column | Meaning |
| --- | --- |
| `ID` | The tab's id, for `tabs clear --tab`. |
| `INSTANCE`, `PROFILE` | The shape and which of its outlines, counted from 0. |
| `AT_MM` | How far along the outline, from its first vertex as drawn, the tab meets it. |
| `OFF_MM` | How far the tab's point is from the outline, as cut (after the instance's transform): 0 for a tab placed with `--at`, the bit's radius for one placed with `--count` or from a request. More than the tab's width plus the bit warns `tab_off_outline` ([A placed tab in the file](#a-placed-tab-in-the-file)). |
| `X_MM`, `Y_MM` | The tab's point, in the shape's own coordinates (its definition), not the stock's. |
| `WIDTH_MM`, `HEIGHT_MM`, `SHAPE` | The tab's size and shape. |
| `HOLDS_SLUG` | `yes` for a tab placed on a hole with `--on-holes` or from a request with `on_holes`, which `check` and `export` do not warn `tab_on_hole` for; `no` for the others; `-` for a tab from a version 14 file, which did not record it ([Parts with holes](#parts-with-holes)). |
| `CUT_BY` | The enabled Profiles that rise over the tab, or `-` for none. |

The last line appears when an enabled Profile still holds a tab request,
as the coaster's does after `init`. The table shows those tabs as they
would be placed; `list` does not save the file. A project with no tabs
prints `coaster.dcv has no tabs.`

## Removing tabs

```sh
dreamcarve tabs clear coaster.dcv              # every tab
dreamcarve tabs clear coaster.dcv op1          # the tabs the Profile op1 cuts round
dreamcarve tabs clear coaster.dcv --tab tab2   # one tab; repeat --tab for more
```

`tabs clear` saves the project and prints how many tabs it removed and
how many are left. Like `tabs place`, it first places every enabled
Profile's tab request, so clearing all tabs also clears what `init`
asked for. A `--tab` id the project does not have fails (exit code 1)
and changes nothing.

`tabs clear <dcv> <op>` takes a Profile only. A tab is on the part, so
every Profile that cuts its outline rises over it: clearing a finish
pass's tabs clears the cut-out's too. When the tabs removed leave a part
that an enabled Profile cuts through the stock with no tab, `tabs clear`
says so:

```text
Note: operation `op1` now cuts `coaster` (instance `i1`, profile 0) through the stock with no tab, so the part comes loose on its last pass.
```

## A placed tab in the file

```json
"tabs": [
  {
    "id": "tab1",
    "instance": "i1",
    "profile": 0,
    "x_mm": 84.0648714595208,
    "y_mm": 15.935129303418655,
    "width_mm": 8.0,
    "height_mm": 3.0,
    "shape": "rect",
    "holds_slug": false
  }
]
```

| Field | Meaning |
| --- | --- |
| `id` | The tab's id. Two tabs may not share one. |
| `instance` | The id of the instance whose outline holds the tab. |
| `profile` | Which outline of that instance's definition, counted from 0. |
| `x_mm`, `y_mm` | The tab's point, in the definition's coordinates: the shape as drawn, before the instance's transform. |
| `width_mm` | Length of the tab along the outline. More than 0. |
| `height_mm` | Height of the tab top above the stock bottom. More than 0. |
| `shape` | `"rect"` or `"smooth"`. |
| `holds_slug` | `true` when the tab is meant to hold the slug of the hole it is on, so `check` and `export` do not warn `tab_on_hole` for it; `false` otherwise; `null` in a project from version 14. It changes no cut. See [Parts with holes](#parts-with-holes). |

You can edit a tab in the file: change its size or shape, or move its
point. The point need not be exactly on the outline. A Profile centers the
tab at the point of its tool path nearest it. `tabs place --at` writes
points on the outline; `--count` and requests write points on the tool
path. A tab on an instance or outline that does not exist is an error.

A point far from its outline is still cut, where the outline is nearest
it, but that may not be where you meant: a typing slip, or a tab left
behind after you changed the drawing. When the point is farther from the
outline than the tab's width plus the widest bit that cuts round it,
`check` and `export` warn `tab_off_outline`, with the distance. No
placing command writes a point that far off. `tabs list` shows the
distance of every tab in `OFF_MM`:

```text
warning: tab_off_outline: tab `far` on `coaster` (instance `i1`, profile 0) is 20 mm from that outline, more than its width plus the widest bit that cuts round it (14.35 mm), so it is cut where the outline is nearest it; move it back onto the outline, or check where it lands with `dreamcarve tabs list <dcv>`
```

## Tab requests

A Profile's `tabs` field is a **tab request**: tabs to place on every
outline the Profile cuts. `init` writes one:

```json
"tabs": {
  "placement": { "kind": "count", "count": 4 },
  "width_mm": 8.0,
  "height_mm": 3.0,
  "shape": "rect",
  "on_holes": false,
  "avoid_corners": true
}
```

`null` means no request. A request is cut exactly as the tabs it places,
so files from before placed tabs (format version 11) cut as they did,
with nothing for you to do. Any `dreamcarve tabs` command that saves the
project places the request of every enabled Profile and sets it to
`null`. A disabled Profile keeps its request until you enable it, or
place it by name with `tabs place <dcv> <op>`. `check`, `export`,
`export --post` and `tools add` leave requests as they are.

| Field | Meaning |
| --- | --- |
| `placement` | `{ "kind": "count", "count": 4 }` spaces that many tabs evenly along each tool path (1 to 255), as `--count` does. `{ "kind": "at_distances", "distances_mm": [10.0, 60.0] }` puts a tab centered at each distance along the bit's path from where the path starts; a distance longer than the path wraps around. |
| `width_mm`, `height_mm`, `shape` | As for a placed tab. |
| `on_holes` | `false`: holes get no tabs, so each hole's slug comes loose. `true`: holes get the tabs too. `init` writes `false`. |
| `avoid_corners` | `true`: each tab on a corner of the bit's path slides off it ([Tabs off corners](#tabs-off-corners)). `false`: tabs stay where the placement puts them. `init` writes `true`; a project from before format version 14 opens with `false`, so its tabs stay where they were. |

`at_distances` measures along the bit's path, not the outline, from where
the path starts: a start DreamCarve chooses, or the Profile's [start
point](../reference/operations/profile.md#start-point) when it sets one, so that a distance lands
where you expect. A ramp, helix or lead that moves an `"auto"` start
leaves the tabs where they were. To see where that start is and where the
tabs land, draw the toolpath with `dreamcarve check part.dcv --preview
part-preview.svg` ([Toolpath preview](overview.md#toolpath-preview)):
each pass starts at a circle the size of the bit, its tick pointing the
way the cut goes, and each tab shows as a heavy mark on every pass that
rises over it. On an open
path cut `on_line` ([Profile: open paths](../reference/operations/profile.md#open-paths)) it
measures from the path's first vertex as drawn, whichever end the cut
starts at. To put tabs at known places, use `tabs place --at`, which
measures along the outline from its first vertex.

## Tabs off corners

A tab on a corner holds the part where its outline turns, which is where
the tab is hardest to cut off cleanly and where a stub spoils the shape
most. With `avoid_corners`, as `init` writes it, each tab a request lays
or `tabs place --count` places that sits on a corner slides along the
bit's path to the nearest place off it.

A tab is **on a corner** when the bit's path turns 30° or more within
one bit diameter anywhere on its stretch (its width plus the bit's
diameter) or within half a diameter either side of it. The turn counts
each sharp corner's angle and each arc's sweep, so the arc an Outside
path turns round a square corner (90° in about 5 mm with a 6.35 mm bit)
is a corner, and so is the sharp corner of an Inside path. A circle turns
evenly: one with a path radius above about 1.91 bit diameters (12.1 mm
with a 6.35 mm bit) turns less than 30° per diameter anywhere, so a
coaster's tabs never move. A smaller circle is a corner all the way
round.

A tab on a corner moves to the nearest place, along the path, that is off
every corner, forward along the cut if both ways are as near. It moves at
most half the gap to the next tab each way, and never onto another tab's
stretch; on an open path its whole stretch stays within the path's ends. Four evenly spaced tabs
on a 50 mm square turned 45°, whose cut starts in the middle of a side,
land in the middle of the arcs round its corners; with `avoid_corners`
each one slides about 11 mm onto the next side, and every tab stretch is
on a straight side, its width and height unchanged.

A tab that has nowhere to go stays where it is, and `check`, `export` and
`tabs place` warn `tab_on_corner` with how far along the bit's path it
is: its neighbors, another tab or an open path's end are in the way, or
the outline is so small for the bit that it is a corner everywhere, which
the warning says. No tab is dropped for being on a corner: a part keeps
the tabs the [rules for short outlines](#outlines-too-short-for-the-tabs)
leave it.

```text
warning: tab_on_corner: operation `op1`: the tab 49 mm along the bit's path round `Square` (instance `i1`, profile 0) is on a corner, where the path turns 30° or more within one bit diameter, and cannot slide off it without coming more than half way to the next tab, onto another tab or past the path's end, so it is cut on the corner; use fewer or narrower tabs, or place this one by hand (`dreamcarve tabs place --at`)
```

Tabs you place with `--at` or by their point stay where you put them;
only a request or `--count` moves tabs off corners.

## Which cuts rise over a tab

Every enabled Profile that cuts the tab's outline rises over it: an
Outside and an Inside Profile of the same outline both do, whichever
placed it. A Profile crosses a tab when its tool path passes within the
bit's radius plus half the tab width of where the tab meets the outline,
and its cut goes below the tab's top: a shallow score pass or engraving
Profile of a tabbed outline does not rise over the tabs.
A path farther off than that, such as an Outside cut past a narrow notch
the bit cannot reach into, does not cut round the tab, so it does not
rise. A tab no enabled Profile crosses warns `tab_not_crossed`
([Warnings](#warnings)).

Only the tab's own outline counts. A Pocket, an Engrave, or a Profile
that cuts only other shapes does not rise when it passes over the spot.
Within a Profile that cuts the tab's outline, though, the cut round any
of its other shapes rises where its bit would reach into the tab, so
the tab is not cut away by the shape next to it: see
[Profile: tabs on nested outlines](../reference/operations/profile.md#tabs-on-nested-outlines).

Tabs are cut where they are. A [lead](../reference/operations/profile.md#leads) arrives away from
corners, and a ramp or helix that has no room beside a tab moves the start
of the cut to a stretch between tabs ([Profile: entry](../reference/operations/profile.md#entry)).
Neither moves a tab. Changing the Profile's bit or side does not move a
placed tab either.

## What the bit does over a tab

The bit must clear the tab with its whole width, so the stretch of path that
rises over one tab is the tab width plus the bit diameter: 8 + 6.35 =
14.35 mm for the coaster. It is centered on the point of the path nearest
the tab.

- **Rect.** At the start of the stretch the bit moves straight up to the tab
  top at the plunge rate, cuts along the stretch at the tab top at the feed
  rate, and moves straight down at the plunge rate.
- **Smooth.** The tab left on the part is a triangle: `width_mm` long at
  its base and `height_mm` tall at its middle. The bit ramps up in a
  straight line along the path over half the tab width, holds the tab top
  for one bit diameter, and ramps back down over the other half. For the
  coaster's 8 mm tabs and 6.35 mm bit, that is 4 mm up, 6.35 mm level,
  and 4 mm down. The bit never stops moving along the path, which leaves
  fewer marks. Every move is at the feed rate, except a ramp down that
  would go down faster than the plunge rate: its feed rate is lowered just
  enough that it does not ([Safety](safety.md), rule 11). With the
  quick start's 1500 mm/min feed, the coaster's 3 mm ramp down over 4 mm
  would go down at 900 mm/min; with its 500 mm/min plunge rate the ramp
  runs at 833 mm/min.

  A smooth tab has half the cross-section of a rect tab of the same width
  and height, so it holds less. Make it wider or taller if the part is
  heavy.

On an open path the stretch stops at the path's ends. A smooth tab whose
stretch an end cuts short has no ramp at that end: the bit holds the tab
top right to the end of the path, as it does for a rect tab, and a pass
that starts there comes straight down onto the tab top.

The coaster's tabs are 8 mm wide and 3 mm tall, in the quick start's
11.8 mm plywood: each pass deeper than 3 mm above the stock bottom rises to
Z 3 mm over each tab. With work zero at the stock top, that is Z −8.8 in
the program.

Each tab has its own height. A pass rises over a tab only when it cuts
below that tab's top; passes at or above it are not changed. Tabs whose
stretches touch or overlap join into one, with a `tabs_overlap` warning:
the joined stretch rises to the highest top among them, and it is smooth
only if all of them are.

## Outlines too short for the tabs

Tabs need room. On a small hole or a short outline, the tab stretches
(tab width plus bit diameter each) can add up to most of the bit's path.
Then the last pass barely reaches full depth, or never does, and the part
or hole stays attached all the way round.

So when `tabs place --count`, or a tab request, would put tabs covering
more than half of the bit's path on one outline, that outline gets the
most tabs that cover at most half of it:

- With a count, fewer tabs, spaced evenly round the outline.
- With a request's `at_distances`, the first distances in the list, as
  many as fit.

A part's outline always keeps at least one tab. Cut fully free, a small
part can be thrown by the bit, which is worse than a part held too
firmly. If even one tab covers more than half of the path, that one is
cut anyway, and the warning says the part may need cutting free by hand:
cut through what is left of the outline with a knife or saw. A hole with
`--on-holes` (or `on_holes` set) has no such floor: its slug is waste, so
it may get no tabs at all.

Other outlines keep all their tabs. The warning names the shape, the
length of the bit's path, your tab width and the bit diameter, how much of
the path each tab keeps raised (tab width plus bit diameter, because the
bit is round), the total and its share of the path, how many tabs are
cut, and the width at which all of them would fit. For example, four 8 mm
tabs on a 20 mm square hole with `on_holes` set, cut with a 6.35 mm bit:

```text
warning: tabs_cover_most_of_contour: operation `op1`: tabs on `small-hole` (instance `i3`, profile 0) would cover more than half of its tool path: each of the 4 tabs is 8 mm wide, and with the 6.35 mm bit each one keeps 14.35 mm of the tool path raised, 57.4 mm in total on a 54.6 mm path (105.1%), so the part or hole would not cut free. Only 1 of them is cut there. To keep all 4, make them at most 0.47 mm wide.
```

`tabs place` prints the warning when it places the tabs, and `check` and
`export` print it while the tabs are still a request. Tabs already
placed are never cut down: you placed them, so every one is cut. When
they cover more than half of a path, `check` and `export` warn the same
way, saying "All of them are cut, as placed". Remove some with `tabs
clear --tab`, or place narrower ones.

To keep every tab, or to let a part's one tab leave room to cut free,
make the tabs narrower, or use a smaller bit. Exactly half is still
allowed: the rule is more than half.

## Parts with holes

A hole's slug is waste, so a Profile cuts its holes free, and `tabs place`
puts tabs only on the part unless you give `--on-holes`. One operation then
cuts a part and all its holes, holes first: a star with a small hole in
its center takes one operation, with four tabs on the star and none in the
hole.

1. Draw the star and its hole, as one path or two; `init` targets both.
2. Keep the operation `"side": "outside"`. DreamCarve sees that the hole
   lies inside the star, so it cuts the hole from inside, at the size
   drawn, and before the star, while the star is still held by the
   stock.
3. Place the tabs: `dreamcarve tabs place star.dcv op1 --count 4 --shape
   smooth`. They go on the star only.

```json
{
  "kind": "profile",
  "id": "op1",
  "name": "Star",
  "enabled": true,
  "targets": [ "i1", "i2" ],
  "tool": "t1",
  "side": "outside",
  "depth_mm": 12.0,
  "step_down_mm": null,
  "depth_passes": "even",
  "direction": "climb",
  "alternate_direction": false,
  "through_cut_allowance_mm": 0.2,
  "safe_z_mm": 5.0,
  "tabs": null,
  "machining_order": "full_depth_first",
  "entry": { "ramp": { "angle_deg": 15.0 } },
  "lead": null,
  "corner_relief": "none",
  "last_pass": null
}
```

A hole is an outline inside another outline of the same operation's
targets. A part inside a hole (an island, such as a coaster cut from a
frame's opening) is a part again and gets tabs; a hole in that part does
not.

Give `--on-holes` to hold the slugs too, for example to keep a disc cut
from the middle of a ring. Each hole then gets the tabs, or as many as fit
([Outlines too short for the tabs](#outlines-too-short-for-the-tabs)).
A placed tab on a hole is always cut, however it was placed. A held slug
is usually waste you then have to free by hand, so `tabs place` warns
`tab_on_hole` once for each tab it puts on a hole. It saves those tabs
with `"holds_slug": true`, because you asked for them, with `--count
--on-holes`, `--at --on-holes` or a request with `on_holes`. After that,
`check` and `export` stay quiet about them, even after you change the
Profile's bit or side. They still warn on every run about a tab on a
hole with `"holds_slug": false`, such as one you added by hand or one
placed without `--on-holes` on an outline that another operation cuts as
a hole. To keep a slug without the warning, set the tab's `holds_slug`
to `true` in the file. If you did not mean to keep the slug, remove the
tab:

```text
warning: tab_on_hole: operation `op1`: tab `tab3` is on `Shape` (instance `i1`, profile 2), which this operation cuts as a hole, so the tab holds the hole's slug in place; the slug is usually waste, so remove the tab (`dreamcarve tabs clear <dcv> --tab tab3`) unless you mean to keep the slug
```

A project from format version 14 or before has no `holds_slug`, so its
tabs open with `"holds_slug": null` (`-` in `tabs list`), and warn as
they did: quiet for a tab on the bit's path round the hole, where only
`--count --on-holes` or a request with `on_holes` put one, and on every
run for any other tab on a hole, such as one placed with `--at
--on-holes` or one whose Profile's bit or side has changed since. Set
`holds_slug` to `true` or `false` to decide, or place the tabs again
with `tabs place --replace`.

A project from before format version 9 opens with `"on_holes": true` in
its request, because every outline had tabs then, so it cuts as it did.
The first `tabs` command that saves it places those hole tabs and warns
`tab_on_hole` for each, once. Remove the ones whose slugs you do not
need.

Splitting a part and its holes into two operations still works, but
operations run in the order they are listed, so put the holes first.
Cut after the part, a hole is cut in a part held only by its tabs, which
is less rigid than the uncut stock: the part can flex or chatter, and the
cut can break a tab. `check` warns this as `cut_inside_tab_held_part`
(and as `cut_inside_freed_part` when the part has no tabs, so is loose).
Any later cut in the part deeper than half the stock warns the same way;
a lighter one, such as a shallow engraving, does not.
A project from before format version 9 that cut the part first and its
hole second warns so when opened: move the hole's operation first, or
add the hole to the part's operation and delete its own. A hole cut on
its own operation is not a hole to DreamCarve (holes are found only
among one operation's targets), so cut it `"inside"`.

## Warnings

These still give a safe program. `check` and `export` print each one as a
sentence, after the operation's id where there is one; `tabs place`
prints those it finds while placing.

| Warning starts with | Meaning |
| --- | --- |
| "tabs on ... touch or overlap" | Tabs on one outline touch or overlap, so they were joined into one longer tab. Use fewer or narrower tabs, or check that the outline is not too short for them. |
| "tabs on ... would cover more than half of its tool path" | The outline is too short for its tabs. Placed with a count or from a request, it gets fewer, possibly none; placed tabs are all cut. See [Outlines too short for the tabs](#outlines-too-short-for-the-tabs). |
| "the tab top is ... but the deepest pass stops at ..." | No pass goes below the tab top, so the tabs change nothing. The cut is shallower than the stock, or the tabs are taller than the depth reaches. |
| "the tab top is ... higher than the ... stock top" | The tab top is above the stock top. The tabs still apply: over each tab, every pass lifts clear of the stock, leaving its full thickness. |
| "tab ... is on ..., which this operation cuts as a hole" (`tab_on_hole`) | A tab is on a hole, so it holds the slug. See [Parts with holes](#parts-with-holes). |
| "the tab ... mm along the bit's path round ... is on a corner" (`tab_on_corner`) | A tab a request or `--count` laid is on a corner and has nowhere to slide to, so it is cut there. See [Tabs off corners](#tabs-off-corners). |
| "tab ... on ... is ... mm from that outline" (`tab_off_outline`) | The tab's point is farther from its outline than its width plus the widest bit that cuts round it. It is cut where the outline is nearest it. See [A placed tab in the file](#a-placed-tab-in-the-file). |
| "tab ... on ... is crossed by no enabled Profile operation" (`tab_not_crossed`) | No enabled Profile rises over the tab, so it holds nothing: no enabled Profile cuts that outline (it is cut only by a Pocket or a disabled Profile, or not at all), or every one that does runs too far from the tab or stops above its top. Cut the outline with a Profile, move the tab, or remove it with `dreamcarve tabs clear <dcv> --tab <id>`. |

`tab_not_crossed` reads, in full:

```text
warning: tab_not_crossed: tab `tab3` on `Shape` (instance `i1`, profile 2) is crossed by no enabled Profile operation, so it holds nothing; cut that outline with a Profile, or remove the tab (`dreamcarve tabs clear <dcv> --tab tab3`)
```

## Two sides

In a project cut from two sides ([Two-sided
machining](two-sided.md)), a tab placed for a Profile belongs to a
side, the side of the Profiles it is for (`face` in the file), and is
shown on that side. The Tab tool places a tab on the side shown, and a
Profile moved to the other side takes its own tabs with it. A tab's
height is above the bed with its own side's face up, so a bottom-side
tab 3 mm high stands 3 mm up from the bottom face.

A **model tab** is another thing: a bridge of stock from a model to the
stock round it, which the surface operations of both sides leave
standing, with a width and a **thickness** about the model's edge line
and no side. It holds a model that both sides cut round. [Tabs on a
model](two-sided.md#tabs-on-a-model) explains it. In a two-sided
project the Tab tool on a model places a model tab, with **Width** and
**Thickness** in its panel and no Height or Shape; on a drawn shape it
places a Profile's tab, as above. In a project cut from one side the
Tab tool places a Profile's tab on a model too, as it always has.

## Cutting the tabs off

Cut each tab with a sharp knife, a chisel, or a flush-cut saw, then sand
the stub flush. Tabs on thin or brittle material can be lower; tabs on a
heavy part can be wider or more numerous. A model's tabs are thick: cut
them with a hand saw, with the machine stopped.
