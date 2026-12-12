# Engrave settings

How to use it is in [Engrave](../../user-guide/engrave.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/engrave.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## Settings

| Field | Meaning |
| --- | --- |
| `id` | The operation's id, shown in messages. |
| `name` | Your name for it, written in the program. |
| `enabled` | `false` leaves the operation out of the program, with a warning. |
| `targets` | The ids of the instances to engrave. Every path of each one is cut, open or closed. |
| `tool` | The id of the tool to cut with. Any cutter: a V-bit, an engraving bit, a ball nose or an end mill. |
| `depth_mm` | How deep to cut, measured down from the stock top. **Required.** |
| `step_down_mm` | The most to cut in one pass. `null` uses the tool's `step_down_mm`; if both are `null`, `check` reports it and export refuses. |
| `depth_passes` | `"even"`, a new Engrave's: every pass the same depth, no deeper than the step-down. `"full_steps_first"`: full step-downs, the remainder last, as a project from before format 32 keeps. As for [Profile](../../user-guide/profile.md#depth-and-passes). |
| `alternate_direction` | `true` cuts the passes of an open path back and forth. See [Alternating direction](../../user-guide/engrave.md#alternating-direction). Default `false`. |
| `enter` | Where the bit goes into each path: `"auto"`, the path's own end; `{ "fraction": { "length_fraction": 0.25 } }`, a fraction of its length from its first point, 0 to 1; `{ "from_start": { "distance_mm": 10 } }` or `{ "from_end": { "distance_mm": 10 } }`, a distance from its first or back from its last point, 0 or more; or `{ "near": { "x_mm": 40, "y_mm": 20 } }`, its point nearest that one. See [Where the bit enters and leaves](../../user-guide/engrave.md#where-the-bit-enters-and-leaves). From format version 31 (version 30 had `enter_fraction`). |
| `leave` | Where the bit comes out of each path, the same way. `"auto"` is where the cut ends of itself. |
| `machining_order` | `"full_depth_first"` or `"pass_first"`. See [Machining order](../../user-guide/machining-order.md#machining-order). |
| `through_cut_allowance_mm` | How far below the stock bottom a cut as deep as the stock goes, as for [Profile](../../user-guide/profile.md#cutting-through). Engraving rarely needs it; leave it at 0. |
| `safe_z_mm` | The height above the stock top for moves between cuts. Must be more than 0. |

### In the project file

```json
{
  "kind": "engrave",
  "id": "op2",
  "name": "Border",
  "enabled": true,
  "targets": [ "i2", "i3" ],
  "tool": "t2",
  "depth_mm": 1.0,
  "step_down_mm": 0.5,
  "depth_passes": "even",
  "alternate_direction": true,
  "enter": "auto",
  "leave": "auto",
  "machining_order": "full_depth_first",
  "through_cut_allowance_mm": 0.0,
  "safe_z_mm": 5.0
}
```

## Warnings

| Code | Meaning |
| --- | --- |
| `engrave_path_degenerate` | A target path has fewer than two distinct points (a single point, or every point in the same place). There is nothing to trace, so it is skipped. Delete it from the drawing. |
| `engrave_point_past_end` | **Enter at** or **Leave at** is a distance from an end longer than this path. The bit enters or leaves it at its far end and still cuts it whole. Type a shorter distance, or use a percentage. |
| `engrave_deeper_than_cone` | The V-bit's cone is shorter than `depth_mm`. Use a shallower depth or a wider bit. |

An open path targeted by an Engrave is not reported as `open_profile`:
Engrave cuts it. An `on_line` [Profile](../../user-guide/profile.md#open-paths) cuts open
paths too, with a ramp entry and tabs; Engrave plunges and has no tabs,
but can cut successive passes back and forth (`alternate_direction`).

An Engrave never warns `toolpaths_overlap`: it cuts every line as drawn,
so lines that cross or meet, as in lettering, a hatch or a border, are the
design, not two shapes drawn too close. An Engrave inside a part that an
earlier Profile cut free warns `cut_inside_freed_part`, for an open path
as for a closed one, when all of the path lies inside the freed outline.
Inside a part that the Profile cut through round with tabs, an Engrave
deeper than half the stock warns `cut_inside_tab_held_part`: the part is
held only by them. A shallow one there is quiet.

The errors are those of every operation: a missing feed, plunge rate or
step-down, a depth below the stock bottom plus the allowance, and a cut
whose bit would reach past the stock's edge.
