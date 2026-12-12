# V-Carve settings

How to use it is in [V-Carve](../../user-guide/v-carve.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/v-carve.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## Settings

| Field | Meaning |
| --- | --- |
| `id` | The operation's id, shown in messages. |
| `name` | Your name for it, written in the program. |
| `enabled` | `false` leaves the operation out of the program, with a warning. |
| `targets` | The ids of the instances to carve. Every closed outline of each one takes part, nested as for a Pocket: an outline inside another is an island, left standing. Open paths are skipped with the warning `vcarve_target_open`. Outlines that cross are an error. |
| `tool` | The id of the tool. A V-bit, `"cutter": { "v_bit": { "included_angle_deg": 90.0 } }`, with an angle above 0° and below 180°, or a tapered ball nose ([The project file: tools](../../user-guide/project-file.md#tools)). See [Choosing a bit angle](../../user-guide/v-carve.md#choosing-a-bit-angle). |
| `strategy` | `"medial"`, along the shape's middle (see [Medial lines and depth](../../user-guide/v-carve.md#medial-lines-and-depth)), or `{ "offset": { "step_over_mm": 0.5, "direction": "climb" } }`, in rings stepping in from the outline (see [Offset strategy](../../user-guide/v-carve.md#offset-strategy)). |
| `clearing` | The clearing passes, in the order they cut: a list of `{ "tool", "strategy", "direction", "entry" }`, largest end mill first. `[]` for none. Needs a flat depth. See [Clearing passes](../../user-guide/v-carve.md#clearing-passes). |
| `depth_passes` | How each clearing pass shares its depth among its passes: `"even"`, a new V-Carve's, every pass the same depth; `"full_steps_first"`, full step-downs and the remainder last, as a project from before format 32 keeps. As a [Pocket's](../../user-guide/pocket.md#depth-passes). Nothing else of the carve has passes. |
| `flat_depth_mm` | `null` to carve every part of the shape to its full depth, or the depth of a flat floor below the start plane, more than 0. See [Flat depth](../../user-guide/v-carve.md#flat-depth). |
| `start_depth_mm` | How far below the stock top the carve starts, 0 or more. 0 carves the stock top. See [Start depth](../../user-guide/v-carve.md#start-depth). |
| `start_plane_cleared_externally` | `true` says another program cleared the start plane, when no Pocket or V-Carve floor in this project does. `false` otherwise. See [Start depth](../../user-guide/v-carve.md#start-depth). |
| `surface_models` | `[]` for a carve from the flat stock top, as every V-Carve before format 34; or the ids of models, such as `["i2"]`, whose carved surface every depth is measured from. See [On the model's surface](../../user-guide/v-carve.md#on-the-models-surface). |
| `step_over_fraction` | How far apart the V-bit's rings on the flat floor are, as a fraction of the bit's cut width at the flat depth, more than 0 and at most 1. `null` uses the tool's `step_over_fraction`. Needed only with a flat depth. See [The V-bit floor](../../user-guide/v-carve.md#the-v-bit-floor). |
| `machining_order` | `"full_depth_first"` or `"pass_first"`, as for a Pocket. A V-Carve is cut in one pass, so both give the same program. |
| `through_cut_allowance_mm` | How far below the stock bottom the cut may go, as every operation has. 0 for a carve. |
| `safe_z_mm` | The height above the stock top the bit travels at between cuts. |

### In the project file

```json
{
  "kind": "v_carve",
  "id": "op2",
  "name": "Background",
  "enabled": true,
  "targets": [ "i2", "i3" ],
  "tool": "t4",
  "strategy": "medial",
  "clearing": [
    { "tool": "t2", "strategy": "offset", "direction": "climb", "entry": { "ramp": { "angle_deg": 15.0 } } }
  ],
  "depth_passes": "even",
  "flat_depth_mm": 2.5,
  "start_depth_mm": 0.0,
  "start_plane_cleared_externally": false,
  "surface_models": [],
  "step_over_fraction": 0.1,
  "machining_order": "full_depth_first",
  "through_cut_allowance_mm": 0.0,
  "safe_z_mm": 15.0
}
```

## Safety

Every V-Carve program passes the [safety](../../user-guide/safety.md) rules, and one more,
rule 14, which holds the V-bit's cone, not just its tip, to the carve: the
cone never passes through a wall of the shape below the start plane, the
tip never goes below the flat depth, the flank is never engaged deeper
than the cone height, and the only cut above the start plane is a
straight descent. A tapered ball nose is held the same way on its own
profile, with its cutting height in place of the cone height. A clearing pass is held as a Pocket of the floor. See
[Safety](../../user-guide/safety.md), rule 14.

## Errors

These stop `check` and `export`. Each names the operation, and the field,
shape or tool concerned.

| Code | Message says | What to do |
| --- | --- | --- |
| `v_carve_needs_v_bit` | "operation … carves with tool …, an end mill; a carve's depth follows the bit's profile, so it needs a V-bit or a tapered ball nose" | Give the operation a V-bit or a tapered ball nose. |
| `v_bit_angle_range` | "tool … has an included angle of … degrees; a V-Carve, an Inlay, a Photo V-Carve or a countersink needs a V-bit angle above 0 and below 180 degrees …" | Fix the tool's `included_angle_deg`. |
| `v_bit_cone_exceeded` | "operation … engages tool … … mm deep, but the bit's cone is only … mm tall; below that the shank cuts …", or at export "operation … carves … with its V-bit's flanks engaged … mm deep …"; for a tapered ball nose "… engaged … mm, past the bit's … mm flutes …" or "… past … mm, where it reaches its … mm cutting diameter …" | The flat depth (plus a start depth no Pocket or V-Carve floor clears), or with no flat depth the widest part of a shape, needs more than the cone, or than a tapered ball nose's cutting height. Set or lower `flat_depth_mm`, use a wider bit, a larger angle or longer flutes, or clear the start depth with a Pocket. |
| `tapered_ball_nose_range`, `tool_value_unset` | A tapered ball nose's tip, taper, flute length or cutting diameter is out of range, or unset ([Tapered ball nose: entering one](../../user-guide/tapered-ball-nose.md#entering-one)) | Correct or set the value. |
| `clearing_needs_flat_depth` | "operation … has clearing passes but no flat_depth_mm …" | Set a flat depth, or remove the passes. |
| `clearing_needs_end_mill` | "clearing pass … of operation … cuts with tool …, …; a clearing pass is cut as a Pocket, which only a flat end mill cuts to size …" | Use an end mill for the pass. |
| `clearing_dangling_tool` | "clearing pass … of operation … uses tool …, which does not exist" | Fix the pass's `tool`. |
| `start_depth_negative` | "operation … has start_depth_mm … mm; the start plane is a depth below the stock top, 0 or more" | Set 0 or more. |
| `start_depth_uncleared` | "operation … starts … mm below the stock top, but no enabled Pocket, nor the flat floor of an enabled V-Carve, before it contains its targets; …" | Add a Pocket of that depth before the carve (or carve on the flat floor of an earlier V-Carve at that depth), or set `start_plane_cleared_externally` to `true` if another program clears it. |

Export also stops when a carve with a floor to cut has no step-over
("operation … has no step_over_fraction and tool … sets none"), and when
an offset carve's `step_over_mm` is unusable.

## Warnings

| Code | When |
| --- | --- |
| `vcarve_target_open` | A target is an open path, which has no area; it is skipped. |
| `vcarve_no_medial_axis` | A shape is too thin for a medial line to be found; it is not carved. |
| `vcarve_sampling_budget` | A shape is so long for its width that its medial lines are found coarsely; fine details may be smoothed. |
| `clearing_no_room` | A clearing pass can reach nothing the passes before it left; it has no program. |
| `clearing_not_descending` | A clearing pass's end mill is wider than the one before it. |
| `start_depth_mismatch` | An earlier Pocket, or an earlier V-Carve's flat floor, contains the targets, at a depth other than the start depth. |
| `tapered_corners_softened` | A tapered ball nose cannot follow some convex corners below the surface; it names how many, the one that changes most, and the radius that would let it ([With a tapered ball nose](../../user-guide/v-carve.md#with-a-tapered-ball-nose)). |

[Warnings](../../user-guide/warnings.md) says what to do about each.

## Limits

- A V-bit is an ideal point. A real V-bit's tip has a small flat, so the
  finest corners come out a little rounded and the carve a little deeper
  than its width needs; nothing models the flat yet. A tapered ball
  nose's round tip is modeled ([With a tapered ball
  nose](../../user-guide/v-carve.md#with-a-tapered-ball-nose)); a tapered bit with a flat tip is not.
- Open paths are not carved: cut a line at a fixed depth with an
  [Engrave](../../user-guide/engrave.md).
- No depth passes: one pass, whatever the depth.
- No corner sharpening, and no clearing with a ball nose or engraving
  bit.
- Text is not drawn by DreamCarve: convert lettering to outlines in your
  drawing program (Inkscape: Path → Object to Path) before `init`.
