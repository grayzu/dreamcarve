// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A Profile's last pass stock to leave (#284; `docs/specs/phase-2/design.md`,
//! "Phase 2 addendum (#73)", A8; VCarve's 2D Profile "Last Pass
//! Stock to leave", Fusion's 2D Contour stock to leave and finishing pass).
//! PureCutCNC has no counterpart: it leaves stock with a separate rough
//! operation, so this is DreamCarve's own.
//!
//! Every pass but the last runs on the stock path, `r + a` from the
//! part on the waste side, and the last on the part's path at `r`. Each
//! stock path is the same offset as the part's path with the larger
//! distance, for a closed outline and, Left or Right, for an open path
//! (#311); this module makes it, refuses a drawing it cannot follow,
//! and carries the part path's tabs onto it.

use super::tab_descent::onto_slope;
use super::{Offset, check_band, region_shapes};
use crate::block::CutBlock;
use crate::error::{CamError, ShapeRef};
use crate::overlap::within;
use crate::passes::pass_z_mm;
use crate::tabs::{LapRates, PathTabs, RaisedSpan};
use crate::toolpath::{Move, MoveKind};
use dc_geometry::{
    Arc, Contour, EPS_MM, Point, Point3, Polyline, Region, Vec2, Vertex, distance_mm,
    nearest_point, offset, offset_open,
};
use dc_project::{LastPass, ProfileOp, Side, TabShape, Tool};
use std::collections::BTreeMap;

/// Refuses a last pass the generator cannot cut (validation reports each
/// first): one On line, which has no wall to leave material on
/// ([`CamError::LastPassNeedsSide`]; Left and Right have one since #311),
/// a stock to leave that is not more than
/// 0 and at most a third of the tool's `diameter_mm`, or a thickness that
/// is not more than 0 and at most `depth_mm` and the `step_down_mm` in
/// effect (#310 review: the last pass is never thicker than a step)
/// ([`CamError::InvalidLastPass`]).
pub(super) fn check(
    op: &ProfileOp,
    last_pass: &LastPass,
    diameter_mm: f64,
    depth_mm: f64,
    step_down_mm: f64,
) -> Result<(), CamError> {
    if !op.side.has_wall() {
        return Err(CamError::LastPassNeedsSide { op: op.id.clone() });
    }
    let limit_mm = diameter_mm / 3.0;
    let stock_to_leave_mm = last_pass.stock_to_leave_mm;
    if !(stock_to_leave_mm.is_finite() && stock_to_leave_mm > 0.0 && stock_to_leave_mm <= limit_mm)
    {
        return Err(CamError::InvalidLastPass {
            op: op.id.clone(),
            field: "stock_to_leave_mm",
            value: stock_to_leave_mm,
            range: format!(
                "more than 0 and at most {limit_mm:.3} mm, a third of the {diameter_mm} mm tool"
            ),
        });
    }
    if let Some(thickness_mm) = last_pass.thickness_mm
        && !(thickness_mm.is_finite() && thickness_mm > 0.0 && thickness_mm <= depth_mm + EPS_MM)
    {
        return Err(CamError::InvalidLastPass {
            op: op.id.clone(),
            field: "thickness_mm",
            value: thickness_mm,
            range: format!("more than 0 and at most the {depth_mm} mm depth"),
        });
    }
    if let Some(thickness_mm) = last_pass.thickness_mm
        && thickness_mm > step_down_mm + EPS_MM
    {
        return Err(CamError::InvalidLastPass {
            op: op.id.clone(),
            field: "thickness_mm",
            value: thickness_mm,
            range: format!("at most the {step_down_mm} mm step-down"),
        });
    }
    Ok(())
}

/// The pass Zs of a cut `depth_mm` deep into stock `thickness_mm` thick
/// at `step_down_mm` ([`pass_z_mm`]), with `last_pass`'s thickness `t`:
/// the usual passes to `depth − t`, then one at the full depth. Without a
/// thickness, or with none set, the usual passes.
pub(super) fn pass_z(
    op: &ProfileOp,
    thickness_mm: f64,
    depth_mm: f64,
    step_down_mm: f64,
    last_pass: Option<&LastPass>,
) -> Result<Vec<f64>, CamError> {
    let full = pass_z_mm(
        &op.id,
        thickness_mm,
        depth_mm,
        step_down_mm,
        op.through_cut_allowance_mm,
        op.depth_passes,
    )?;
    let Some(last_mm) = last_pass.and_then(|l| l.thickness_mm) else {
        return Ok(full);
    };
    let rough_mm = depth_mm - last_mm;
    let mut z_mm = if rough_mm > EPS_MM {
        pass_z_mm(
            &op.id,
            thickness_mm,
            rough_mm,
            step_down_mm,
            op.through_cut_allowance_mm,
            op.depth_passes,
        )?
    } else {
        Vec::new()
    };
    z_mm.push(thickness_mm - depth_mm);
    Ok(z_mm)
}

/// How much more than `√2 · stock to leave` the last pass may take off
/// without being looked at further, mm (#310 review): the rounding of
/// offsets and sampling, so that a square corner, where it takes exactly
/// that, is cut. Also how much farther than the stock to leave a stretch must
/// run from the stock path to be one it stops short of (#324).
pub(super) const THICKNESS_SLACK_MM: f64 = 0.05;

/// What [`twins`] needs to know about one outline and its paths.
pub(super) struct Outline<'a> {
    /// The region the outline bounds a side of.
    pub region: &'a Region,
    /// The outline.
    pub contour: &'a Contour,
    /// The shape the outline is.
    pub shape: &'a ShapeRef,
    /// Which way the part's paths were offset from it.
    pub how: Offset,
    /// The part's paths: the outline offset by the tool radius.
    pub centres: &'a [Contour],
}

/// The stock paths of one outline (#284): the outline offset by the
/// radius plus `stock_to_leave_mm` the same way as its part paths, one for
/// each of `outline.centres`, in their order. The design's "band and
/// narrowness checks with `D + 2a`" (A8 step 2):
///
/// - Inside, a stock path that comes closer than `r + a` to another
///   line of the region would cut that line's skin, or the part beyond
///   it: [`CamError::BandNarrowerThanStockToLeave`] naming both lines.
/// - Where the outline is wider than the bit but narrower than `D + 2a`
///   (a neck, a slot, a small hole, the mouth of an inlet), the
///   stock to leave offset vanishes, splits or merges, so its loops are not
///   one for each part path: [`CamError::ShapeNarrowerThanStockToLeave`].
/// - The last pass takes off, at any point, at most how far its path
///   runs from the stock path there ([`cuts_only_corners`]; #310
///   review, changed in #324): nowhere more than a third of the bit (or
///   `√2 · a` plus [`THICKNESS_SLACK_MM`], a square corner's, where that
///   is more), and more than a square corner's only at a corner, where
///   the earlier passes cut both walls and stop short of the wedge
///   between. A notch, slot or inlet the earlier passes bridge and skip,
///   or a tip so narrow that its wedge is thicker, would leave the last
///   pass that much to cut at full depth:
///   [`CamError::ShapeNarrowerThanStockToLeave`] too.
pub(super) fn twins(
    op: &ProfileOp,
    tool: &Tool,
    outline: &Outline<'_>,
    shapes: &[(ShapeRef, Contour)],
    stock_to_leave_mm: f64,
    tolerance_mm: f64,
) -> Result<Vec<Contour>, CamError> {
    let radius_mm = tool.diameter_mm / 2.0;
    let narrow = || CamError::ShapeNarrowerThanStockToLeave {
        op: op.id.clone(),
        shape: outline.shape.clone(),
        diameter_mm: tool.diameter_mm,
        stock_to_leave_mm,
    };
    let reach_mm = radius_mm + stock_to_leave_mm;
    let found = match outline.how {
        Offset::Grow => offset(outline.contour, reach_mm),
        Offset::Shrink => offset(outline.contour, -reach_mm),
        // Refused before: On line has no stock to leave.
        Offset::None => return Err(narrow()),
    };
    if found.len() != outline.centres.len() {
        return Err(narrow());
    }
    check_band(
        &op.id,
        op.side,
        tool,
        stock_to_leave_mm,
        outline.region,
        (outline.contour, outline.shape),
        &found,
        shapes,
        tolerance_mm,
    )?;
    paired(
        outline.centres.iter().map(Contour::polyline),
        found,
        Contour::polyline,
        stock_to_leave_mm,
        tool.diameter_mm,
    )
    .ok_or_else(narrow)
}

/// The stock paths of one open path `path` cut Left or Right (#311):
/// `path` offset by the radius plus `stock_to_leave_mm` to the side of
/// `left_mm` (positive to the left, the last pass's offset) with
/// [`offset_open`], one for each of the last pass's pieces `centres`, in
/// their order. Each ends square on the normals through the path's end
/// vertices, as the last pass's do, so the earlier passes stop where the
/// last pass stops: neither cuts past an end, and the last pass takes the
/// stock to leave off right up to it. The narrowness rule is [`twins`]'s: where
/// `path` fits the bit but not the bit plus the stock to leave (an arc, a U or
/// a hairpin on the cut side), the offset loses or gains pieces; and the
/// last pass takes off what [`cuts_only_corners`] allows, a departure
/// that reaches an end of the path counting as no corner. Either is
/// [`CamError::ShapeNarrowerThanStockToLeave`]. An end segment with room
/// for the bit but not for the bit plus the stock to leave leaves no stock
/// path ending square there: [`CamError::EndSegmentHasNoRoom`] with the
/// stock to leave (#342).
pub(super) fn open_twins(
    op: &ProfileOp,
    tool: &Tool,
    (shape, path): (&ShapeRef, &Polyline),
    centres: &[Polyline],
    left_mm: f64,
    stock_to_leave_mm: f64,
) -> Result<Vec<Polyline>, CamError> {
    let reach_mm = tool.diameter_mm / 2.0 + stock_to_leave_mm;
    fn itself(p: &Polyline) -> &Polyline {
        p
    }
    let found = offset_open(path, reach_mm.copysign(left_mm));
    // #342: the stock paths end square on the end normals too, or the
    // passes before the last reach past an end.
    super::check_open_ends(
        op,
        tool,
        (shape, path),
        &found,
        reach_mm.copysign(left_mm),
        Some(stock_to_leave_mm),
    )?;
    paired(
        centres.iter(),
        found,
        itself,
        stock_to_leave_mm,
        tool.diameter_mm,
    )
    .ok_or_else(|| CamError::ShapeNarrowerThanStockToLeave {
        op: op.id.clone(),
        shape: shape.clone(),
        diameter_mm: tool.diameter_mm,
        stock_to_leave_mm,
    })
}

/// Each of the last pass's paths `centres` with a stock path of
/// `found`, in `centres`' order; `None` when the two are not one for one,
/// or the last pass on a path would take off more than
/// [`cuts_only_corners`] allows after the stock path paired with it.
/// `line` gives a stock path's polyline. The pairing is greedy, each
/// path in turn taking the nearest stock path not yet taken, so it
/// can pair a path with the wrong one; [`cuts_only_corners`] then finds
/// the last pass far from its stock path somewhere and the shape is
/// refused, unless that stock path runs beside it within the same
/// bounds, when it serves as well.
fn paired<'c, T>(
    centres: impl ExactSizeIterator<Item = &'c Polyline>,
    found: Vec<T>,
    line: impl Fn(&T) -> &Polyline,
    stock_to_leave_mm: f64,
    diameter_mm: f64,
) -> Option<Vec<T>> {
    if found.len() != centres.len() {
        return None;
    }
    let mut left: Vec<Option<T>> = found.into_iter().map(Some).collect();
    let mut twins = Vec::with_capacity(left.len());
    for centre in centres {
        let nearest = left
            .iter()
            .enumerate()
            .filter_map(|(k, t)| t.as_ref().map(|t| (k, distance_mm(centre, line(t)))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| k);
        let twin = nearest
            .and_then(|k| left.get_mut(k))
            .and_then(Option::take)?;
        // The last pass takes off at most how far its path runs from the
        // stock path's (its cutter reaches no farther past theirs).
        let step_mm = (diameter_mm / 16.0).min(0.25);
        if !cuts_only_corners(centre, line(&twin), stock_to_leave_mm, diameter_mm, step_mm) {
            return None;
        }
        twins.push(twin);
    }
    Some(twins)
}

/// #284: a stock path `twin` of `shape`, an outline of region
/// `region`, must keep the tool radius from every line of every other
/// region and, Outside, lie outside every other region's material, or its
/// passes would cut into that part (S9 holds them to the radius; only a
/// lap at the radius itself is D6's warning instead):
/// [`CamError::BandNarrowerThanStockToLeave`] naming both shapes, in drawing
/// order, and the gap between them. Inside, a stock path lies in its
/// own region, which no other region's material overlaps.
#[allow(
    clippy::too_many_arguments,
    reason = "every argument is one fact about the gap; a struct would only rename them"
)]
pub(super) fn check_neighbours(
    op: &ProfileOp,
    tool: &Tool,
    regions: &[Region],
    shapes: &[(ShapeRef, Contour)],
    (twin, shape, contour): (&Polyline, &ShapeRef, &Contour),
    region: usize,
    stock_to_leave_mm: f64,
) -> Result<(), CamError> {
    let radius_mm = tool.diameter_mm / 2.0;
    let drawn = |s: &ShapeRef| shapes.iter().position(|(x, _)| x == s);
    for (index, other_region) in regions.iter().enumerate() {
        if index == region {
            continue;
        }
        // #310 review: a path one radius or more past another part's line
        // is inside that part, which `within` does not see.
        let inside = op.side == Side::Outside
            && twin
                .vertices()
                .first()
                .is_some_and(|v| other_region.contains_point(v.point()));
        for (line, other) in region_shapes(other_region, shapes)? {
            if !inside && !within(twin, line.polyline(), radius_mm) {
                continue;
            }
            let (first, second) = if drawn(shape) <= drawn(other) {
                (shape, other)
            } else {
                (other, shape)
            };
            return Err(CamError::BandNarrowerThanStockToLeave {
                op: op.id.clone(),
                shape: first.clone(),
                other: Box::new(second.clone()),
                band_mm: distance_mm(contour.polyline(), line.polyline()),
                diameter_mm: tool.diameter_mm,
                stock_to_leave_mm,
                needed_mm: tool.diameter_mm + stock_to_leave_mm,
            });
        }
    }
    Ok(())
}

/// The most the last pass may take off anywhere, mm (#324): a third of
/// the tool's `diameter_mm`, the thickest skin [`check`] lets the
/// stock to leave itself be, so a corner's wedge is never thicker than a
/// straight wall's skin may be; or a square corner's `√2 · a`, plus
/// [`THICKNESS_SLACK_MM`], where that is more (the #310 rule, so nothing
/// it cut is refused now).
fn thickest_mm(diameter_mm: f64, stock_to_leave_mm: f64) -> f64 {
    (diameter_mm / 3.0).max(square_corner_mm(stock_to_leave_mm))
}

/// What the last pass takes off in a square corner, `√2 · a`, plus
/// [`THICKNESS_SLACK_MM`], mm: the #310 bound, within which no stretch is
/// looked at further.
fn square_corner_mm(stock_to_leave_mm: f64) -> f64 {
    std::f64::consts::SQRT_2 * stock_to_leave_mm + THICKNESS_SLACK_MM
}

/// How far a corner may turn back the other way, rad (#324): 1°, for the
/// sampling and flattening of curves. A stretch that turns back more goes
/// in and comes out again.
const CORNER_TURN_BACK_RAD: f64 = std::f64::consts::PI / 180.0;

/// How far a corner may turn, rad (#324): 179°, a U-turn less the
/// [`CORNER_TURN_BACK_RAD`] allowed for sampling. A stretch that turns as
/// far as a U-turn goes in and comes out again: a slot's end.
const CORNER_TURN_RAD: f64 = std::f64::consts::PI - CORNER_TURN_BACK_RAD;

/// One stretch of a part path the stock path stops short of, for
/// [`cuts_only_corners`].
struct Departure {
    /// The farthest it lies from the stock path, mm.
    thickest_mm: f64,
    /// How far it turns left and right, rad.
    left_rad: f64,
    right_rad: f64,
    /// Its direction of travel at the last sample.
    heading: Vec2,
}

impl Departure {
    /// A corner turns one way, less than a U-turn.
    fn is_corner(&self) -> bool {
        self.left_rad.min(self.right_rad) <= CORNER_TURN_BACK_RAD
            && self.left_rad.max(self.right_rad) < CORNER_TURN_RAD
    }
}

/// Whether the last pass on `path` may follow passes on `twin`, its
/// stock path at `stock_to_leave_mm`, with a tool of `diameter_mm` (#324),
/// `path` sampled at every vertex and at most `step_mm` apart along each
/// segment. The last pass takes off at most how far its path runs from
/// the stock path, and:
///
/// - nowhere more than [`thickest_mm`];
/// - where it takes off more than a square corner's `√2 · a` (plus
///   [`THICKNESS_SLACK_MM`]), only at a corner: each stretch of `path`
///   farther than `a` (plus the slack) from `twin` that reaches past that
///   must turn one way, by less than a U-turn ([`Departure::is_corner`]).
///   A corner's earlier passes cut both its walls and stop short of where
///   they meet, so the last pass takes only the wedge between. A stretch
///   that turns back, or turns as far as a U-turn, goes into a notch,
///   slot or inlet that the earlier passes bridge and skip, and the last
///   pass would cut it whole, as wide as the bit, at full depth. On an
///   open path (#311) a stretch that reaches either end is no corner.
fn cuts_only_corners(
    path: &Polyline,
    twin: &Polyline,
    stock_to_leave_mm: f64,
    diameter_mm: f64,
    step_mm: f64,
) -> bool {
    let gap = |p: Point| nearest_point(twin, p).map_or(f64::INFINITY, |n| n.gap_mm);
    let mut samples: Vec<(f64, Vec2)> = Vec::new();
    for segment in path.segments() {
        let length_mm = segment.length_mm();
        let mut along_mm = 0.0;
        loop {
            if let Some((p, heading)) = segment.point_at(along_mm) {
                samples.push((gap(p), heading));
            }
            if along_mm >= length_mm {
                break;
            }
            along_mm = (along_mm + step_mm.max(EPS_MM)).min(length_mm);
        }
    }
    let square_mm = square_corner_mm(stock_to_leave_mm);
    if samples
        .iter()
        .any(|(gap_mm, _)| *gap_mm > thickest_mm(diameter_mm, stock_to_leave_mm))
    {
        return false;
    }
    if samples.iter().all(|(gap_mm, _)| *gap_mm <= square_mm) {
        return true;
    }
    let away = |gap_mm: f64| gap_mm > stock_to_leave_mm + THICKNESS_SLACK_MM;
    let n = samples.len();
    // Start at a sample beside the stock path, so no stretch wraps the
    // scan; a path nowhere beside it is one long stretch, no corner. An
    // open path (#311) is scanned from its start to its end, and a
    // stretch that reaches either end is no corner: the stock path
    // stops short of the end, which the last pass would cut whole.
    let closed = path.is_closed();
    // The samples in scan order: after the one beside the stock path and
    // round to it, or from the start to the end.
    let scan: Vec<(f64, Vec2)> = if closed {
        let Some(beside) = samples.iter().position(|(gap_mm, _)| !away(*gap_mm)) else {
            return false;
        };
        samples
            .iter()
            .cycle()
            .skip(beside + 1)
            .take(n)
            .copied()
            .collect()
    } else {
        samples.clone()
    };
    if !closed {
        // The stretches at the ends: no corners, so no thicker than a
        // square corner's.
        let mut at_ends = samples
            .iter()
            .take_while(|(gap_mm, _)| away(*gap_mm))
            .chain(samples.iter().rev().take_while(|(gap_mm, _)| away(*gap_mm)));
        if at_ends.any(|(gap_mm, _)| *gap_mm > square_mm) {
            return false;
        }
    }
    let mut stretch: Option<Departure> = None;
    for (gap_mm, heading) in scan {
        if away(gap_mm) {
            let d = stretch.get_or_insert(Departure {
                thickest_mm: 0.0,
                left_rad: 0.0,
                right_rad: 0.0,
                heading,
            });
            let turn_rad = d.heading.cross(heading).atan2(d.heading.dot(heading));
            if turn_rad > 0.0 {
                d.left_rad += turn_rad;
            } else {
                d.right_rad -= turn_rad;
            }
            d.heading = heading;
            d.thickest_mm = d.thickest_mm.max(gap_mm);
        } else if let Some(d) = stretch.take()
            && d.thickest_mm > square_mm
            && !d.is_corner()
        {
            return false;
        }
    }
    true
}

/// #335: how the last pass's feed is lowered round an inside arc. The
/// tool centre runs an arc of `ρ` round a wall of `ρ + r`, so the cutting
/// edge at the wall moves `(ρ + r) / ρ` times as fast as the centre, and
/// in a small hole the last pass, which should take a thin skin, takes
/// several times what a straight wall's takes in a minute. At
/// `feed · ρ / (ρ + r)` the edge moves at the feed, as on a straight
/// wall, and removes `feed · (a − a² / 2(ρ + r))` mm² per minute per mm
/// of depth, less than a straight wall's `feed · a`.
#[derive(Debug, Clone, Copy)]
pub(super) struct EdgeFeed {
    /// The wall is on the right of travel: climb (the part on the right,
    /// #287), unless the last pass is reversed.
    pub wall_on_right: bool,
    /// The tool's radius, mm.
    pub radius_mm: f64,
    pub stock_to_leave_mm: f64,
    /// The tool's cutting feed, mm/min.
    pub feed_mm_min: f64,
}

impl EdgeFeed {
    /// The least the feed is scaled by: `a / (a + r)`, the edge's in the
    /// smallest hole the last pass cuts (`D + 2a` across, its tool centre
    /// on a circle of `a`). The safety pass's S3 accepts no lower level
    /// feed, so the generator cannot invent one.
    pub(super) fn floor_fraction(&self) -> f64 {
        self.stock_to_leave_mm / (self.stock_to_leave_mm + self.radius_mm)
    }

    /// Lowers the feed of every level arc of `cuts` (cut from a point at
    /// `start_z_mm`) that turns round the wall at the cutting feed to
    /// `feed · ρ / (ρ + r)`, `ρ` its radius, and no lower than
    /// [`EdgeFeed::floor_fraction`]. Arcs round the part's outside corners,
    /// where the edge moves slower than the centre, straight cuts, and the
    /// ramps and lifts over tabs keep their feeds; a level arc over a
    /// tab's top is lowered too, since it still cuts the stock to leave above
    /// the tab. Returns the tightest radius held at the
    /// floor, under the stock to leave, whose edge moves faster than the feed.
    pub(super) fn apply(&self, cuts: &mut [Move], start_z_mm: f64) -> Option<f64> {
        let mut z_mm = start_z_mm;
        let mut tightest_mm: Option<f64> = None;
        for mv in cuts.iter_mut() {
            let level = (mv.to.z - z_mm).abs() <= EPS_MM;
            z_mm = mv.to.z;
            let (centre, ccw) = match mv.kind {
                MoveKind::ArcCcw { centre } => (centre, true),
                MoveKind::ArcCw { centre } => (centre, false),
                _ => continue,
            };
            // Round the wall: the centre on the left of travel with the
            // wall on the right, or the other way about.
            if !level || ccw != self.wall_on_right {
                continue;
            }
            let Some(feed_mm_min) = mv
                .feed_mm_min
                .filter(|f| (f - self.feed_mm_min).abs() <= EPS_MM)
            else {
                continue;
            };
            let rho_mm = mv.to.xy().distance_to(centre);
            let scale_fraction = rho_mm / (rho_mm + self.radius_mm);
            if scale_fraction < self.floor_fraction() - EPS_MM {
                tightest_mm = Some(tightest_mm.map_or(rho_mm, |t_mm: f64| t_mm.min(rho_mm)));
            }
            mv.feed_mm_min = Some(feed_mm_min * scale_fraction.max(self.floor_fraction()));
        }
        tightest_mm
    }
}

/// #350: the most a vertex of a run of straight cuts may turn, degrees,
/// and still count toward the run's bend. A curve flattened to a
/// tolerance `s` turns `√(8s / R)` per vertex on a radius `R`: this much
/// only under 0.3 mm at the default 0.01 mm, or 2.9 mm at 0.1 mm, so
/// every flattened curve's vertices count. A rectangle's, hexagon's or
/// octagon's corners turn more and are left to #324.
pub(super) const FLATTENED_TURN_MAX_DEG: f64 = 30.0;

/// #350: the edge speed, in multiples of the feed, above which a bend of
/// straight cuts warns `last_pass_flattened_curve`. Above 1.5 the tool
/// centre's radius is under `2r`: the path turns more than a radian
/// within one bit diameter, which takes at least two counted vertices,
/// so a lone kink never warns.
pub(super) const FLATTENED_EDGE_RATIO_MAX: f64 = 1.5;

/// #350: the tightest inside bend of a run of straight cuts, which
/// [`EdgeFeed::apply`] does not slow down for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FlattenedBend {
    /// The estimated radius of the tool centre's path there, mm.
    pub radius_mm: f64,
    /// A vertex in the middle of the bend.
    pub at: Point,
    /// About how many times the feed the cutting edge moves at there,
    /// `(ρ + r) / ρ`.
    pub edge_ratio: f64,
}

impl EdgeFeed {
    /// #350: the tightest inside bend along the runs of level straight
    /// cuts of `cuts` (cut from `start`) at the cutting feed, where the
    /// cutting edge moves more than [`FLATTENED_EDGE_RATIO_MAX`] times the
    /// feed; `None` if there is none. A bend's radius is estimated from
    /// how much the path turns per length over a window about one bit
    /// diameter long: from the middle of its first segment to the middle
    /// of its last, the fewest segments reaching a diameter (a shorter
    /// run counts as a diameter long). Only vertices turning less than
    /// [`FLATTENED_TURN_MAX_DEG`] count, round the wall positive and away
    /// from it negative, so a sharp corner adds nothing and an S-bend
    /// cancels.
    pub(super) fn flattened_bend(&self, cuts: &[Move], start: Point3) -> Option<FlattenedBend> {
        let mut tightest: Option<FlattenedBend> = None;
        let mut run: Vec<Point> = vec![start.xy()];
        let mut z_mm = start.z;
        for mv in cuts {
            let straight = matches!(mv.kind, MoveKind::Linear)
                && (mv.to.z - z_mm).abs() <= EPS_MM
                && mv
                    .feed_mm_min
                    .is_some_and(|f| (f - self.feed_mm_min).abs() <= EPS_MM);
            if !straight {
                self.tightest_in(&run, &mut tightest);
                run.clear();
            }
            if run
                .last()
                .is_none_or(|p| p.distance_to(mv.to.xy()) > EPS_MM)
            {
                run.push(mv.to.xy());
            }
            z_mm = mv.to.z;
        }
        self.tightest_in(&run, &mut tightest);
        tightest
    }

    /// [`EdgeFeed::flattened_bend`] over one run of straight cuts through
    /// `points`, keeping the tightest bend in `tightest`.
    fn tightest_in(&self, points: &[Point], tightest: &mut Option<FlattenedBend>) {
        let toward = if self.wall_on_right { 1.0 } else { -1.0 };
        let max_turn_rad = FLATTENED_TURN_MAX_DEG.to_radians();
        // Each segment's length and the counted turn at its far end, into
        // the next segment (none after the last).
        let turns_rad = points.windows(3).map(|w| match w {
            [a, b, c] => {
                let (u, v) = (*b - *a, *c - *b);
                let turn = (u.x * v.y - u.y * v.x).atan2(u.x * v.x + u.y * v.y);
                if turn.abs() < max_turn_rad {
                    toward * turn
                } else {
                    0.0
                }
            }
            _ => 0.0,
        });
        let segments: Vec<(f64, f64)> = points
            .windows(2)
            .map(|w| match w {
                [a, b] => a.distance_to(*b),
                _ => 0.0,
            })
            .zip(turns_rad.chain(std::iter::once(0.0)))
            .collect();
        let diameter_mm = 2.0 * self.radius_mm;
        for (j, &(first_mm, first_turn_rad)) in segments.iter().enumerate() {
            // The window from segment `j` to segment `k`: its length from
            // the middle of `j` to the middle of `k`, and the counted turn
            // of the vertices between.
            let mut inner_mm = 0.0;
            let mut turned_rad = first_turn_rad;
            let mut window = None;
            for (k, &(length_mm, turn_rad)) in segments.iter().enumerate().skip(j + 1) {
                let span_mm = (first_mm + length_mm) / 2.0 + inner_mm;
                window = Some((k, span_mm, turned_rad));
                if span_mm >= diameter_mm {
                    break;
                }
                inner_mm += length_mm;
                turned_rad += turn_rad;
            }
            let Some((k, span_mm, turned_rad)) = window else {
                continue;
            };
            if turned_rad <= EPS_MM {
                continue;
            }
            let rho_mm = span_mm.max(diameter_mm) / turned_rad;
            let edge_ratio = (rho_mm + self.radius_mm) / rho_mm;
            if edge_ratio > FLATTENED_EDGE_RATIO_MAX
                && tightest.is_none_or(|t| edge_ratio > t.edge_ratio)
                && let Some(&at) = points.get((j + k).div_ceil(2))
            {
                *tightest = Some(FlattenedBend {
                    radius_mm: rho_mm,
                    at,
                    edge_ratio,
                });
            }
        }
    }
}

/// How far, mm, the last pass may step from its stock path's kerf
/// onto its own path (#339): the most it may take off anywhere
/// ([`thickest_mm`]), which [`cuts_only_corners`] holds every point of its
/// path to from the stock path, and the slack of that sampling.
pub(super) fn step_reach_mm(diameter_mm: f64, stock_to_leave_mm: f64) -> f64 {
    thickest_mm(diameter_mm, stock_to_leave_mm) + THICKNESS_SLACK_MM
}

/// #339: the last pass's block `own`, entered from its stock to leave twin's
/// kerf instead of straight down at its own start, where the stock to leave
/// stands uncut to the stock top. `twin` is the block one more pass of the
/// twin would be at the last pass's depth: its descent, by the operation's
/// entry, goes one step-down into the floor the passes before cut.
///
/// The last pass's descent is that descent, then the twin's cut from where
/// it ends to the point of it nearest where `own` starts (its lap's start,
/// or its lead's staging point), of the points no higher than the height
/// `own` starts at (a tab's, #337) if one is in reach, else of all; then,
/// if lower, straight up to that height there; then one straight step at
/// the feed across the stock to leave to `own`'s start, which `rules` keep in
/// the waste and run above the tab material the last pass leaves (#339
/// review); then, if the step ran higher (over a tab, or one the twin
/// rises over and `own` starts on the slope of), on to where `own` starts,
/// no lower than its lap cuts there: along the lap at the step's height to
/// where its slope is as high, and back down the slope (#348,
/// [`onto_slope`]), not straight down through the stock to leave strip. That
/// point is at most `reach_mm` away, or the step would cut more than the
/// last pass may take off. When `own_led` and its staging point is
/// farther, the lead-in arc is left off and the step goes to the lap's
/// start: the second value is true. [`StepRefused`] when no step reaches,
/// or one would leave the waste.
pub(super) fn enter_from_twin(
    twin: &CutBlock,
    own: CutBlock,
    own_led: bool,
    reach_mm: f64,
    rates: LapRates,
    rules: &StepRules<'_>,
) -> Result<(CutBlock, bool), StepRefused> {
    let refused = match entered(twin, &own, reach_mm, rates, rules) {
        Ok(block) => return Ok((block, false)),
        Err(refused) => refused,
    };
    if !own_led || own.cuts.is_empty() {
        return Err(refused);
    }
    let mut plain = own;
    let arc = plain.cuts.remove(0);
    plain.entry = arc.to.xy();
    entered(twin, &plain, reach_mm, rates, rules).map(|block| (block, true))
}

/// What holds the last pass's step across the stock to leave (#339 review):
/// what the cutter sweeps along it, never the entries' tab keep-outs.
pub(super) struct StepRules<'a> {
    /// The straight step from the first point to the second cuts no part:
    /// it comes no nearer a line than the bit's radius, or than its ends.
    pub fits: &'a dyn Fn(Point, Point) -> bool,
    /// The lowest Z, mm, the step from the first point to the second may
    /// run at and cut none of the tab material the last pass leaves
    /// standing ([`tab_clear_z_mm`]).
    pub clear_z_mm: &'a dyn Fn(Point, Point) -> f64,
}

/// Why the last pass cannot step across the stock to leave.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum StepRefused {
    /// No point of the earlier passes' cut is within reach of its start.
    NoReach,
    /// The step would cut into a part: a defect, as an entry that did
    /// would be.
    OffWaste {
        /// Where the step starts.
        from: Point3,
        /// Where it ends.
        to: Point3,
    },
}

/// [`enter_from_twin`] onto `own` as it is.
fn entered(
    twin: &CutBlock,
    own: &CutBlock,
    reach_mm: f64,
    rates: LapRates,
    rules: &StepRules<'_>,
) -> Result<CutBlock, StepRefused> {
    let start_z_mm = own.descent.last().map_or(own.z_mm, |m| m.to.z);
    let target = own.entry;
    let mut moves = twin.descent.clone();
    if moves.is_empty() {
        // The twin's plunge, which the sequencer would cut for it.
        moves.push(Move::linear(
            Point3::new(twin.entry.x, twin.entry.y, twin.z_mm),
            rates.plunge_mm_min,
        ));
    }
    let descended = moves.len();
    moves.extend(twin.cuts.iter().copied());
    // The points nearest `target` of the descent's end and the level cuts
    // after it, (gap, move, point): of those no higher than `own` starts,
    // and of all.
    let mut low: Option<(f64, usize, Point3)> = None;
    let mut any: Option<(f64, usize, Point3)> = None;
    let mut at = Point3::new(
        twin.descent_from.x,
        twin.descent_from.y,
        twin.descent_from_z_mm,
    );
    for (k, mv) in moves.iter().enumerate() {
        let from = at;
        at = mv.to;
        let candidate = match (k + 1).cmp(&descended) {
            std::cmp::Ordering::Less => None,
            std::cmp::Ordering::Equal => Some(mv.to),
            std::cmp::Ordering::Greater => ((from.z - mv.to.z).abs() <= EPS_MM)
                .then(|| nearest_on_move(from, mv, target))
                .flatten(),
        };
        if let Some(q) = candidate {
            let gap_mm = q.xy().distance_to(target);
            let keep = |best: &mut Option<(f64, usize, Point3)>| {
                if best.is_none_or(|(b, _, _)| gap_mm < b - EPS_MM) {
                    *best = Some((gap_mm, k, q));
                }
            };
            keep(&mut any);
            if q.z <= start_z_mm + EPS_MM {
                keep(&mut low);
            }
        }
    }
    // A raised point of the twin's cut (over a tab), when no lower one is
    // in reach: the step runs at its height, and the tool comes down at
    // `own`'s start to where its lap starts there, a smooth tab's slope:
    // no lower than the lap cuts there, so into no tab.
    let (gap_mm, k, q) = low
        .filter(|(gap_mm, _, _)| *gap_mm <= reach_mm)
        .or(any)
        .ok_or(StepRefused::NoReach)?;
    if gap_mm > reach_mm {
        return Err(StepRefused::NoReach);
    }
    let mut descent: Vec<Move> = moves.into_iter().take(k + 1).collect();
    if k + 1 > descended
        && let Some(last) = descent.last_mut()
    {
        // The twin's cut, stopped at the point: an arc keeps its centre.
        last.to = q;
    }
    // #339 review: over a tab the last pass leaves, the step runs above it.
    let step_z_mm = q.z.max(start_z_mm).max((rules.clear_z_mm)(q.xy(), target));
    if q.z < step_z_mm - EPS_MM {
        descent.push(Move::linear(
            Point3::new(q.x, q.y, step_z_mm),
            rates.plunge_mm_min,
        ));
    }
    if gap_mm > EPS_MM {
        if !(rules.fits)(q.xy(), target) {
            return Err(StepRefused::OffWaste {
                from: Point3::new(q.x, q.y, step_z_mm),
                to: Point3::new(target.x, target.y, step_z_mm),
            });
        }
        descent.push(Move::linear(
            Point3::new(target.x, target.y, step_z_mm),
            rates.feed_mm_min,
        ));
    }
    if step_z_mm > start_z_mm + EPS_MM {
        // #348: not straight down through the stock to leave strip, which
        // stands to the step's height, but along the lap: level to where
        // its slope is as high, and down the slope back to its start.
        let closed = own
            .cuts
            .last()
            .is_some_and(|m| m.to.xy().distance_to(target) <= EPS_MM);
        match onto_slope(&own.cuts, target, (start_z_mm, step_z_mm), closed, rates) {
            Some(moves) => descent.extend(moves),
            // Never with one tab height: the lap's slope rises to the
            // tab top, and the step runs no higher.
            None => descent.push(Move::linear(
                Point3::new(target.x, target.y, start_z_mm),
                rates.plunge_mm_min,
            )),
        }
    }
    Ok(CutBlock {
        descent_from: twin.descent_from,
        descent_from_z_mm: twin.descent_from_z_mm,
        descent,
        ..own.clone()
    })
}

/// The point of the level cutting move `mv`, from `from`, nearest `p`, at
/// the move's Z.
fn nearest_on_move(from: Point3, mv: &Move, p: Point) -> Option<Point3> {
    let (a, b) = (from.xy(), mv.to.xy());
    let bulge = match mv.kind {
        MoveKind::ArcCw { centre } | MoveKind::ArcCcw { centre } => {
            let ccw = matches!(mv.kind, MoveKind::ArcCcw { .. });
            (Arc::from_ends(a, b, centre, ccw).sweep_rad / 4.0).tan()
        }
        MoveKind::Linear => 0.0,
        _ => return None,
    };
    if a.distance_to(b) <= EPS_MM {
        return Some(from);
    }
    let segment = Polyline::new(
        vec![Vertex::new(a.x, a.y, bulge), Vertex::line(b.x, b.y)],
        false,
    );
    nearest_point(&segment, p).map(|near| Point3::new(near.point.x, near.point.y, mv.to.z))
}

/// `path`, closed, run the other way from the same start: its last pass
/// reversed (#284).
pub(super) fn reversed_from_start(path: &Polyline) -> Polyline {
    let reversed = path.reversed();
    let mut vertices: Vec<Vertex> = reversed.vertices().to_vec();
    // `reversed` starts at the last vertex; the first is now its last.
    if let Some(first) = vertices.pop() {
        vertices.insert(0, first);
    }
    Polyline::new(vertices, true)
}

/// `layout`, the tabs of the closed `path`, carried onto `back`, the same
/// path run the other way ([`reversed_from_start`]), so they stay where
/// they are ([`PathTabs::carried`]): a distance along `path` lands where
/// `back` passes its point. A layout is carried only between paths with
/// a length, on which every distance has a point and that point a
/// nearest one on `back`: [`CamError::Internal`] otherwise, where the tab
/// would be carried to the path's start.
pub(super) fn carry_reversed(
    path: &Polyline,
    layout: &PathTabs,
    back: &Polyline,
) -> Result<PathTabs, CamError> {
    let along = |distance_mm: f64| {
        path.point_at(distance_mm)
            .and_then(|(p, _)| nearest_point(back, p))
            .map(|n| n.along_mm)
            .ok_or_else(|| {
                CamError::internal("a tab's end has no point on its path run the other way")
            })
    };
    layout.carried(back.length_mm(), along, true, 0.0)
}

/// One sample of the last pass for [`twin_tabs`]: its cutter centre,
/// its Z, and the top and shape of the tab it rises over there.
type LastCut = (Point, f64, Option<(f64, TabShape)>);

/// One sample of a stock path for [`twin_tabs`]: its distance
/// along the path and, where a tab is in reach, the height it must keep
/// above, the top of that tab, and whether every tab in reach is smooth.
type Need = (f64, Option<(f64, f64, bool)>);

/// The sampling step of [`twin_tabs`], mm: a twelfth of the tool radius,
/// at least 0.02 and at most 0.25.
fn tab_step_mm(radius_mm: f64) -> f64 {
    (radius_mm / 12.0).clamp(0.02, 0.25)
}

/// Points of `path` every `step_mm` along it from its start (and its
/// end), with their distance along it, walking only segments longer
/// than [`EPS_MM`], as [`Polyline::point_at`] does.
fn path_samples(path: &Polyline, step_mm: f64) -> Vec<(f64, Point)> {
    let mut out = Vec::new();
    let mut walked_mm = 0.0;
    let mut next_mm = 0.0;
    for segment in path.segments() {
        let length_mm = segment.length_mm();
        if length_mm <= EPS_MM {
            continue;
        }
        while next_mm <= walked_mm + length_mm {
            if let Some((p, _)) = segment.point_at(next_mm - walked_mm) {
                out.push((next_mm, p));
            }
            next_mm += step_mm;
        }
        walked_mm += length_mm;
    }
    out
}

/// Points bucketed by a square cell, for finding the points near one.
struct Buckets<T> {
    cell_mm: f64,
    cells: BTreeMap<(i64, i64), Vec<(Point, T)>>,
}

impl<T: Copy> Buckets<T> {
    fn new(cell_mm: f64, points: impl IntoIterator<Item = (Point, T)>) -> Self {
        let mut buckets = Self {
            cell_mm,
            cells: BTreeMap::new(),
        };
        for (p, value) in points {
            let key = buckets.key(p);
            buckets.cells.entry(key).or_default().push((p, value));
        }
        buckets
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "cell indices of coordinates within MAX_COORDINATE_MM"
    )]
    fn key(&self, p: Point) -> (i64, i64) {
        (
            (p.x / self.cell_mm).floor() as i64,
            (p.y / self.cell_mm).floor() as i64,
        )
    }

    /// The values of the points closer than `reach_mm`, at most the cell
    /// size, to `p`.
    fn near(&self, p: Point, reach_mm: f64) -> impl Iterator<Item = T> + '_ {
        let (i, j) = self.key(p);
        (-1..=1)
            .flat_map(move |di| (-1..=1).map(move |dj| (i + di, j + dj)))
            .filter_map(|key| self.cells.get(&key))
            .flatten()
            .filter(move |(q, _)| q.distance_to(p) < reach_mm)
            .map(|(_, value)| *value)
    }
}

/// The tabs of a stock path `twin` (#310 review, replacing design A8
/// step 3's widening by `a`), from the tabs the last pass leaves on its
/// path `path` (`layout`, its floor at `floor_z_mm`), cut with a tool of
/// `radius_mm`.
///
/// A tab is the stock the last pass leaves standing above its floor: a
/// point within the radius of the path stands as high as the lowest the
/// last pass cuts within the radius of it. Each point of `twin` is raised
/// to at least the highest such point within the radius of it, so no
/// pass before the last cuts any of it, however the two paths turn: at a
/// sharp corner the stock path runs past the corner beside the far
/// edge's tabs, which an arc length along it does not see. The heights are
/// sampled every [`tab_step_mm`], the stock on a lattice of that step
/// and, all round each raised cut, just inside its reach (#311: where the
/// last pass rises onto a tab, the tab's foot at the far side of its kerf
/// is a cusp thinner than the lattice, which the stock pass reaches
/// first); the cutter is taken that much wider and each raised stretch
/// that much longer at both ends, so the lattice and sampling never let a
/// cut through. On an open path (#311) the stretches stop at its ends. A
/// stretch is rect if any tab it carries is, else smooth, its
/// ramps no longer than keeps it at or above every height sampled under
/// them. Each earlier pass at `z` cuts a smooth stretch's fraction `f` of
/// the way from `z` up to its top; the heights are the last pass's, at
/// its floor, which is lower, so the same fraction is at least as high
/// there.
pub(super) fn twin_tabs(
    path: &Polyline,
    layout: &PathTabs,
    twin: &Polyline,
    radius_mm: f64,
    floor_z_mm: f64,
) -> PathTabs {
    let twin_mm = twin.length_mm();
    let closed = twin.is_closed();
    let none = || PathTabs::from_spans(twin_mm, layout.tab_count(), &[], closed);
    if layout.is_untabbed() || twin_mm <= EPS_MM || path.length_mm() <= EPS_MM {
        return none();
    }
    let step_mm = tab_step_mm(radius_mm);
    let raised = |z_mm: f64| z_mm > floor_z_mm + EPS_MM;
    // The last pass: its cutter centre every half step, with its Z and
    // the top and shape of the tab it rises over.
    let last: Vec<LastCut> = path_samples(path, step_mm / 2.0)
        .into_iter()
        .map(|(d, p)| (p, layout.z_at_mm(d, floor_z_mm), layout.span_at(d)))
        .collect();
    let cuts = Buckets::new(radius_mm, last.iter().map(|&(p, z, _)| (p, z)));
    // The tabs: lattice points within the radius of a raised cut, at the
    // height the last pass leaves them, with the top and shape of the
    // tab whose cut stands over them.
    let mut lattice: BTreeMap<(i64, i64), (f64, TabShape)> = BTreeMap::new();
    let reach = lattice_reach(radius_mm, step_mm);
    for &(p, z, span) in &last {
        let Some(span) = span.filter(|_| raised(z)) else {
            continue;
        };
        let (ci, cj) = lattice_index(p, step_mm);
        for di in -reach..=reach {
            for dj in -reach..=reach {
                lattice
                    .entry((ci + di, cj + dj))
                    .and_modify(|(top, shape)| {
                        *top = top.max(span.0);
                        if span.1 == TabShape::Rect {
                            *shape = TabShape::Rect;
                        }
                    })
                    .or_insert(span);
            }
        }
    }
    let mut material: Vec<(Point, (f64, f64, TabShape))> = lattice
        .into_iter()
        .filter_map(|((i, j), (top, shape))| {
            let p = lattice_point(i, j, step_mm);
            let height = cuts.near(p, radius_mm).reduce(f64::min)?;
            raised(height).then_some((p, (height, top, shape)))
        })
        .collect();
    // #311: the tabs' edges too, all round each raised cut just inside
    // its reach. Where the last pass rises onto a tab, the tab's foot at
    // the far side of its kerf is a cusp thinner than the lattice, between
    // the circles of reach of the last cut below and the first above, and
    // the stock pass `a` nearer that side reaches it first.
    let ring = ring_offsets(radius_mm - RING_INSET_MM, step_mm);
    for &(c, z, span) in &last {
        let Some((top, shape)) = span.filter(|_| raised(z)) else {
            continue;
        };
        for &u in &ring {
            let p = c + u;
            if let Some(height) = cuts.near(p, radius_mm).reduce(f64::min)
                && raised(height)
            {
                material.push((p, (height, top, shape)));
            }
        }
    }
    if material.is_empty() {
        return none();
    }
    let stock = Buckets::new(radius_mm + step_mm, material);
    // Each point of the stock path: the height it must keep above,
    // the tab top and whether every tab under it is smooth.
    let need: Vec<Need> = path_samples(twin, step_mm / 2.0)
        .into_iter()
        .map(|(d, q)| {
            let under = stock.near(q, radius_mm + step_mm).fold(
                None,
                |acc: Option<(f64, f64, bool)>, (height, top, shape)| {
                    let smooth = shape == TabShape::Smooth;
                    Some(match acc {
                        None => (height, top, smooth),
                        Some((h, t, s)) => (h.max(height), t.max(top), s && smooth),
                    })
                },
            );
            (d, under)
        })
        .collect();
    let spans = raised_runs(&need, twin_mm, step_mm, floor_z_mm, closed);
    PathTabs::from_spans(twin_mm, layout.tab_count(), &spans, closed)
}

/// The lowest Z, mm, the last pass's straight step from `from` to `to`
/// may run at and cut none of the tab material its lap leaves standing
/// (#339 review): `floor_z_mm`, the lap's own Z, where no tab is in reach.
/// The material is [`twin_tabs`]': a point within `radius_mm` of the lap
/// on `path` (its tabs `layout`) stands as high as the lowest the lap cuts
/// within the radius of it. Every lattice point of [`tab_step_mm`] within
/// the radius of the step, plus a step for the lattice, is looked at, and
/// the highest that stands above the floor is the answer.
pub(super) fn tab_clear_z_mm(
    path: &Polyline,
    layout: &PathTabs,
    floor_z_mm: f64,
    radius_mm: f64,
    (from, to): (Point, Point),
) -> f64 {
    if layout.is_untabbed() || path.length_mm() <= EPS_MM {
        return floor_z_mm;
    }
    let step_mm = tab_step_mm(radius_mm);
    let reach_mm = radius_mm + step_mm;
    let segment = Polyline::new(
        vec![Vertex::line(from.x, from.y), Vertex::line(to.x, to.y)],
        false,
    );
    let gap = |p: Point| {
        if from.distance_to(to) <= EPS_MM {
            p.distance_to(from)
        } else {
            nearest_point(&segment, p).map_or(f64::INFINITY, |n| n.gap_mm)
        }
    };
    // The lap near the step, every half lattice step, at its Z there.
    let lap: Vec<(Point, f64)> = path_samples(path, step_mm / 2.0)
        .into_iter()
        .filter(|(_, p)| gap(*p) < reach_mm + radius_mm)
        .map(|(d, p)| (p, layout.z_at_mm(d, floor_z_mm)))
        .collect();
    if lap.iter().all(|(_, z)| *z <= floor_z_mm + EPS_MM) {
        return floor_z_mm;
    }
    let cuts = Buckets::new(radius_mm, lap);
    let (lo, hi) = (
        Point::new(from.x.min(to.x) - reach_mm, from.y.min(to.y) - reach_mm),
        Point::new(from.x.max(to.x) + reach_mm, from.y.max(to.y) + reach_mm),
    );
    let (i0, j0) = lattice_index(lo, step_mm);
    let (i1, j1) = lattice_index(hi, step_mm);
    let mut clear_z_mm = floor_z_mm;
    for i in i0..=i1 {
        for j in j0..=j1 {
            let p = lattice_point(i, j, step_mm);
            if gap(p) >= reach_mm {
                continue;
            }
            if let Some(height) = cuts.near(p, radius_mm).reduce(f64::min) {
                clear_z_mm = clear_z_mm.max(height);
            }
        }
    }
    clear_z_mm
}

/// How far inside a raised cut's reach [`twin_tabs`] looks for a tab's
/// edge, mm: less than a sample's spacing squared over the diameter, so
/// the edge beside the first cut above a rise lies beyond the reach of the
/// last cut below it.
const RING_INSET_MM: f64 = 1e-4;

/// Offsets `radius_mm` long all round, at most `step_mm` apart along the
/// circle, for [`twin_tabs`]' tab edges.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a count of steps round a circle of a tool's radius"
)]
fn ring_offsets(radius_mm: f64, step_mm: f64) -> Vec<Vec2> {
    let n = (std::f64::consts::TAU * radius_mm / step_mm)
        .ceil()
        .max(8.0) as usize;
    (0..n)
        .map(|k| {
            let angle = std::f64::consts::TAU * k as f64 / n as f64;
            Vec2::new(angle.cos(), angle.sin()) * radius_mm
        })
        .collect()
}

/// How many lattice steps of `step_mm` reach past the radius.
#[allow(
    clippy::cast_possible_truncation,
    reason = "a radius over a step of at least 0.02 mm"
)]
fn lattice_reach(radius_mm: f64, step_mm: f64) -> i64 {
    (radius_mm / step_mm).ceil() as i64 + 1
}

/// The lattice point nearest `p`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "lattice indices of coordinates within MAX_COORDINATE_MM"
)]
fn lattice_index(p: Point, step_mm: f64) -> (i64, i64) {
    (
        (p.x / step_mm).round() as i64,
        (p.y / step_mm).round() as i64,
    )
}

/// The point of lattice index `(i, j)`.
#[allow(
    clippy::cast_precision_loss,
    reason = "lattice indices of coordinates within MAX_COORDINATE_MM"
)]
fn lattice_point(i: i64, j: i64, step_mm: f64) -> Point {
    Point::new(i as f64 * step_mm, j as f64 * step_mm)
}

/// The raised stretches of a stock path `length_mm` long, from the
/// heights `need` sampled along it every half `step_mm` ([`twin_tabs`]):
/// each run of samples that must keep above `floor_z_mm`, a step longer
/// at both ends, at the highest top under it, rect unless every tab under
/// it is smooth. On a `closed` path a run may go through its start; on
/// an open one (#311) runs stop at its ends.
fn raised_runs(
    need: &[Need],
    length_mm: f64,
    step_mm: f64,
    floor_z_mm: f64,
    closed: bool,
) -> Vec<RaisedSpan> {
    let up = |sample: &Need| sample.1.is_some_and(|(h, _, _)| h > floor_z_mm + EPS_MM);
    let n = need.len();
    // Start at a sample that stands clear, so no run wraps the scan; an
    // open path's scan runs from its start, and ends any run at its end.
    let first_clear = if closed {
        need.iter().position(|sample| !up(sample))
    } else {
        // The last sample, which a path with a clear sample has.
        need.iter().any(|sample| !up(sample)).then(|| n - 1)
    };
    let Some(first_clear) = first_clear else {
        let top = need
            .iter()
            .filter_map(|(_, n)| n.map(|(_, t, _)| t))
            .fold(floor_z_mm, f64::max);
        let smooth = need.iter().all(|(_, n)| n.is_none_or(|(_, _, s)| s));
        return vec![RaisedSpan {
            start_mm: 0.0,
            length_mm,
            top_z_mm: top,
            shape: if smooth {
                TabShape::Smooth
            } else {
                TabShape::Rect
            },
            ramp_in_mm: 0.0,
            ramp_out_mm: 0.0,
        }];
    };
    let mut spans = Vec::new();
    let mut run: Vec<Need> = Vec::new();
    // The samples after the clear one, round to it.
    let scan = need
        .iter()
        .enumerate()
        .cycle()
        .skip(first_clear + 1)
        .take(n);
    for (k, sample) in scan {
        if up(sample) {
            run.push(*sample);
            if closed || k + 1 < n {
                continue;
            }
        }
        // No raised sample since the last clear one: no stretch.
        if let (Some(first), Some(last)) = (run.first(), run.last()) {
            spans.push(raised_span(
                &run,
                (first.0, last.0),
                length_mm,
                step_mm,
                floor_z_mm,
                closed,
            ));
            run.clear();
        }
    }
    spans
}

/// The raised stretch over the samples `run`, in order along the path
/// (possibly through its start, when `closed`), the first and the last
/// `first` and `last` mm along it, for [`raised_runs`]. An open path's
/// stretch stops at its ends.
fn raised_span(
    run: &[Need],
    (first, last): (f64, f64),
    length_mm: f64,
    step_mm: f64,
    floor_z_mm: f64,
    closed: bool,
) -> RaisedSpan {
    // #311 review: a stretch an open path's end cuts short has no room for
    // its ramp there, so it holds the top right to that end.
    let at_start = !closed && first - step_mm <= EPS_MM;
    let at_end = !closed && last + step_mm >= length_mm - EPS_MM;
    let (start_mm, run_mm) = if closed {
        (
            first - step_mm,
            (last - first).rem_euclid(length_mm) + 2.0 * step_mm,
        )
    } else {
        let start_mm = (first - step_mm).max(0.0);
        (start_mm, (last + step_mm).min(length_mm) - start_mm)
    };
    let samples: Vec<(f64, f64)> = run
        .iter()
        .filter_map(|(d, n)| n.map(|(h, _, _)| (*d, h)))
        .collect();
    let top = run
        .iter()
        .filter_map(|(_, n)| n.map(|(_, t, _)| t))
        .fold(floor_z_mm, f64::max);
    let smooth = run.iter().all(|(_, n)| n.is_none_or(|(_, _, s)| s));
    if !smooth || top <= floor_z_mm + EPS_MM {
        return RaisedSpan {
            start_mm,
            length_mm: run_mm,
            top_z_mm: top,
            shape: TabShape::Rect,
            ramp_in_mm: 0.0,
            ramp_out_mm: 0.0,
        };
    }
    // The longest ramps that keep the stretch at or above every sample:
    // the fraction of the way up from the floor it must be at each.
    let mut ramp_in_mm = run_mm / 2.0;
    let mut ramp_out_mm = run_mm / 2.0;
    for (d, height) in samples {
        let fraction = ((height - floor_z_mm) / (top - floor_z_mm)).clamp(0.0, 1.0);
        if fraction <= 0.0 {
            continue;
        }
        let from_start_mm = (d - start_mm).rem_euclid(length_mm);
        let to_end_mm = run_mm - from_start_mm;
        ramp_in_mm = ramp_in_mm.min(from_start_mm / fraction);
        ramp_out_mm = ramp_out_mm.min(to_end_mm / fraction);
    }
    RaisedSpan {
        start_mm,
        length_mm: run_mm,
        top_z_mm: top,
        shape: TabShape::Smooth,
        ramp_in_mm: if at_start {
            0.0
        } else {
            ramp_in_mm.max(EPS_MM)
        },
        ramp_out_mm: if at_end { 0.0 } else { ramp_out_mm.max(EPS_MM) },
    }
}
