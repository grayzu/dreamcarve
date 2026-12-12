# Tabs settings

How to use it is in [Tabs](../../user-guide/tabs.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/tabs.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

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
| `holds_slug` | `true` when the tab is meant to hold the slug of the hole it is on, so `check` and `export` do not warn `tab_on_hole` for it; `false` otherwise; `null` in a project from version 14. It changes no cut. See [Parts with holes](../../user-guide/tabs.md#parts-with-holes). |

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
| `avoid_corners` | `true`: each tab on a corner of the bit's path slides off it ([Tabs off corners](../../user-guide/tabs.md#tabs-off-corners)). `false`: tabs stay where the placement puts them. `init` writes `true`; a project from before format version 14 opens with `false`, so its tabs stay where they were. |

`at_distances` measures along the bit's path, not the outline, from where
the path starts: a start DreamCarve chooses, or the Profile's [start
point](../../user-guide/profile.md#start-point) when it sets one, so that a distance lands
where you expect. A ramp, helix or lead that moves an `"auto"` start
leaves the tabs where they were. To see where that start is and where the
tabs land, draw the toolpath with `dreamcarve check part.dcv --preview
part-preview.svg` ([Toolpath preview](overview.md#toolpath-preview)):
each pass starts at a circle the size of the bit, its tick pointing the
way the cut goes, and each tab shows as a heavy mark on every pass that
rises over it. On an open
path cut `on_line` ([Profile: open paths](../../user-guide/profile.md#open-paths)) it
measures from the path's first vertex as drawn, whichever end the cut
starts at. To put tabs at known places, use `tabs place --at`, which
measures along the outline from its first vertex.

## Warnings

These still give a safe program. `check` and `export` print each one as a
sentence, after the operation's id where there is one; `tabs place`
prints those it finds while placing.

| Warning starts with | Meaning |
| --- | --- |
| "tabs on ... touch or overlap" | Tabs on one outline touch or overlap, so they were joined into one longer tab. Use fewer or narrower tabs, or check that the outline is not too short for them. |
| "tabs on ... would cover more than half of its tool path" | The outline is too short for its tabs. Placed with a count or from a request, it gets fewer, possibly none; placed tabs are all cut. See [Outlines too short for the tabs](../../user-guide/tabs.md#outlines-too-short-for-the-tabs). |
| "the tab top is ... but the deepest pass stops at ..." | No pass goes below the tab top, so the tabs change nothing. The cut is shallower than the stock, or the tabs are taller than the depth reaches. |
| "the tab top is ... higher than the ... stock top" | The tab top is above the stock top. The tabs still apply: over each tab, every pass lifts clear of the stock, leaving its full thickness. |
| "tab ... is on ..., which this operation cuts as a hole" (`tab_on_hole`) | A tab is on a hole, so it holds the slug. See [Parts with holes](../../user-guide/tabs.md#parts-with-holes). |
| "the tab ... mm along the bit's path round ... is on a corner" (`tab_on_corner`) | A tab a request or `--count` laid is on a corner and has nowhere to slide to, so it is cut there. See [Tabs off corners](../../user-guide/tabs.md#tabs-off-corners). |
| "tab ... on ... is ... mm from that outline" (`tab_off_outline`) | The tab's point is farther from its outline than its width plus the widest bit that cuts round it. It is cut where the outline is nearest it. See [A placed tab in the file](../../user-guide/tabs.md#a-placed-tab-in-the-file). |
| "tab ... on ... is crossed by no enabled Profile operation" (`tab_not_crossed`) | No enabled Profile rises over the tab, so it holds nothing: no enabled Profile cuts that outline (it is cut only by a Pocket or a disabled Profile, or not at all), or every one that does runs too far from the tab or stops above its top. Cut the outline with a Profile, move the tab, or remove it with `dreamcarve tabs clear <dcv> --tab <id>`. |

`tab_not_crossed` reads, in full:

```text
warning: tab_not_crossed: tab `tab3` on `Shape` (instance `i1`, profile 2) is crossed by no enabled Profile operation, so it holds nothing; cut that outline with a Profile, or remove the tab (`dreamcarve tabs clear <dcv> --tab tab3`)
```
