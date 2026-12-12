# Photo V-Carve settings

How to use it is in [Photo V-Carve](../../user-guide/photo-v-carve.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/photo-v-carve.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## Settings

| Field | Meaning |
| --- | --- |
| `kind` | `"photo_v_carve"`. |
| `id`, `name`, `enabled` | As every operation's. |
| `image` | The id of the bitmap to carve, such as `"b1"`. |
| `tool` | The id of a V-bit, with an angle above 0° and below 180°. |
| `max_depth_mm` | How deep black is carved below the start plane, above 0 and at most the bit's cone height. Never defaulted: `init` leaves it `null`. See [Picking a bit and a depth](../../user-guide/photo-v-carve.md#picking-a-bit-and-a-depth). |
| `start_depth_mm` | How far below the stock top the carve starts, 0 or more. 0 carves the stock top. See [Start depth](../../user-guide/photo-v-carve.md#start-depth). |
| `start_plane_cleared_externally` | `true` says another program cleared the start plane. See [Start depth](../../user-guide/photo-v-carve.md#start-depth). |
| `line_angle_deg` | The grooves' direction, counterclockwise from the X axis: 0 is along X, 90 along Y. At least 0 and less than 180. `init` writes 22.5. |
| `line_spacing_fraction` | How far apart the grooves are, as a fraction of a groove's width at `max_depth_mm`: 1.1 is 110 %. Above 0; below 1 warns. `init` writes 1.1. |
| `strategy` | `"raster"`, one set of grooves, or `"hatch"`, a second set at right angles after the first. |
| `invert` | `false`: black is deepest. `true`: white is deepest, for a dark wood. See [Dark and light wood](../../user-guide/photo-v-carve.md#dark-and-light-wood). |
| `sample_mm` | How far apart along a groove the picture is read, above 0. `init` writes 0.25. |
| `stepover_retract_mm` | How far above the start plane the bit lifts between grooves, above 0. `init` writes 1. |
| `through_cut_allowance_mm` | As every operation's; 0 for a carve. |
| `safe_z_mm` | The height above the stock top the bit travels at before the first groove and after the last. |

### In the project file

```json
"thickness_mm": 12.0,
"feed_mm_min": 1000.0,
"plunge_mm_min": 300.0,
"rpm": 18000,
"max_depth_mm": 1.5,
```

## Safety

Every Photo V-Carve program passes the [safety](../../user-guide/safety.md) rules. Those
that matter most here:

- **Rule 16, the grooves stay in the picture** ([Safety
  rules](../../reference/safety-rules.md)): every cut stays inside the picture's footprint and between the
  start plane and `max_depth_mm` below it, and every move between grooves
  is a feed move at `stepover_retract_mm` above the start plane.
- **Rule 14, the shank stays out**: the bit's flank is engaged no
  deeper than its cone, counted from the start plane when an earlier
  Pocket or V-Carve floor clears it, and from the stock top otherwise.
  The picture's edge is not a wall: the groove may run past it by half
  its width, which rule 9 keeps on the stock.
- **Rule 9, the cut stays on the stock**: each groove, widened to its
  width at the stock top.

## Errors

These stop `check` and `export`. Each names the operation and the field.

| Code | Message says | What to do |
| --- | --- | --- |
| `photo_unknown_bitmap` | "operation … carves bitmap …, which does not exist" | Set `image` to a bitmap of the project; `dreamcarve image list` shows them. |
| `operation_value_unset` | "… max_depth_mm is not set" | Set `max_depth_mm`. |
| `v_bit_cone_exceeded` | "operation … engages tool … … mm deep, but the bit's cone is only … mm tall …", with "from the stock top (its start depth, which no Pocket or V-Carve floor of the project clears, plus its max_depth_mm)" when the start plane is not cleared | Use a smaller `max_depth_mm` or a bit with a taller cone; clear the start depth with a Pocket. |
| `v_carve_needs_v_bit`, `v_bit_angle_range` | The tool is not a V-bit (a [tapered ball nose](../../user-guide/tapered-ball-nose.md) included: a Photo V-Carve's depth follows a V-bit's angle), or its angle is not above 0 and below 180. | Use a V-bit. |
| `photo_line_angle_range` | "… has line_angle_deg …; the grooves' angle is 0 degrees or more and less than 180" | Use 0 to 179.99; 180 is the same as 0. |
| `photo_line_spacing_positive` | "… has line_spacing_fraction …; the spacing of the grooves is a fraction of a groove's width, above 0" | Use 1 or more, usually 1.1. |
| `photo_sample_positive` | "… has sample_mm … mm; the distance between samples along a groove is above 0" | Use 0.1 to 0.5. |
| `photo_retract_positive` | "… has stepover_retract_mm … mm; the lift between grooves is above 0" | Use 1. |
| `start_depth_negative` | "… has start_depth_mm … mm; the start plane is a depth below the stock top, 0 or more" | Use 0 or more. |
| `start_depth_uncleared` | "… starts … mm below the stock top, but no enabled Pocket, nor the flat floor of an enabled V-Carve, before it contains its picture's footprint; …" | See [Start depth](../../user-guide/photo-v-carve.md#start-depth). |

Export also stops at a picture that would take more than 2 000 000
moves, and at a groove off the stock, as shown above. Problems with the
picture itself (its size, its PNG) are the bitmap's, listed in
[Warnings: Photo V-Carve](../../user-guide/warnings.md#photo-v-carve).

## Warnings

| Code | When |
| --- | --- |
| `photo_lines_overlap` | `line_spacing_fraction` is below 1, so the darkest grooves overlap. |
| `start_depth_mismatch` | An earlier Pocket or V-Carve floor holds the picture's footprint at another depth than `start_depth_mm`: "… the Pocket before it whose area contains its picture's footprint, is … mm deep …". |

## Limits

- One picture per operation, carved whole: no part of a picture, and no
  vector boundary to carve it inside.
- No picture editing: contrast, cropping and rotation are done in an
  image editor first ([Images](../../user-guide/images.md#choosing-a-picture)).
- The picture cannot be rotated: turn it before you add it. The grooves
  can run at any angle.
- Brightness is a groove's depth, never a surface: carving a picture as
  a relief is a later phase's.
- No ball-nose or engraving bit; a V-bit only.
- One pass: there is no step-down, so a deep picture in a hard wood is
  cut in one pass at its full depth. Keep `max_depth_mm` modest in hard
  woods, or slow the feed.
