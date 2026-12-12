# Tapered ball nose settings

How to use it is in [Tapered ball nose](../../user-guide/tapered-ball-nose.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/tapered-ball-nose.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## What refuses it

These stop `check` and `export`, each naming the operation, tool or
field:

| Code or rule | When | What to do |
| --- | --- | --- |
| `tapered_ball_nose_range` | A tip not above 0, a taper not above 0 or above 45° per side, flutes not past the tangent height, or a cutting diameter not wider than the tip. | Correct the value; check per side against included. |
| `tool_value_unset` | A tip, taper or flute length is `null` and an operation uses the tool. | Set it, from the bit's maker or measured. |
| `v_bit_cone_exceeded` | The flank would be engaged past the cutting height: a carve's flat depth (plus an uncleared start depth), or with no flat depth its widest part; an Inlay's `depth_mm` on the female, `depth_mm − glue_gap_mm + plug_depth_mm` on the male. The message names the flutes or the cutting diameter. | A flat depth or a shallower one, a smaller inlay depth, or a bit with longer flutes or a wider cutting diameter. |
| `inlay_too_narrow_for_bit` | A part or gap of an Inlay's design is too narrow to round for the bit. | Widen it, lower `depth_mm − glue_gap_mm`, or use a finer tip. |
| `v_carve_needs_v_bit` | A Photo V-Carve with a tapered ball nose: its depth follows a V-bit's angle. | Use a V-bit. |
| `countersink_needs_v_bit` | A countersink with a tapered ball nose: its seat is a cone by purpose. | Use a V-bit. |
| `cutter_not_flat`, `clearing_needs_end_mill` | A tapered ball nose as the tool of an Outside, Inside, Left or Right Profile, a Pocket or an Inlay's cut-out (`cutter_not_flat`), or of a clearing pass (`clearing_needs_end_mill`). | Use a flat end mill there. |
| Safety rule 14 | A program, edited or wrong, takes the bit's profile through a wall or its flank past the cutting height. DreamCarve's own programs never fail it. | Export again; report it if it persists. |
| Safety rule 9 | A cut would take the bit's widest cut past the stock's edge. | Move the design in from the edge. |

The warnings it adds, `tapered_corners_softened`, `inlay_rounded_for_bit`,
`inlay_glue_gap_below_ball` and `inlay_plug_depth_below_ball`, are above
and in [Warnings](../../user-guide/warnings.md).

## Limits

- A tapered mill with a flat or bull tip is not modeled; Fusion import
  skips it.
- A Photo V-Carve and a countersink need a V-bit.
- No stored calibration of the bit: the coupon fit is the calibration.
- No 3D finishing with a tapered ball nose: that is phase 7.

## In the project file

```json
{
  "id": "t3",
  "name": "0.762 mm tip tapered ball nose",
  "vendor": null,
  "product_id": null,
  "number": 2,
  "cutter": { "tapered_ball_nose": { "tip_diameter_mm": 0.762, "taper_angle_deg": 6.7, "flute_length_mm": 19.05 } },
  "diameter_mm": 6.35,
  "flutes": 2,
  "feed_mm_min": 1524.0,
  "plunge_mm_min": 635.0,
  "rpm": 19000,
  "step_down_mm": null,
  "step_over_fraction": 0.1
}
```
