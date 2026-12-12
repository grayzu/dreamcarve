# Drill settings

How to use it is in [Drill](../../user-guide/drill.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/drill.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## Settings

| Field | Meaning |
| --- | --- |
| `id` | The operation's id, shown in messages. |
| `name` | Your name for it, written in the program. |
| `enabled` | `false` leaves the operation out of the program, with a warning. |
| `targets` | The ids of the instances to drill. Every circle among their outlines is a hole; any other outline is skipped with a warning. See [Which outlines are holes](../../user-guide/drill.md#which-outlines-are-holes). |
| `tool` | The id of the tool to drill with. A twist drill (`"drill"`) or a flat end mill (`"end_mill"`); any other cutter is a warning, because its tip leaves a cone. A countersink needs a V-bit. |
| `cycle` | `"simple"`, `{ "peck": { "peck_depth_mm": …, "retract": … } }`, or `{ "countersink": { "diameter_mm": …, "start_depth_mm": …, "start_plane_cleared_externally": … } }`. See [Cycles](../../user-guide/drill.md#cycles) and [Countersink](../../user-guide/drill.md#countersink). |
| `dwell_s` | Seconds to wait at the bottom of every plunge, 0 or more. 0, the usual value, is no wait. See [Dwell](../../user-guide/drill.md#dwell). |
| `depth_mm` | How deep to drill, measured down from the stock top. **Required**, except for a countersink, which works out its own depth and does not use it (`null` is usual). To drill through, use the stock's `thickness_mm`: the hole then goes `through_cut_allowance_mm` further. |
| `retract_mm` | How far above the stock top the bit lifts between pecks, and where it starts each hole from, 0 or more. Usually 1. See [Retract height](../../user-guide/drill.md#retract-height). |
| `through_cut_allowance_mm` | How far below the stock bottom a hole drilled through goes, as for [Profile](../../user-guide/profile.md#cutting-through). 0 by default. |
| `safe_z_mm` | The height above the stock top for moves between holes. Must be more than 0. |
| `allow_tool_wider_than_hole` | `false`, the default, skips a circle smaller than the bit, with a warning. `true` drills it anyway, at the bit's size. See [Holes smaller than the bit](../../user-guide/drill.md#holes-smaller-than-the-bit). No effect on a countersink, whose bit is wider than its hole by design; `true` there warns `countersink_ignores_tool_width`. |

The tool needs a `plunge_mm_min`: every move a Drill cuts is a plunge.
Export still needs the tool's `feed_mm_min` and `rpm` set, as for every
operation.

### In the project file

```json
{
  "kind": "drill",
  "id": "op3",
  "name": "Dowel holes",
  "enabled": true,
  "targets": [ "i4", "i5", "i6", "i7" ],
  "tool": "t3",
  "cycle": { "peck": { "peck_depth_mm": 4.0, "retract": "full" } },
  "dwell_s": 0.5,
  "depth_mm": 12.2,
  "retract_mm": 1.0,
  "through_cut_allowance_mm": 0.2,
  "safe_z_mm": 5.0,
  "allow_tool_wider_than_hole": false
}
```

## Warnings

| Code | Meaning |
| --- | --- |
| `drill_target_not_circle` | A target outline is not a circle, or is open, so it is not drilled. Draw a circle, or remove the target. |
| `drill_hole_too_small` | The circle is smaller than the bit, so it is not drilled. Bore it to size with a smaller end mill ([Bore](../../user-guide/bore.md)), use a smaller drill, draw the circle the bit's size, or set `allow_tool_wider_than_hole`. See [Holes smaller than the bit](../../user-guide/drill.md#holes-smaller-than-the-bit). |
| `drill_tool_wider_than_hole` | `allow_tool_wider_than_hole` is `true` and the bit is wider than the circle drawn, so the hole comes out the bit's size. |
| `drill_no_holes` | Every target was skipped, so the operation drills nothing. |
| `drill_peck_deeper_than_hole` | `peck_depth_mm` (or the tool's step-down) reaches the hole's bottom from the retract height, so it is drilled in one plunge. Use a smaller peck, or the `"simple"` cycle. |
| `drill_retract_below_stock_top` | `retract_mm` is below the stock top; the bit retracts to the stock top instead. |
| `drill_cutter_unusual` | The tool is not a drill or an end mill, so the hole's bottom is a cone. Not reported for a countersink. |
| `countersink_mouth_not_wider_than_hole` | A countersink's circle is at least as wide as its mouth, so there is no seat to cut and that hole is skipped. Use a wider `diameter_mm` (at most the bit's diameter), or remove the circle. See [Countersink](../../user-guide/drill.md#the-depth). |
| `countersink_ignores_tool_width` | A countersink sets `allow_tool_wider_than_hole: true`, which does nothing for it. Set it to `false`. |
| `start_depth_mismatch` | An earlier Pocket or V-Carve floor holds the countersink's bit at every hole, at another depth than its `start_depth_mm`. Set the start depth to the floor's depth. See [Countersink: start depth](../../user-guide/drill.md#start-depth). |

The errors are those of every operation: a missing plunge rate, a depth
below the stock bottom plus the allowance, and a hole whose bit would reach
past the stock's edge. A peck cycle with no `peck_depth_mm` and no tool
`step_down_mm`, and a chip-break `gap_mm` of 0 or less, are errors too.

A countersink adds its own errors, which stop `check` and `export`:

| Code | When | What to do |
| --- | --- | --- |
| `countersink_needs_v_bit` | The tool is not a V-bit; a [tapered ball nose](../../user-guide/tapered-ball-nose.md) is refused too. | A countersink's depth follows the bit's angle: use a V-bit. |
| `v_bit_angle_range` | The V-bit's `included_angle_deg` is not above 0 and below 180. | Fix the tool's angle. |
| `countersink_diameter_positive` | `diameter_mm` is 0 or less. | Give the mouth's width. |
| `countersink_mouth_exceeds_tool` | `diameter_mm` is wider than the V-bit. | Past its diameter a V-bit has no cutting edge: use a mouth at most the bit's diameter, or a wider bit. |
| `start_depth_negative` | `start_depth_mm` is below 0. | The start plane is a depth below the stock top, 0 or more. |
| `start_depth_uncleared` | `start_depth_mm` is above 0, no enabled Pocket or V-Carve floor before the countersink holds the whole bit at each hole, and `start_plane_cleared_externally` is `false`. | Add that Pocket, move the countersink after the carve whose floor it sits on, or, if another program clears the start plane, set `start_plane_cleared_externally`. |
| `v_bit_cone_exceeded` | The countersink would engage the bit deeper than its cone is tall: the depth, plus a start depth no floor clears. | Use a smaller mouth or a wider bit, or clear the start plane with an earlier Pocket. |

Export reports the same problems from the toolpath generator, if they
reach it, as "operation … countersinks with its V-bit's flanks engaged …
mm deep, but the bit's cone is only … mm tall, so its shank would cut" and
the like.
