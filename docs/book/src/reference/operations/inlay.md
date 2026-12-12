# Inlay settings

How to use it is in [Inlay](../../user-guide/inlay.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/inlay.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## Settings

| Field | Meaning |
| --- | --- |
| `id` | The operation's id, shown in messages. |
| `name` | Your name for it, written in the program. |
| `enabled` | `false` leaves the operation out of the program, with a warning. |
| `targets` | The ids of the instances that make the design. Every closed outline of each takes part, nested as for a [V-Carve](../../user-guide/v-carve.md#medial-lines-and-depth): an outline inside another is a hole in the design. Open paths are skipped with the warning `vcarve_target_open`. |
| `tool` | The id of the tool: a V-bit or a tapered ball nose. It cuts both boards. See [Choosing the bit](../../user-guide/inlay.md#choosing-the-bit) and [With a tapered ball nose](../../user-guide/inlay.md#with-a-tapered-ball-nose). |
| `male_board` | The board the male is cut from: `{ "width_mm": …, "height_mm": …, "thickness_mm": … }`. Width and height `null` are the stock's; set them, above 0, for a male board of another size. The thickness is the male board's own, above 0: until it is set, only the female is cut, with the warning `inlay_male_board_unset`. See [One project, two boards](../../user-guide/inlay.md#one-project-two-boards). |
| `depth_mm` | How deep the female's pocket is, above 0. See [The four values](../../user-guide/inlay.md#the-four-values). |
| `glue_gap_mm` | The gap left under the seated plug, 0 or more and below `depth_mm`. The value you change to adjust the fit. |
| `plug_depth_mm` | How much deeper than its walls need the male cuts the band round the plug, above 0. |
| `margin_mm` | How far beyond the design the male's band reaches, above 0. Needed once the male is cut, unless a `boundary` draws the band's edge; the female ignores it. |
| `outline_rounding_mm` | `null`, or how much the male's band is rounded, above 0: its outer edge curves in no tighter than this radius, and gaps narrower than about twice it fill. The female ignores it. See [The band's outer edge](../../user-guide/inlay.md#the-bands-outer-edge). |
| `boundary` | `[]`, or a list of instance ids such as `["i3"]`: closed shapes whose union is the band's outer edge, in place of `margin_mm` and `outline_rounding_mm`, which are then ignored. The design must lie strictly inside them, and they are not targets. The female ignores it. See [The boundary](../../user-guide/inlay.md#the-boundary). |
| `clearing` | End-mill clearing passes for the flat floor, as a [V-Carve's](../../user-guide/v-carve.md#clearing-passes), largest end mill first, on both boards. `[]` for none. On the male, the first whose end mill fits the band's floor also cuts the band's outer edge upright. |
| `depth_passes` | How the clearing passes and the cut-out share their depth among their passes: `"even"`, a new Inlay's, every pass the same depth; `"full_steps_first"`, full step-downs and the remainder last, as a project from before format 32 keeps. As a [Pocket's](../../user-guide/pocket.md#depth-passes). |
| `step_over_fraction` | How far apart the V-bit's rings are where it clears floor itself, as a fraction of its cut width at the floor, above 0 and at most 1. `null` uses the tool's. Always needed: both boards have a floor. Use 0.1. See [The V-bit floor](../../user-guide/v-carve.md#the-v-bit-floor). |
| `machining_order` | `"full_depth_first"` or `"pass_first"`. An Inlay is cut in one pass, so both give the same program. |
| `through_cut_allowance_mm` | As every operation has. 0 for an inlay. |
| `safe_z_mm` | The height above each board's top the bit travels at between cuts. |
| `surface` | `null` for a flat inlay, as every Inlay before format 34; or `{ "models": [...], "raise_mm": 6.0, "margin_mm": null, "clean_up_mm": null, "flush_up": true }` for an inlay in a carved surface. See [An inlay in a carved surface](../../user-guide/inlay.md#an-inlay-in-a-carved-surface). |
| `cut_out` | The male's: `null`, or an end-mill pass that frees the plug from the male board, run last: `{ "tool": …, "tabs": …, "through_cut_allowance_mm": … }`. See [Cutting the plug free](../../user-guide/inlay.md#cutting-the-plug-free). The female ignores it. |

The depth, glue gap and plug depth are always needed, and the margin
once the male is cut (not with a [boundary](../../user-guide/inlay.md#the-boundary)): `null` until set, and `check` names each one still
unset.

### In the project file

```json
{
  "kind": "inlay",
  "id": "op1",
  "name": "DC",
  "enabled": true,
  "targets": [ "i1", "i2" ],
  "tool": "t3",
  "male_board": { "width_mm": null, "height_mm": null, "thickness_mm": 12.0 },
  "depth_mm": 4.0,
  "glue_gap_mm": 1.0,
  "plug_depth_mm": 2.0,
  "margin_mm": 8.0,
  "outline_rounding_mm": 10.0,
  "boundary": [],
  "clearing": [
    { "tool": "t2", "strategy": "offset", "direction": "climb", "entry": { "ramp": { "angle_deg": 15.0 } } }
  ],
  "depth_passes": "even",
  "step_over_fraction": 0.1,
  "machining_order": "full_depth_first",
  "through_cut_allowance_mm": 0.0,
  "safe_z_mm": 10.0,
  "surface": null,
  "cut_out": { "tool": "t2", "tabs": { "placement": { "kind": "count", "count": 4 }, "width_mm": 6.0, "height_mm": 3.0, "shape": "rect", "on_holes": false, "avoid_corners": true }, "through_cut_allowance_mm": 0.2 }
}
```

## The four values

One Inlay holds them for both boards, so the female and the male always
agree. Change one, and both boards' programs follow.

| Field | What it sets | What changing it does |
| --- | --- | --- |
| `depth_mm` (D) | The female's pocket depth: its walls slope from the surface down to a flat floor D deep. | A deeper inlay survives more planing. About 2.5 mm is usual for a decorative inlay and about 6 mm for a cutting board. The male's plug grows with it. |
| `glue_gap_mm` (G) | The gap between the seated plug's face and the pocket's floor. The male's **start plane**, where its walls pass exactly through the design's outline, is `D − G` below its top, so the plug is `D − G` tall. | Larger: a shorter plug, that seats sooner on its walls, with more gap under it. Smaller: a taller plug, with less gap under it; 0 makes the plug exactly as tall as the pocket is deep. See [The fit](../../user-guide/inlay.md#the-fit). Start at 0 or 0.25 mm. |
| `plug_depth_mm` (P) | How far below the start plane the male's band is cut flat. The band's floor is `D − G + P` below the male's top. | With the plug seated, the band, and the rest of the male board, stand P above the female's surface: the room you saw through to take the backing off. 1.3 to 1.8 mm is usual. |
| `margin_mm` (M) | How far beyond the design the male's band reaches, at the start plane. | The band you cut the plug free in. 5 to 7.5 mm is usual; 8 mm is easy to saw in. Larger costs time, not fit. |

With the quick start's D 4, G 1, P 2: the pocket is 4 mm deep; the plug is
3 mm tall above its start plane, 3 mm below the male's top; the band's
floor is 5 mm below the top; seated, the plug's face is 1 mm above the
pocket's floor and the band 2 mm above the female's surface.

## Safety

Every Inlay program passes the [safety](../../user-guide/safety.md) rules, each against
its own board: the female's against the stock, the male's against the
male board, its thickness, its size and its origin. So a male program
may go no lower than the male board's bottom (the cut-out's own
allowance below it) and stays on the male board's rectangle. Rule 14
holds the V-bit's cone to its board's own material: the
design for the female, its near parts merged as the generator merges
them; the surround (the band and the design's holes) for the male, with the start plane `depth_mm − glue_gap_mm` below the male board's top and
the flank engaged from that top. When a clearing pass cuts the male's
band edge upright, the board beyond that edge stands to the male board's
top, so the V-bit's cone is also held inside the band right up to that
top.
The band, its rounding and which pass cuts its edge are worked out again
from the project. A clearing pass is held as a Pocket of its floor. A
male's cut-out is held to the band's flat floor ring and to its own path
along the ring's outer edge, both worked out again from the project: the
end mill's center stays on that path, its whole cutter stays clear of
both the ring's edges at every depth, it goes no deeper than its own
`through_cut_allowance_mm` below the male board, and it never plunges
into one of its tabs.

## Errors

These stop `check` and `export`.

| Code | Message says | What to do |
| --- | --- | --- |
| `operation_value_unset` | "operations[…].depth_mm is not set", and the same for `glue_gap_mm`, `plug_depth_mm`, and once the male board's thickness is set `margin_mm` | Set the value. |
| `out_of_range` | `depth_mm` or `plug_depth_mm` is not above 0, or `glue_gap_mm` is below 0 | Set a value in range. |
| `inlay_glue_gap_not_below_depth` | "… has glue_gap_mm … mm, not below its depth_mm … mm; the male starts depth_mm − glue_gap_mm below the stock top, so its plug would have no wall to seat …" | Make the glue gap smaller than the depth. |
| `inlay_margin_positive` | "… is a male inlay with margin_mm … mm; its surround is carved that far beyond the design, so it must be above 0 …" | Set a margin above 0; 5 to 8 mm. With a [boundary](../../user-guide/inlay.md#the-boundary) no margin is needed. |
| `inlay_male_board_size` | "… has male_board.width_mm … mm; the male board's size must be above 0. Set it to null to use the stock's" (or `height_mm`) | Set the male board's size above 0, or `null` for the stock's. |
| `inlay_male_board_thickness` | "… has male_board.thickness_mm … mm; measure the male board and set its thickness, above 0" | Set the male board's measured thickness. |
| `inlay_male_boards_differ` | "… cuts its male on a male_board other than operation …'s; every Inlay of a project cuts its male on the one male board, so give them the same male_board" | Give every Inlay the same `male_board`. See [Two Inlays](../../user-guide/inlay.md#two-inlays). |
| `inlay_boundary_unknown`, `inlay_boundary_open`, `inlay_boundary_is_target`, `inlay_boundary_crosses_design` | The drawn [boundary](../../user-guide/inlay.md#errors-and-warnings) names no instance, has an open outline, is also a target, or does not enclose the design | Close, rename or redraw it as the message says. |
| `inlay_outline_rounding` | "… has outline_rounding_mm … mm; the male's band is rounded by that radius, so it must be above 0 …" | Set a radius above 0, or `null` for none. |
| `v_carve_needs_v_bit` | "operation … carves with tool …, an end mill; a carve's depth follows the bit's profile, so it needs a V-bit or a tapered ball nose" | Give the Inlay a V-bit or a tapered ball nose. |
| `v_bit_angle_range` | "tool … has an included angle of … degrees; …" | Fix the tool's `included_angle_deg`. |
| `inlay_too_narrow_for_bit` | "operation … has a part (or gap) … mm wide at (…, …), but its tapered ball nose needs … mm there to carve both boards so the plug seats; …" | Widen the part or gap in the drawing, lower `depth_mm − glue_gap_mm`, or use a bit with a finer tip ([With a tapered ball nose](../../user-guide/inlay.md#with-a-tapered-ball-nose)). |
| `tapered_ball_nose_range`, `tool_value_unset` | The Inlay's tapered ball nose has a value out of range, or unset | Correct or set it ([Tapered ball nose](../../user-guide/tapered-ball-nose.md#entering-one)). |
| `v_bit_cone_exceeded` | "operation … engages tool … … mm deep …"; for the male "… from the stock top (its start plane, depth_mm − glue_gap_mm below the stock top, plus its plug_depth_mm; the plug above the start plane is never cleared)", the stock top being the male board's | See [Choosing the bit](../../user-guide/inlay.md#choosing-the-bit). The female's is at `depth_mm`, the male's at `plug_depth_mm`; with both boards cut, both can be reported. |
| `inlay_cut_out_no_room` | "… cuts its plug out with tool …, … mm across, along the outer edge of the band's flat floor; with margin_mm … mm that floor is narrower than the tool … Raise margin_mm to at least … mm …, or use a narrower end mill" | Raise `margin_mm`, or use a narrower end mill. |
| `cutter_not_flat` | "… cuts its plug's cut-out with tool …, a V-bit; …" at `cut_out.tool` | Give the cut-out a flat end mill. |
| (none) | "operation …'s male design is … mm from the stock's … edge, which clips its band, but the band needs … mm there …; move the design at least … mm away from that edge, or make the stock at least … mm wide (or long) with the design centered", the stock being the male board | Move the design, or use a bigger male board, by at least what it says; or a smaller V-bit or end mill. See **At the board's edge** above. |

The clearing errors (`clearing_needs_end_mill`, `clearing_dangling_tool`)
are as a [V-Carve's](../../user-guide/v-carve.md#errors). An Inlay has no start depth, so
the start depth errors never name one, and it always has a floor, so
`clearing_needs_flat_depth` never does either. Export also stops when
neither the operation nor its V-bit sets `step_over_fraction`.

## Warnings

| Code | When |
| --- | --- |
| `glue_up_nothing_after` | An Inlay on the model's surface has Flush up off and no enabled operation after it on its side: the plug's back is left as sawn, at the stock top. Turn Flush up on, or add the operations that finish the part. |
| `inlay_male_board_unset` | The male board has no thickness set, so only the female is cut. Measure the male board and set `male_board.thickness_mm`. |
| `inlay_male_mirrored` | Every Inlay that cuts its male, once: a note giving the mirror line. |
| `inlay_plug_base_thin` | The male leaves less than 6 mm of the male board under its band. |
| `inlay_rounded_for_bit` | The Inlay's tapered ball nose rounds the design's points or inward corners on both boards; it gives the radius and the largest change ([With a tapered ball nose](../../user-guide/inlay.md#with-a-tapered-ball-nose)). |
| `inlay_glue_gap_below_ball`, `inlay_plug_depth_below_ball` | `glue_gap_mm` or `plug_depth_mm` is below the tapered ball nose's tangent height; it says how proud the plug stands, or how far its wall opens. |
| `inlay_band_edge_v_wall` | A male has clearing passes, but none fits its band's floor, so the V-bit cuts the band's outer edge as a sloped wall; it names the margin that would let a pass cut it upright. |
| `inlay_band_clipped` | The male's band runs past the male board's edge, so it is clipped to the board there; it names the edges and the narrowest band left. |
| `inlay_margin_ignored` | `margin_mm` or `outline_rounding_mm` is set beside a `boundary`, which replaces both ([The boundary](../../user-guide/inlay.md#what-it-replaces)). |
| `inlay_boundary_empty` | A listed boundary shape holds no part of the design. |
| `inlay_boundary_hole_ignored` | A listed boundary shape has a hole; it is ignored and cut as band ([The boundary](../../user-guide/inlay.md#several-boundaries)). |
| `inlay_parts_merged` | Two parts of the design come closer than the merge distance, so both boards cut them as one shape ([Parts that nearly touch](../../user-guide/inlay.md#parts-that-nearly-touch)). |
| `inlay_hole_filled` | A hole of the design is narrower than the merge distance everywhere, so both boards cut it as part of the shape round it ([Parts that nearly touch](../../user-guide/inlay.md#parts-that-nearly-touch)). |
| `vcarve_target_open` | A target is an open path; it is skipped. |
| `clearing_no_room`, `clearing_not_descending` | As for a [V-Carve](../../user-guide/v-carve.md#warnings). |

[Warnings](../../user-guide/warnings.md) says what to do about each.

## Limits

- One Inlay on the model's surface in a project: its glue-up stops the
  stock's programs once. Use one per project.
- On a curved floor the clearing passes are end mills; a ball nose or a
  tapered ball nose clears only a flat floor.
- Every male of a project is cut on one male board.
- The cut-out frees the plug on its backing; the backing is not removed:
  that is a saw and a plane, after the glue-up.
- The cut-out has no entry ramp or lead: it plunges at the plunge rate,
  a step-down at a time.
- A V-bit is an ideal point; a real tip has a small flat. The fit
  procedure absorbs it, as it absorbs a bit whose angle is a little off.
  A tapered ball nose's ball is modeled; a coupon absorbs the
  difference between its catalog numbers and its real cut.
