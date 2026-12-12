# Bore settings

How to use it is in [Bore](../../user-guide/bore.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/bore.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## Settings

| Field | Meaning |
| --- | --- |
| `id` | The operation's id, shown in messages. |
| `name` | Your name for it, written in the program. |
| `enabled` | `false` leaves the operation out of the program, with a warning. |
| `targets` | The ids of the instances to bore. Every circle among their outlines is a hole; any other outline is skipped with a warning, as for a [Drill](../../user-guide/drill.md#which-outlines-are-holes). |
| `tool` | The id of the tool to bore with: a flat end mill (`"end_mill"`). Any other cutter is an error at `check`, because a Bore cuts the wall with the side of the bit. |
| `depth_mm` | How deep to cut, measured down from the stock top. **Required.** To cut through, use the stock's `thickness_mm`: the hole then goes `through_cut_allowance_mm` further. |
| `pitch_mm` | How far the helix goes down in each turn. `null` uses the tool's `step_down_mm`. It must be more than 0 and no more than the tool's `step_down_mm`; a larger pitch is an error at `check`. See [Pitch](../../user-guide/bore.md#pitch). |
| `direction` | `"climb"` (the usual) or `"conventional"`, as for [Pocket](../../user-guide/pocket.md) and [Profile](../../user-guide/profile.md). Climb turns counter-clockwise seen from above, conventional clockwise. |
| `stock_to_leave_mm` | Material to leave on the wall, 0 or more: the hole comes out this much smaller all round. 0 by default. See [Finishing](../../user-guide/bore.md#finishing). |
| `through_cut_allowance_mm` | How far below the stock bottom a hole cut through goes, as for [Profile](../../user-guide/profile.md#cutting-through). 0 by default. |
| `safe_z_mm` | The height above the stock top for moves between holes. Must be more than 0. |

The tool needs a `feed_mm_min` and a `plunge_mm_min`, and, unless
`pitch_mm` is set, a `step_down_mm`. Export needs its `rpm` set too, as for
every operation.

### In the project file

```json
{
  "kind": "bore",
  "id": "op3",
  "name": "Screw holes",
  "enabled": true,
  "targets": [ "i5", "i6", "i7", "i8" ],
  "tool": "t3",
  "depth_mm": 12.0,
  "pitch_mm": null,
  "direction": "climb",
  "stock_to_leave_mm": 0.0,
  "through_cut_allowance_mm": 0.2,
  "safe_z_mm": 15.0
}
```

## Safety

`export` checks the written program of every Bore: every move stays
within the helix radius of one of its holes' centers, so nothing cuts
past the wall you drew, and nothing goes below the stock bottom less
`through_cut_allowance_mm` ([Safety](../../user-guide/safety.md#what-dreamcarve-checks)).
A Bore is an inside cut, so put it before the Profile that cuts its part
out; after it, `check` warns `cut_inside_freed_part` or
`cut_inside_tab_held_part` ([Machining order](../../user-guide/machining-order.md)).

## Warnings

| Code | Meaning |
| --- | --- |
| `bore_target_not_circle` | A target outline is not a circle, or is open, so it is not bored. |
| `bore_no_room` | The bit, with the stock to leave, does not fit the hole or fits it too closely to spiral, so it is not bored. Use a smaller end mill, or a Drill for a hole the bit's size. |
| `bore_leaves_core` | The hole is more than twice the bit's diameter, so a helix would leave a core standing; it is not bored. Use a Pocket, or a bigger end mill. |
| `bore_no_holes` | Every target was skipped, so the operation cuts nothing. |

The errors are those of every operation (a missing feed or plunge rate,
a depth below the stock bottom plus the allowance), and a pitch that is
not more than 0, more than the tool's step-down, or too fine to write.
