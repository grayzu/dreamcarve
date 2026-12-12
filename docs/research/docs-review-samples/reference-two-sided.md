<!--
Sample for docs/research/docs-review-2026-12.md, not part of the book.
Proposed home: docs/book/src/reference/two-sided.md. It holds the detail
the guide page leaves out. Every fact is taken from the current
user-guide/two-sided.md, user-guide/project-file.md ("Two sides"),
user-guide/warnings.md ("Two-sided machining") and user-guide/overview.md
("dreamcarve sides").
-->

# Two-sided machining reference

How to do the job is in [Two-sided machining](../guide/two-sided.md).
This page lists the settings, the file's fields, the commands, the rules
DreamCarve applies and every message.

## Settings

| App control | Where | Values | Project file |
| --- | --- | --- | --- |
| **Sides** | Stock step | **One** (default), **Two**. Two needs the stock's thickness | `stock.sides`: absent for one; `{ "two": { "flip": … } }` |
| **Turned over** | Stock step, with Two | **Left to right** (default): about the centre line that runs front to back. **Front to back**: about the one that runs left to right | `stock.sides.two.flip`: `"left_to_right"`, `"front_to_back"` |
| **Hole diameter** | Stock step, with Two | Starts at the first end mill's or drill's diameter, else 1/4 in | Not saved: the holes are ordinary circles |
| **Centre in thickness** | Model's Properties, with Two | Moves the model so as much stock is above it as below. Refused for a model taller than the stock | The model's placement |
| Side of an operation | Side switch when added; **Move to the … side** | Top, Bottom | `face`, after `enabled`: `"bottom"`, or absent for top |
| Twin | **Copy to the other side**, **Link to…**, **Unlink** | The other side's operation of the same kind | `twin`, after `face`: the twin's id, on each of the two |
| **Past the edge line** | Surface operation's **Boundary** group, with *To the model's edge* | 0 (default). From minus the stock's thickness to the tool's flute length where it records one, else the stock's thickness | `past_edge_mm`, after `boundary`; absent when 0 |
| Model tab **Width** | Tab's panel | 10 mm (default); above 0 | `model_tabs[].width_mm` |
| Model tab **Thickness** | Tab's panel | 6 mm (default); above 0, at most the stock's thickness. Half above the edge line, half below | `model_tabs[].thickness_mm` |

A project with one side holds none of `face`, `twin`, `past_edge_mm`
(other than 0) or `model_tabs`. A placed tab of a bottom-side Profile
has `face` too, after `holds_slug`.

### `model_tabs` entries

```json
"model_tabs": [
  { "id": "tab1", "instance": "i1", "profile": 0,
    "x_mm": 5.0, "y_mm": 5.0, "width_mm": 6.0, "thickness_mm": 6.0 }
]
```

| Field | Meaning |
| --- | --- |
| `id` | Unique across `tabs` and `model_tabs` together |
| `instance` | An instance of a model |
| `profile` | Which outline of the model, counted from 0 |
| `x_mm`, `y_mm` | A point in the model's own coordinates; the tab stands at the nearest point of the outline and moves with the instance |
| `width_mm`, `thickness_mm` | As in the table above |

## What twins share

| Kept by each twin | Shared |
| --- | --- |
| Side, name, on/off, place in the list, a Profile's tabs and tab request | Tool, targets, depth, step-down, stepover, strategy, direction, leaves, boundary, *Past the edge line*, entry, leads, corners, last pass, start point, through-cut allowance, safe Z |

Copied with a change, because the bottom is a mirror of the top: **Left**
and **Right** of an open path swap; a rest Pocket's *rest of* names the
twin of its Pocket. Climb stays climb.

In the app: a twin's row has a link glyph before its name and the other
side after it; clicking the glyph opens the twin. The editor's line
under its header has **Go to twin** and **Unlink**. **Link to…** on a
row's menu lists the other side's operations of the same kind and what
linking changes on each; the operation whose menu you opened wins. When
top-side surface operations have no twin, a note above the list offers
**Add twins**. A broken twin shows its error under the editor's header
with **Unlink**, and for `twin_differs` **Take the top's** and **Take
the bottom's**.

**Duplicate**, Copy and Paste make a plain operation, not a twin.
**Delete** removes one twin and unlinks the other; **Delete both**
removes the pair. **Move to the other side** is refused for a twin.

## Operations by side

| Kind | Bottom side | Twin |
| --- | --- | --- |
| Surface Rough, Surface Finish, Profile, Pocket, Drill, Bore | Yes | Yes |
| V-Carve, Engrave, Inlay | Yes | No: the twin would carve the mirror image |
| Photo V-Carve | No: a picture has no mirrored form | No |

- Cut order: every top-side operation in list order, then every
  bottom-side one.
- A bottom-side operation cuts its shapes where they lie once the stock
  is turned over, its depth measured from the bottom face. A hole
  drilled from both sides meets itself; climb stays climb.
- A rest Pocket cannot rest on a Pocket of the other side.
- A Pocket on one side is not a cleared floor for a V-Carve on the
  other.
- A Profile's side, a raster's or a Parallel finish's angle, and a
  path's left and right are read as the machine sees the stock on that
  side.

## The edge line

Along each stretch of a model's outline, DreamCarve reads the highest
and lowest the model reaches there:

- **Rounded edge**, the two heights equal: the edge line is the model's
  widest line.
- **Upright edge**, a band of heights: the middle of the stock's
  thickness where the wall crosses it; otherwise the end of the wall
  nearest the middle.

Example, in 26 mm stock: a block from 8 to 24 mm above the bed is cut
round to 13 mm from both faces. A block from 15 to 24 mm is cut round to
its foot, 15 mm: 11 mm deep from the top, 15 mm from the bottom.

With *To the model's edge*, each side's surface operations go down to
the edge line plus *Past the edge line*, never below their floor and
never above the stock top. A Surface Rough's ring stops at its last
level above the line, up to a step-down short of it. The other
boundaries cut to the model's lowest point as that side sees it, so the
two sides overlap by the model's whole height.

A heightmap or contour heightmap is its own flat base seen from below.
It has no edge line, so it carries no model tabs: hold it with a
Profile's tabs from both faces.

## Measured results

<!-- CHECK: these figures are quoted as the chapter gives them; the
chapter says they were measured, not where. -->

| What | Measured |
| --- | --- |
| Fin at *Past the edge line* 0, 1/8 in (3.175 mm) ball nose | 0.04 mm on a model rounded all round; up to 0.76 mm beside an upright edge; 0.43 mm round the test spoon |
| Fin with a flat end mill beside an upright edge | None |
| *Past the edge line* that leaves no fin, with that ball | About 1.6 to 1.8 mm |
| Parallel finish at the foot of an upright wall | Up to 1.5 mm left |
| Model tab thickness left, 1/8 in ball nose | Within 0.06 mm of the tab's |
| Model tab width left | Up to the cutter's diameter and 1 mm more than asked; never narrower |

## Alignment holes

**Add alignment holes** adds, in one undo step:

- two pairs of circles in a group *Alignment holes*, each hole the
  mirror of its partner across the flip line. They keep clear of the
  stock's edge, of every model's outline and of every closed shape's
  (not construction geometry) by half the diameter plus the diameter or
  6 mm, whichever is more. The pairs are as far apart along the flip
  line, and as far from it, as there is room for. With room for one
  pair, there is one; with none, nothing is added.
- one top-side Drill through the stock, with the tool a new Drill takes
  (the project's first end mill or drill), through-cut allowance 0,
  after the top side's last operation. A Drill skips, with a warning, a
  circle smaller than its bit: check that the tool fits the holes.

DreamCarve never drills below the stock bottom by more than the Drill's
through-cut allowance (safety rule 1), so the holes stop at the board
under the stock. To drill the board first instead of finishing the
holes by hand: give the Drill a through-cut allowance as deep as the
dowels go into the board, run it with no stock on the table and Z zero
where the stock's top will be, then set the allowance back and clamp
the stock on the dowels. That allowance cuts into the spoilboard on
purpose: check it twice.

The hint `no_alignment_holes` shows while no pair of holes of one
diameter is drilled from the top side as mirror images across the flip
line.

## Model tabs

- **Add evenly** replaces the model's tabs with Count tabs (4 to start)
  spaced by length round the outer outline: the first half a spacing
  past the outline's first point. It does not move a tab off a corner.
  It is off when the tabs would cover more than half the outline or
  stand less than 2 mm apart; the field says how many fit.
- A tab on the edge of a hole is refused; *Add evenly* puts none there.
- A tab as wide as the whole outline, or on a heightmap, stops its
  surface operations with an error naming the tab.
- Each surface operation leaves each of its models' tabs as a straight
  bar: the tab's width, square to its stretch of the outline, from the
  model outward across the whole cut, the tab's thickness about the edge
  line. The safety pass refuses any written move into a tab.
- An update from the model's file keeps each tab's place as a fraction
  of the way round. A copy of the model (Duplicate, an array, Paste) gets
  tabs at the same places.

## The hold check

After every operation of both sides, in cut order, DreamCarve asks
whether each model, and each drawn part, is still joined to the stock's
uncut border. It works from the project, never from the simulation, in
`check`, in the app and in every export, with or without `--side`.

- The stock is divided into 0.5 mm cells seen from above. Each enabled
  operation removes the cells its bit may sweep, to its depth (surface
  operations to the height they may cut to; V-Carve, Inlay and Photo
  V-Carve right through), grown by half a cell.
- A place holds where a cell beside the outline joins the border through
  cells that keep at least 0.2 mm of stock and share 0.2 mm of height
  with the next.
- A holding stretch is at least 2 mm long; stretches nearer than 2 mm
  are one place. One place shorter than a quarter of the outline is one
  tab: `part_on_one_tab`.
- A fin left at *Past the edge line* 0 never counts.
- A **drawn part** is a closed outline cut round from outside: a Profile
  set *Outside* or *On the line*, or an island a Pocket clears round.
  Its Profile's tabs and tab request count where they stand, on their
  side and at their height. A skin under the cut holds it all round.
- Facing the whole stock leaves no border, so nothing holds and it is
  refused.
- A tab holds only its own model, never a neighbour.

Not checked: how strong a tab is; a cut-out as large as the board (held
by your clamps); stock a neighbouring model leaves.

## Programs

| Item | Value |
| --- | --- |
| File names | `<stem>-top-<k>-T<n>.<ext>`, `<stem>-bottom-<k>-T<n>.<ext>`; each side split by tool as **Programs** says |
| Header lines | `( Side 2 of 2: bottom )`, `( Stock turned over left to right )` |
| Turn line (Program Details, `export`, setup sheet) | *Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.* |
| One side only | `export --side top` or `--side bottom`; both sides are still built and checked |

No program holds moves of both sides.

## Commands

| Command | App equivalent |
| --- | --- |
| `dreamcarve sides set <dcv> two [--flip left-to-right\|front-to-back]` | **Sides** Two, **Turned over** |
| `dreamcarve sides set <dcv> one` | **Sides** One; refused while anything needs two |
| `dreamcarve sides move <dcv> <op> top\|bottom` | **Move to the … side** |
| `dreamcarve sides copy <dcv> <op> [--unlinked]` | **Copy to the other side**; `--unlinked` makes a plain copy |
| `dreamcarve sides link <dcv> <op> <other>` | **Link to…**: `<other>` takes `<op>`'s settings |
| `dreamcarve sides unlink <dcv> <op>` | **Unlink** |
| `dreamcarve sides holes <dcv> [--diameter <MM>] [--tool <ID>] [--allowance <MM>]` | **Add alignment holes**. Defaults: the Drill tool's diameter, else 6.35 mm; the first end mill or drill; allowance 0 |
| `dreamcarve model set <dcv> <model> --centre` | **Centre in thickness**; not with `--top` |
| `dreamcarve tabs add <dcv> <shape> --at <X,Y> [--profile <N>] [--width <MM>] [--thickness <MM>]` | The Tab tool on a model |
| `dreamcarve tabs clear <dcv> --tab <id>` | Delete a model tab |
| `dreamcarve export <dcv> --side top\|bottom` | — |
| `dreamcarve simulate <dcv> --side top\|bottom` | — |

A `sides` command that would change nothing prints `nothing to change`
and exits 1, writing nothing; so does one that names an operation or a
tool the project does not have. `sides move` refuses a twin: *it is
linked to `<name>` on the bottom side: unlink it first*.

## Messages

Errors stop export; warnings and hints do not. Each code links to its
entry in [Warnings](warnings.md#two-sided-machining).

| Code | Kind | Means |
| --- | --- | --- |
| `two_sided_needs_thickness` | Error | Two sides with no stock thickness |
| `bottom_side_in_one_sided` | Error | A one-sided project holds a bottom-side operation or tab, a model tab, or *Past the edge line* not 0 |
| `model_outside_stock` | Error | A model reaches above the stock top or below its bottom (warnings with one side) |
| `past_edge_needs_model_edge` | Error | *Past the edge line* set with another boundary |
| `past_edge_out_of_range` | Error | *Past the edge line* outside its range |
| `model_tab_not_on_model` | Error | A model tab names no model instance or outline |
| `model_tab_size` | Error | A model tab's width or thickness out of range |
| `photo_on_bottom_side` | Error | A Photo V-Carve on the bottom side |
| `twin_broken` | Error | A twin link that does not pair two operations of one kind on opposite sides |
| `twin_kind_refused` | Error | A twin of a V-Carve, Engrave, Inlay or Photo V-Carve |
| `twin_differs` | Error | Twins whose shared settings differ (a hand-edited file) |
| `shape_loose` | Error | A drawn part nothing holds |
| *(no code)* "would leave … loose" | Error | A model nothing holds |
| `part_on_one_tab` | Warning | The part is held in one place only |
| `side_order` | Warning | A bottom-side rough is listed before the top side's finish of the same model |
| `no_alignment_holes` | Hint | No mirrored pair of holes is drilled from the top side |

The twin codes and `shape_loose` are listed today under Warnings'
"Depths and twins"; the others under "Two-sided machining".

## Limits

- Two sides at most; no rotary axis.
- The stock turns about one of its two centre lines only.
- One stock and one work zero for both sides.
- What neither face can see, such as a hollow under an overhang on both
  faces, is left as walls.
- DreamCarve never cuts the tabs or the part free.
- DreamCarve cannot measure how well the stock went back.
