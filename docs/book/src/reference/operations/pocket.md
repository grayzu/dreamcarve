# Pocket settings

How to use it is in [Pocket](../../user-guide/pocket.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/pocket.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## Settings

| Field | Meaning |
| --- | --- |
| `id` | The operation's id, shown in messages. |
| `name` | Your name for it, written in the program. |
| `enabled` | `false` leaves the operation out of the program, with a warning. |
| `targets` | The ids of the instances to pocket. Every closed outline of each one takes part; open paths are skipped with a warning. |
| `tool` | The id of the tool. It must be an `"end_mill"`: the pocket is offset by half the diameter, which only a flat end mill cuts at every depth. |
| `strategy` | `"offset"` for concentric rings, or `{ "raster": { "angle_deg": 0.0 } }` for parallel lines at that angle, 0 or more and less than 180. See [Raster](../../user-guide/pocket.md#raster). |
| `wall_pass` | `"last"` (as `init` would write it), `"first"` or `"none"`. See [Wall pass](../../user-guide/pocket.md#wall-pass). |
| `depth_mm` | How deep to cut, measured down from the stock top. **Required.** |
| `step_down_mm` | The most to cut in one pass. `null` uses the tool's `step_down_mm`; if both are `null`, export refuses. |
| `depth_passes` | `"even"`, a new Pocket's: every pass the same depth, no deeper than the step-down. `"full_steps_first"`: full step-downs, the remainder last, as a project from before format 32 keeps ([Depth passes](../../user-guide/pocket.md#depth-passes)). |
| `step_over_fraction` | The stepover as a fraction of the tool diameter, more than 0 and at most 1. `null` uses the tool's `step_over_fraction`; if both are `null`, export refuses. See [Stepover](../../user-guide/pocket.md#stepover). |
| `direction` | `"climb"` or `"conventional"`, for the rings. Raster lines ignore it. See [Direction](../../user-guide/pocket.md#direction). |
| `stock_to_leave_mm` | Material to leave on the walls and round the islands, mm, 0 or more. See [Stock to leave](../../user-guide/pocket.md#stock-to-leave). |
| `rest_of` | `null`, or the id of an earlier Pocket of the same targets whose leftovers this one clears. See [Rest machining](../../user-guide/pocket.md#rest-machining). |
| `entry` | How the bit gets down to each pass: `"plunge"`, `{ "ramp": { "angle_deg": 15.0 } }` or `{ "helix": { "diameter_fraction": 0.8, "angle_deg": 5.0 } }`. See [Entry](../../user-guide/pocket.md#entry). |
| `corner_relief` | `"none"`, `"dogbone"` or `"t_bone"`: a notch in each corner the round bit cannot reach. See [Corner relief](../../user-guide/pocket.md#corner-relief). |
| `machining_order` | `"full_depth_first"` or `"pass_first"`. See [Machining order](../../user-guide/machining-order.md#machining-order). |
| `through_cut_allowance_mm` | How far below the stock bottom a pocket as deep as the stock goes, as for [Profile](../../user-guide/profile.md#cutting-through). |
| `safe_z_mm` | The height above the stock top for moves between cuts. |

### In the project file

```json
{
  "kind": "pocket",
  "id": "op2",
  "name": "Recess",
  "enabled": true,
  "targets": [ "i1" ],
  "tool": "t1",
  "strategy": "offset",
  "wall_pass": "last",
  "depth_mm": 3.0,
  "step_down_mm": null,
  "depth_passes": "even",
  "step_over_fraction": 0.4,
  "direction": "climb",
  "stock_to_leave_mm": 0.0,
  "rest_of": null,
  "entry": "plunge",
  "corner_relief": "none",
  "machining_order": "full_depth_first",
  "through_cut_allowance_mm": 0.0,
  "safe_z_mm": 5.0
}
```

## Safety

Before a Pocket's toolpath is handed to the post-processor, DreamCarve
sweeps the bit along every cutting move and checks that the swept area
stays inside the pocket, the stock to leave off its walls, and out of every
island (safety rule 12), and that
it stays on the stock. Ramp and helix moves are checked on the bit's
center, which must stay in the tool-center area: the same rule, measured
the cheap way. A corner relief notch cuts past the walls on purpose, so
each may also cut within its own corner's notch: the bit at most touches
the corner, and bites at most its radius past one of the corner's two
walls, nowhere else. If not, export fails and nothing is written.

## Warnings

| Code | Meaning |
| --- | --- |
| `pocket_no_room` | The bit is wider than the pocket everywhere; that shape is not cut. |
| `pocket_island_too_close` | An island is nearer the wall or another island than the bit needs to pass (its diameter plus twice the stock to leave); the material between them stays. |
| `entry_fallback` | The helix or ramp asked for does not fit a shape; it uses a ramp or a plunge instead. |
| `helix_diameter_reduced` | The helix fits a shape only smaller than asked; it is cut at the size that fits. |
| `relief_skipped` | The tool has no `step_down_mm`, so no corner is relieved. |
| `relief_corner_too_tight` | A corner's edge is shorter than the bit is wide, the bit cannot reach it, or its notch would cut into another wall; it keeps the bit's radius. |
| `relief_corner_not_cut` | The pocket did not cut to full depth where a corner's notch would start; that corner is skipped. |
| `rest_of_clears_nothing` | A rest machining Pocket's bit reaches nothing the earlier Pocket left; it cuts nothing. |

All codes are listed under [Warnings](../../user-guide/warnings.md).
