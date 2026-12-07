// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Alignment holes (two-sided functional spec, capability 159;
//! `docs/specs/phase-7/two-sided-design.md`, "Algorithms → Alignment
//! holes"): where pairs of holes go so that the same dowels hold the
//! stock in the same place on both sides, and the hint for a two-sided
//! project that has no such pair.
//!
//! A pair is a point and its image under [`dc_project::Turn`], the one
//! mirror (S30): nothing here writes where the flip line is. Turned
//! over, each hole of a pair lies where the other was, so the pair maps
//! to itself as a set and the dowels in the board under the stock fit
//! both ways up.

use dc_geometry::{Contour, Point, Rect, as_circle, nearest_point};
use dc_project::{Face, Flip, InstanceId, Operation, Project, Turn};

use crate::build::{Finding, Tier};
use crate::error::JobError;

/// The least clearance between an alignment hole's edge and the stock's
/// edge or an outline, mm; a hole wider than this keeps its own
/// diameter clear.
pub const HOLE_CLEARANCE_LEAST_MM: f64 = 6.0;

/// The lattice the holes are placed on, mm, counted from the stock's
/// bottom-left corner.
pub const HOLE_LATTICE_MM: f64 = 1.0;

/// Two rows of holes nearer than this many diameters are one row.
pub const HOLE_ROWS_APART: f64 = 4.0;

/// How near two circles' diameters, and a circle and another's mirror
/// image, must be to be a pair of alignment holes, mm.
pub const HOLE_PAIR_TOLERANCE_MM: f64 = 0.01;

/// The code of the hint [`alignment_hint`] raises.
pub const NO_ALIGNMENT_HOLES_CODE: &str = "no_alignment_holes";

/// Where alignment holes go in a project ([`alignment_holes`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Holes {
    /// The diameter asked for, mm.
    pub diameter_mm: f64,
    /// The pairs, in project space, mm: each a hole and its image under
    /// the project's turn. One pair or two; with two, the first is the
    /// nearer the stock's front (left to right) or its left (front to
    /// back).
    pub pairs: Vec<(Point, Point)>,
}

impl Holes {
    /// Every hole's centre, a pair after a pair.
    #[must_use]
    pub fn centres(&self) -> Vec<Point> {
        self.pairs.iter().flat_map(|(a, b)| [*a, *b]).collect()
    }
}

/// Where pairs of alignment holes of `diameter_mm` go in the two-sided
/// `project`. With `c` the clearance, the diameter or
/// [`HOLE_CLEARANCE_LEAST_MM`] if that is more:
///
/// 1. A hole is **free** when its edge is `c` or more inside the stock's
///    rectangle and `c` or more outside every closed outline, a model's
///    or a shape's, that is not construction geometry.
/// 2. A hole may be placed where it and its image under the turn are
///    both free.
/// 3. On a lattice of [`HOLE_LATTICE_MM`], the first and the last line
///    across the flip line that has such a place each take a pair: the
///    place farthest from the flip line, its hole's centre a diameter or
///    more from it. Lines nearer each other than [`HOLE_ROWS_APART`]
///    diameters give one pair.
///
/// The pairs are far apart along the flip line and far from it, which
/// holds the stock best against turning.
///
/// # Errors
///
/// [`JobError::Side`] for a project with one side, or a stock that
/// cannot be turned over; [`JobError::AlignmentHoleDiameter`] for a
/// diameter that is not a length above 0; and
/// [`JobError::NoRoomForAlignmentHoles`] when no pair fits.
pub fn alignment_holes(project: &Project, diameter_mm: f64) -> Result<Holes, JobError> {
    let turn = Turn::of(project)?;
    if !(diameter_mm.is_finite() && diameter_mm > 0.0) {
        return Err(JobError::AlignmentHoleDiameter { diameter_mm });
    }
    if diameter_mm > 0.0 {
        return Err(JobError::NoRoomForAlignmentHoles { diameter_mm });
    }
    let clear_mm = diameter_mm / 2.0 + diameter_mm.max(HOLE_CLEARANCE_LEAST_MM);
    let room = Room::of(project, clear_mm);
    let stock = &project.stock;
    // A hole and its image lie on one line across the flip line: lines
    // of constant Y when the stock is turned left to right, of constant
    // X when it is turned front to back.
    let (along_mm, across_mm) = match turn.flip() {
        Flip::LeftToRight => (stock.height_mm, stock.width_mm),
        Flip::FrontToBack => (stock.width_mm, stock.height_mm),
    };
    let at = |along: f64, across: f64| match turn.flip() {
        Flip::LeftToRight => Point::new(across, along),
        Flip::FrontToBack => Point::new(along, across),
    };
    // The pair on the line at `along`: from the stock's edge inward, the
    // first lattice point that is free with its image free. Nearer the
    // flip line than a diameter there is none.
    let pair_on = |along: f64| {
        (0..lattice_steps(across_mm))
            .map(|step| at(along, f64::from(step) * HOLE_LATTICE_MM))
            .map(|hole| (hole, turn.point(hole)))
            .take_while(|(hole, image)| hole.distance_to(*image) >= 2.0 * diameter_mm)
            .find(|(hole, image)| room.is_free(*hole) && room.is_free(*image))
    };
    let lines = lattice_steps(along_mm);
    let line = |step: u32| f64::from(step) * HOLE_LATTICE_MM;
    let Some((first, first_pair)) = (0..lines).find_map(|k| pair_on(line(k)).map(|p| (k, p)))
    else {
        return Err(JobError::NoRoomForAlignmentHoles { diameter_mm });
    };
    let mut pairs = vec![first_pair];
    let last = (first + 1..lines)
        .rev()
        .find_map(|k| pair_on(line(k)).map(|p| (k, p)));
    if let Some((last, last_pair)) = last
        && line(last) - line(first) >= HOLE_ROWS_APART * diameter_mm
    {
        pairs.push(last_pair);
    }
    Ok(Holes { diameter_mm, pairs })
}

/// How many points of the lattice a side of the stock `length_mm` long
/// has, its two ends among them.
fn lattice_steps(length_mm: f64) -> u32 {
    let steps = (length_mm / HOLE_LATTICE_MM).floor();
    if steps.is_finite() && steps >= 0.0 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a stock is at most the coordinate limit across, and not negative"
        )]
        let steps = steps.min(f64::from(u32::MAX - 1)) as u32;
        steps + 1
    } else {
        0
    }
}

/// Where a hole's centre may be: the stock less a margin, and outside
/// every kept outline by that margin.
struct Room {
    /// The clearance from a hole's centre, mm.
    clear_mm: f64,
    /// The stock's rectangle inset by the clearance; `None` when
    /// nothing is left of it.
    inside: Option<Rect>,
    /// Each closed outline that is not construction geometry, placed,
    /// with its box.
    kept: Vec<(Contour, Rect)>,
}

impl Room {
    fn of(project: &Project, clear_mm: f64) -> Self {
        let stock = &project.stock;
        let inside = Rect {
            min: Point::new(clear_mm, clear_mm),
            max: Point::new(stock.width_mm - clear_mm, stock.height_mm - clear_mm),
        };
        let mut kept = Vec::new();
        for instance in project.instances.iter().filter(|i| !i.construction) {
            let Some(definition) = project.definitions.get(&instance.definition) else {
                continue;
            };
            for profile in definition.profiles.iter().filter(|p| p.is_closed()) {
                // An outline that cannot be placed is validation's to
                // report, and nothing cuts it.
                let Ok(placed) = instance.transform.apply_polyline(profile) else {
                    continue;
                };
                let Some(bounds) = placed.bounds() else {
                    continue;
                };
                if let Ok(contour) = Contour::new(placed) {
                    kept.push((contour, bounds));
                }
            }
        }
        Self {
            clear_mm,
            inside: (inside.min.x <= inside.max.x && inside.min.y <= inside.max.y)
                .then_some(inside),
            kept,
        }
    }

    /// Whether a hole centred on `p` is free: inside the stock by the
    /// clearance, and outside every kept outline by it.
    fn is_free(&self, p: Point) -> bool {
        let Some(inside) = self.inside else {
            return false;
        };
        let on_stock = p.x >= inside.min.x
            && p.x <= inside.max.x
            && p.y >= inside.min.y
            && p.y <= inside.max.y;
        on_stock
            && self.kept.iter().all(|(contour, bounds)| {
                let far = p.x < bounds.min.x - self.clear_mm
                    || p.x > bounds.max.x + self.clear_mm
                    || p.y < bounds.min.y - self.clear_mm
                    || p.y > bounds.max.y + self.clear_mm;
                far || !(contour.contains_point(p)
                    || nearest_point(contour.polyline(), p)
                        .is_some_and(|near| near.gap_mm < self.clear_mm))
            })
    }
}

/// The circles of `project` an enabled top-side Drill or Bore cuts:
/// each one's instance, centre and diameter in project space, mm.
fn drilled_circles(project: &Project) -> Vec<(InstanceId, Point, f64)> {
    let mut circles: Vec<(InstanceId, Point, f64)> = Vec::new();
    for op in &project.operations {
        if !(op.enabled()
            && op.face() == Face::Top
            && matches!(op, Operation::Drill(_) | Operation::Bore(_)))
        {
            continue;
        }
        for target in op.targets() {
            if circles.iter().any(|(id, _, _)| id == target) {
                continue;
            }
            let Some(instance) = project.instances.iter().find(|i| i.id == *target) else {
                continue;
            };
            let Some(definition) = project.definitions.get(&instance.definition) else {
                continue;
            };
            for profile in &definition.profiles {
                let circle = instance
                    .transform
                    .apply_polyline(profile)
                    .ok()
                    .and_then(|placed| as_circle(&placed, project.flatten_tolerance_mm));
                if let Some((centre, radius_mm)) = circle {
                    circles.push((target.clone(), centre, 2.0 * radius_mm));
                }
            }
        }
    }
    circles
}

/// Whether `project` has a pair of alignment holes: two circles of one
/// diameter within [`HOLE_PAIR_TOLERANCE_MM`], each cut by an enabled
/// top-side Drill or Bore, that are mirror images under the project's
/// turn within the same tolerance. `false` for a project with one side.
#[must_use]
pub fn has_alignment_pair(project: &Project) -> bool {
    let Ok(turn) = Turn::of(project) else {
        return false;
    };
    let circles = drilled_circles(project);
    circles.iter().enumerate().any(|(k, (_, a, a_mm))| {
        let image = turn.point(*a);
        circles.iter().skip(k + 1).any(|(_, b, b_mm)| {
            (a_mm - b_mm).abs() <= HOLE_PAIR_TOLERANCE_MM
                && image.distance_to(*b) <= HOLE_PAIR_TOLERANCE_MM
        })
    })
}

/// The hint `no_alignment_holes` (functional 159), for a two-sided
/// project with no pair of alignment holes ([`has_alignment_pair`]): a
/// hint and not a warning, since clamps against a fence also put the
/// stock back. `None` with one side, and when there is a pair.
#[must_use]
pub fn alignment_hint(project: &Project) -> Option<Finding> {
    let turn = Turn::of(project).ok()?;
    if has_alignment_pair(project) {
        return None;
    }
    let mut hint = Finding::warning(
        NO_ALIGNMENT_HOLES_CODE,
        format!(
            "no two holes of one size are drilled from the top side as mirror images across \
             the flip line, so nothing puts the stock back in the same place once it is turned \
             over {}: add alignment holes, or set the stock against a fence on both sides",
            turn.flip().describe()
        ),
    )
    .at_field(Some("stock.sides".to_owned()));
    hint.tier = Tier::Hint;
    Some(hint)
}

#[cfg(test)]
mod tests;
