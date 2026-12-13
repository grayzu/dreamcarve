// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Operation-order warnings (`docs/specs/phase-2/design.md`, "Algorithms →
//! Operation-order warnings (dc-cam::order)"; `docs/research/toolpath-ordering.md`
//! §5.5, invariant O8, decision D7). Operations always run in the order the
//! project lists them; this module never reorders, it only says when that
//! order cuts inside a part an earlier operation has already freed or left
//! held only by tabs (#269), and when a tool is fitted more than once
//! because its operations are not adjacent.
//!
//! It also checks the start plane of every operation cut from one
//! (`docs/specs/phase-3/design.md`, "Start depth, `start_depth_mismatch`
//! and `start_depth_uncleared`"; capability 41): [`start_plane`] says what
//! the plane rests on, and [`check`] warns when an earlier Pocket clears
//! the operation's area to another depth.
//!
//! Nothing here depends on Y-up or Y-down: containment is symmetric under
//! the flip.

use crate::error::ShapeRef;
use crate::overlap::region_holds_path;
use crate::profile::{Hold, cut_outlines, same_contour};
use crate::toolpath::Toolpath;
use crate::warning::{FloorKind, Warning};
use dc_geometry::{Contour, EPS_MM, GeometryWarning, Polyline, nest};
use dc_project::{
    Board, ClearedPlane, DrillCycle, Operation, OperationId, Project, StartFootprint, ToolId,
};

/// Checks the order of the operations of `project`. `generated` holds, in
/// project order, every enabled operation whose toolpath was generated,
/// with that toolpath (project space, mm, Y-up, Z-up); operations that
/// failed are simply absent and take no part.
///
/// Returns, in a deterministic order:
///
/// - [`Warning::CutInsideFreedPart`] for every target of a later
///   operation that lies inside an outline an earlier Profile cut through
///   the stock, by operation order, then target order, then the freeing
///   operation's order. Targets are closed outlines, and the open paths
///   an Engrave or an On line Profile cuts (#206);
/// - in the same order, [`Warning::CutInsideTabHeldPart`] for every such
///   target that lies inside an outline an earlier Profile cut through the
///   stock round with tabs, naming the innermost such outline, when the
///   later operation cuts deeper than half the stock (`cuts_deep`) and
///   the same earlier operation freed no outline round it (#269);
/// - [`Warning::ToolChangeAvoidable`] once per tool that the enabled
///   operations' tool runs, in order, use again after a different tool,
///   by the tool's first use; a carve's clearing passes are runs of their
///   own end mills before its V-bit's (#406), whether or not a pass
///   reaches anything;
/// - [`Warning::StartDepthMismatch`] for every enabled operation cut from
///   a start plane (a V-Carve, a countersink Drill, a Photo V-Carve) whose footprint an
///   earlier floor at another depth holds, a Pocket's or a V-Carve's flat
///   floor ([`start_plane`]), in project order. These read the project
///   only, not `generated`.
#[must_use]
pub fn check(project: &Project, generated: &[(&Operation, &Toolpath)]) -> Vec<Warning> {
    /// What the checks need of one generated operation.
    struct Cut<'a> {
        op: &'a Operation,
        targets: Vec<(ShapeRef, Target)>,
        frees: Freed,
        deep: bool,
    }
    let cuts: Vec<Cut<'_>> = generated
        .iter()
        .map(|(op, toolpath)| Cut {
            op,
            targets: targets_of(project, op),
            frees: freed_by(project, op, toolpath),
            deep: cuts_deep(project, op),
        })
        .collect();

    let mut warnings = Vec::new();
    for (j, later_cut) in cuts.iter().enumerate() {
        let later = later_cut.op;
        for (shape, target) in &later_cut.targets {
            for earlier_cut in cuts.iter().take(j) {
                let (earlier, frees) = (earlier_cut.op, &earlier_cut.frees);
                let freed = earlier_cut.targets.iter().find(|(s, o)| match o {
                    Target::Outline(outline) => frees.has(s) && target.lies_inside(outline),
                    Target::Path(_) => false,
                });
                if let Some((freed_shape, _)) = freed {
                    warnings.push(Warning::CutInsideFreedPart {
                        op: later.id().clone(),
                        earlier_op: earlier.id().clone(),
                        shape: shape.clone(),
                        freed: freed_shape.clone(),
                    });
                    // A loose piece is the worse news; the tabs round it
                    // do not hold it.
                    continue;
                }
                if !later_cut.deep {
                    continue;
                }
                let held = earlier_cut
                    .targets
                    .iter()
                    .filter_map(|(s, o)| match o {
                        Target::Outline(outline)
                            if frees.holds_by_tabs(s) && target.lies_inside(outline) =>
                        {
                            Some((s, outline.signed_area_mm2().abs()))
                        }
                        _ => None,
                    })
                    // Nested outlines round one target: the smallest is
                    // the innermost, the piece the cut is on.
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((held_shape, _)) = held {
                    warnings.push(Warning::CutInsideTabHeldPart {
                        op: later.id().clone(),
                        earlier_op: earlier.id().clone(),
                        shape: shape.clone(),
                        held: held_shape.clone(),
                    });
                }
            }
        }
    }
    warnings.extend(tool_change_hints(project));
    warnings.extend(start_depth_warnings(project));
    warnings
}

/// What the start plane of an operation cut from one rests on
/// (`docs/specs/phase-3/design.md`, "Start depth, `start_depth_mismatch`
/// and `start_depth_uncleared`"), from its start depth and
/// [`dc_project::cleared_start_plane`], which validation, the generators
/// and the safety pass call too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StartPlane<'p> {
    /// Start depth 0 and no earlier Pocket or V-Carve floor holds the
    /// footprint: the stock top.
    StockTop,
    /// The earlier floor that holds the footprint, a Pocket's or a
    /// V-Carve's flat floor (#426), is at the start depth (within
    /// [`EPS_MM`]): the plane is that floor.
    Cleared(ClearedPlane<'p>),
    /// That floor is at another depth, or a Pocket with none set:
    /// [`Warning::StartDepthMismatch`].
    Mismatch(ClearedPlane<'p>),
    /// No earlier floor holds the footprint, the start depth is above 0,
    /// and the operation says another program cleared the plane.
    ClearedExternally,
    /// No earlier floor holds the footprint, the start depth is above 0,
    /// and the operation does not say the plane is cleared: validation's
    /// error `start_depth_uncleared`.
    Uncleared,
}

/// The start plane of `op`; `None` for an operation not cut from one, or
/// one whose start depth validation rejects (not finite, or below 0).
///
/// The floor is [`dc_project::cleared_start_plane`]'s, whatever the
/// start depth: a carve from the stock top inside a Pocket is a mismatch
/// too. Without one, a start depth above 0 is uncleared unless the
/// operation vouches for the plane.
#[must_use]
pub fn start_plane<'p>(project: &'p Project, op: &Operation) -> Option<StartPlane<'p>> {
    let setting = start_setting(op)?;
    if !(setting.start_depth_mm.is_finite() && setting.start_depth_mm >= 0.0) {
        return None;
    }
    Some(match dc_project::cleared_start_plane(project, op) {
        Some(plane) if plane.is_at(setting.start_depth_mm) => StartPlane::Cleared(plane),
        Some(plane) => StartPlane::Mismatch(plane),
        None if setting.start_depth_mm <= 0.0 => StartPlane::StockTop,
        None if setting.cleared_externally => StartPlane::ClearedExternally,
        None => StartPlane::Uncleared,
    })
}

/// The start-plane setting of an operation cut from a start plane.
struct StartSetting {
    /// How far below the stock top the plane is.
    start_depth_mm: f64,
    /// `start_plane_cleared_externally`: the user's word that another
    /// program cleared the plane.
    cleared_externally: bool,
    /// What a floor must hold to clear the plane, as messages name it.
    footprint: StartFootprint,
}

/// The start-plane setting of `op`, for the operations cut from a start
/// plane; `None` for the others. This is the list of start-plane
/// operations: a V-Carve, a countersink Drill (format 21) and a Photo
/// V-Carve (sub-phase 3.5, format 27, #646), whose footprint is its
/// picture's rectangle. An Inlay is exempt (its start plane is the stock
/// top or the plug's own design).
/// The matches are exhaustive so a new operation or Drill cycle must say.
fn start_setting(op: &Operation) -> Option<StartSetting> {
    match op {
        Operation::VCarve(carve) => Some(StartSetting {
            start_depth_mm: carve.start_depth_mm,
            cleared_externally: carve.start_plane_cleared_externally,
            footprint: StartFootprint::Targets,
        }),
        Operation::Drill(drill) => match drill.cycle {
            DrillCycle::Countersink {
                start_depth_mm,
                start_plane_cleared_externally,
                ..
            } => Some(StartSetting {
                start_depth_mm,
                cleared_externally: start_plane_cleared_externally,
                footprint: StartFootprint::BitAtEachHole,
            }),
            DrillCycle::Simple | DrillCycle::Peck { .. } => None,
        },
        // Format 22: exempt, so no `start_depth_*` check covers it. Nor
        // has a surface operation a start plane (format 33): it cuts
        // down to its models from the stock top.
        Operation::Profile(_)
        | Operation::Pocket(_)
        | Operation::Bore(_)
        | Operation::Engrave(_)
        | Operation::Inlay(_)
        | Operation::SurfaceRough(_)
        | Operation::SurfaceFinish(_) => None,
        // Format 27 (#646): as a V-Carve's.
        Operation::PhotoVCarve(photo) => Some(StartSetting {
            start_depth_mm: photo.start_depth_mm,
            cleared_externally: photo.start_plane_cleared_externally,
            footprint: StartFootprint::Picture,
        }),
    }
}

/// [`Warning::StartDepthMismatch`] for every enabled start-plane operation
/// of `project` whose footprint an earlier floor (a Pocket's, or a
/// V-Carve's flat floor) holds at another depth, in project order. An uncleared plane adds nothing: it is validation's error
/// `start_depth_uncleared`, reported once, at the start depth, and a
/// project with an error never reaches the generators.
fn start_depth_warnings(project: &Project) -> Vec<Warning> {
    project
        .operations
        .iter()
        .filter(|op| op.enabled())
        .filter_map(|op| match start_plane(project, op)? {
            StartPlane::Mismatch(plane) => Some(Warning::StartDepthMismatch {
                op: op.id().clone(),
                cleared_by: plane.by.id().clone(),
                floor: match plane.by {
                    Operation::VCarve(_) => FloorKind::VCarve,
                    _ => FloorKind::Pocket,
                },
                footprint: start_setting(op)?.footprint,
                start_depth_mm: start_setting(op)?.start_depth_mm,
                floor_depth_mm: plane.depth_mm(),
            }),
            StartPlane::StockTop
            | StartPlane::Cleared(_)
            | StartPlane::ClearedExternally
            | StartPlane::Uncleared => None,
        })
        .collect()
}

/// The target outlines an operation leaves loose, or held only by tabs,
/// with whatever is inside them.
enum Freed {
    /// None: not a Profile, or one that stops above the stock bottom.
    Nothing,
    /// Every outline: a Profile through the stock with no tabs.
    All,
    /// The outlines a tabbed Profile through the stock cuts, each loose
    /// when its tabs leave it untabbed (#109), else held by them (#269).
    Tabbed(Vec<(ShapeRef, Hold)>),
}

impl Freed {
    /// True when outline `shape` is left loose.
    fn has(&self, shape: &ShapeRef) -> bool {
        match self {
            Self::Nothing => false,
            Self::All => true,
            Self::Tabbed(outlines) => outlines
                .iter()
                .any(|(s, hold)| s == shape && *hold == Hold::Free),
        }
    }

    /// True when outline `shape` is held only by its tabs.
    fn holds_by_tabs(&self, shape: &ShapeRef) -> bool {
        match self {
            Self::Nothing | Self::All => false,
            Self::Tabbed(outlines) => outlines
                .iter()
                .any(|(s, hold)| s == shape && *hold == Hold::Tabs),
        }
    }
}

/// What `op`, with the toolpath generated for it, leaves loose: a Profile
/// whose final pass reaches the stock bottom (a cutting move ends at
/// Z ≤ 0, so its depth is at least the thickness) frees every outline it
/// leaves without tabs. Any side frees: Outside and On line free the part,
/// Inside frees the hole's slug. Tabs hold an outline through the final
/// pass, so a tabbed Profile frees only the outlines it cuts with no tab:
/// those with no placed tab (#105) and none its tab request places (its
/// holes unless `on_holes`, and outlines too short for one, #109). The
/// outlines it cuts with tabs are held only by them (#269).
fn freed_by(project: &Project, op: &Operation, toolpath: &Toolpath) -> Freed {
    let Operation::Profile(profile) = op else {
        return Freed::Nothing;
    };
    let through = toolpath
        .moves
        .iter()
        .any(|m| !m.is_rapid() && m.to.z <= EPS_MM);
    if !through {
        return Freed::Nothing;
    }
    match cut_outlines(project, profile) {
        None => Freed::All,
        Some(outlines) => Freed::Tabbed(outlines),
    }
}

/// True when `op` cuts deeper than half the stock, which takes in every
/// cut that reaches the stock bottom, through-cut allowance and all: a
/// cut heavy enough to flex a part held only by tabs, or break one
/// (#269). A light cut, such as a shallow engraving after a tabbed
/// cut-out, is normal practice. Reads the operation's `depth_mm` against
/// the stock thickness; false when either is unset, which validation
/// reports.
fn cuts_deep(project: &Project, op: &Operation) -> bool {
    match (
        op.depth().and_then(dc_project::Depth::mm),
        project.stock.thickness_mm,
    ) {
        (Some(depth_mm), Some(thickness_mm)) => depth_mm > thickness_mm / 2.0 + EPS_MM,
        _ => false,
    }
}

/// One target as [`check`] reads it.
enum Target {
    /// A closed profile: the outline a Profile frees, or a shape cut
    /// inside one.
    Outline(Contour),
    /// An open path the operation cuts along (#206). It frees nothing.
    Path(Polyline),
}

impl Target {
    /// True when this target lies inside `outer`: an outline as
    /// [`lies_inside`] says, an open path when all its points lie inside
    /// or on `outer` ([`region_holds_path`]), so one that crosses it does
    /// not count, as crossing outlines do not.
    fn lies_inside(&self, outer: &Contour) -> bool {
        match self {
            Self::Outline(inner) => lies_inside(inner, outer),
            Self::Path(path) => nest(vec![outer.clone()])
                .ok()
                .and_then(|(regions, _)| regions.into_iter().next())
                .is_some_and(|region| region_holds_path(&region, path)),
        }
    }
}

/// True when `inner` lies within `outer` (edges may touch) or is the same
/// outline, judged on the true curves as [`nest`] does; false when the
/// two cross or are apart. Which is inside which is read from which one
/// `nest` makes the outer, so a shape that encloses the freed outline
/// does not count as inside it.
fn lies_inside(inner: &Contour, outer: &Contour) -> bool {
    let Ok((regions, warnings)) = nest(vec![outer.clone(), inner.clone()]) else {
        return false;
    };
    if warnings
        .iter()
        .any(|w| matches!(w, GeometryWarning::DuplicateContourDropped { .. }))
    {
        return true;
    }
    match regions.as_slice() {
        [region] => region.holes().len() == 1 && same_contour(outer, region.outer()),
        _ => false,
    }
}

/// Every profile of every target instance of `op` that `op` cuts, placed
/// in project space, in target then profile order: every closed profile
/// (none for a Left or Right Profile, which skips them, #207), and the
/// open paths an Engrave or an On line, Left or Right Profile cuts along
/// or beside (#175, #206, #207). An Inlay's female is cut on the stock
/// as drawn; its male, mirrored, is cut on its own board (#498), which
/// this check does not read. Other operations skip
/// open paths, so they are left out, as are
/// open paths with no length and anything validation already rejects (a
/// missing instance or definition, a degenerate outline): this check only
/// warns.
fn targets_of(project: &Project, op: &Operation) -> Vec<(ShapeRef, Target)> {
    let cuts_open = match op {
        Operation::Engrave(_) => true,
        Operation::Profile(profile) => profile.side.cuts_open_paths(),
        // A Photo V-Carve has no targets (format 27): it carves a bitmap.
        Operation::Pocket(_)
        | Operation::Drill(_)
        | Operation::Bore(_)
        | Operation::VCarve(_)
        | Operation::Inlay(_)
        | Operation::PhotoVCarve(_)
        | Operation::SurfaceRough(_)
        | Operation::SurfaceFinish(_) => false,
    };
    // #207: Left and Right skip closed outlines.
    let cuts_closed = match op {
        Operation::Profile(profile) => !profile.side.is_open_path_side(),
        Operation::Pocket(_)
        | Operation::Drill(_)
        | Operation::Bore(_)
        | Operation::Engrave(_)
        | Operation::VCarve(_)
        | Operation::Inlay(_) => true,
        // A surface operation cuts its models' surface, not their
        // outlines (format 33): it frees no part and cuts inside none,
        // so this check, which only warns, has nothing to say of it.
        Operation::PhotoVCarve(_) | Operation::SurfaceRough(_) | Operation::SurfaceFinish(_) => {
            false
        }
    };
    let mut shapes = Vec::new();
    for instance_id in op.targets() {
        let Some(instance) = project.instances.iter().find(|i| &i.id == instance_id) else {
            continue;
        };
        let Some(definition) = project.definitions.get(&instance.definition) else {
            continue;
        };
        for (profile, polyline) in definition.profiles.iter().enumerate() {
            let target = if polyline.is_closed() {
                if !cuts_closed {
                    continue;
                }
                instance
                    .transform
                    .apply_polyline(polyline)
                    .and_then(Contour::new)
                    .ok()
                    .map(Target::Outline)
            } else if cuts_open {
                instance
                    .transform
                    .apply_polyline(polyline)
                    .ok()
                    .filter(|path| path.length_mm() > EPS_MM)
                    .map(Target::Path)
            } else {
                None
            };
            let Some(target) = target else {
                continue;
            };
            shapes.push((
                ShapeRef {
                    instance: instance.id.clone(),
                    instance_name: instance.name.clone(),
                    profile,
                },
                target,
            ));
        }
    }
    shapes
}

/// One hint per tool that the enabled operations, in project order, come
/// back to after a different tool on one board, by the tool's first use
/// on the stock, then on the male board (#498: each board is cut as its
/// own run of programs; a tool hinted on both is hinted once).
/// Operations are never reordered (D7); the hint lists the tool's
/// operations so the user can put them together.
fn tool_change_hints(project: &Project) -> Vec<Warning> {
    let mut hints = board_tool_change_hints(project, Board::Female);
    for hint in board_tool_change_hints(project, Board::Male) {
        if !hints.contains(&hint) {
            hints.push(hint);
        }
    }
    hints
}

/// The warnings of the order of a two-sided project's operations across
/// its sides (two-sided functional spec, capability 165; design addendum,
/// "Cut order and the order warning"): [`Warning::SideOrder`] for every
/// enabled bottom-side Surface Rough that stands, in the project's list,
/// before an enabled top-side Surface Finish of a model it also cuts.
/// The top side is always cut first, with one turn of the stock, so such
/// a list shows an order that is not the one cut. Once for each rough
/// and model, naming the first such finish; in list order. None for a
/// project cut from one side. It reads the project as drawn, not a
/// side's view: a view holds one side's operations.
#[must_use]
pub fn sides(project: &Project) -> Vec<Warning> {
    if !project.stock.sides.is_two() {
        return Vec::new();
    }
    let mut warnings = Vec::new();
    for (index, operation) in project.operations.iter().enumerate() {
        let Operation::SurfaceRough(rough) = operation else {
            continue;
        };
        if !rough.enabled || rough.face.is_top() {
            continue;
        }
        for instance in &rough.targets {
            let later = project
                .operations
                .iter()
                .skip(index + 1)
                .find_map(|after| match after {
                    Operation::SurfaceFinish(finish)
                        if finish.enabled
                            && finish.face.is_top()
                            && finish.targets.contains(instance) =>
                    {
                        Some(&finish.id)
                    }
                    _ => None,
                });
            if let Some(finish) = later {
                warnings.push(Warning::SideOrder {
                    rough: rough.id.clone(),
                    finish: finish.clone(),
                    instance: instance.clone(),
                });
            }
        }
    }
    warnings
}

/// [`tool_change_hints`] on `board`. On the stock, each stretch between
/// two stops (stop-after spec, capability 242) is read alone: putting a
/// tool's operations together across a stop would move one past it.
fn board_tool_change_hints(project: &Project, board: Board) -> Vec<Warning> {
    let mut stretches: Vec<Vec<&Operation>> = vec![Vec::new()];
    for op in project.operations.iter().filter(|op| op.enabled()) {
        if let Some(stretch) = stretches.last_mut() {
            stretch.push(op);
        }
        if board == Board::Female && op.stop_after().is_some() {
            stretches.push(Vec::new());
        }
    }
    let mut hints: Vec<Warning> = Vec::new();
    for stretch in stretches {
        for hint in stretch_tool_change_hints(project, &stretch, board) {
            if !hints.contains(&hint) {
                hints.push(hint);
            }
        }
    }
    hints
}

/// [`board_tool_change_hints`] of the enabled operations `ops`, in cut
/// order.
fn stretch_tool_change_hints(project: &Project, ops: &[&Operation], board: Board) -> Vec<Warning> {
    // Every tool run in cut order (#406): a carve's clearing passes cut
    // with their own end mills before its V-bit.
    let uses: Vec<(&ToolId, &OperationId)> = ops
        .iter()
        .flat_map(|op| {
            op.board_run_tools(board)
                .into_iter()
                .map(move |tool| (tool, op.id()))
        })
        .collect();
    let mut by_first_use: Vec<(&ToolId, Vec<&OperationId>, usize)> = Vec::new();
    for &(tool, op) in &uses {
        match by_first_use.iter_mut().find(|(t, ..)| *t == tool) {
            Some((_, ops, count)) => {
                *count += 1;
                if ops.last() != Some(&op) {
                    ops.push(op);
                }
            }
            None => by_first_use.push((tool, vec![op], 1)),
        }
    }
    by_first_use
        .into_iter()
        .filter(|(tool, _, count)| {
            // The tool's uses are one run when no other tool's run sits
            // between its first and last.
            let run_len = uses
                .iter()
                .skip_while(|(t, _)| t != tool)
                .take_while(|(t, _)| t == tool)
                .count();
            run_len < *count
        })
        .map(|(tool, ops, _)| (tool, ops))
        .map(|(tool, ops)| {
            let name = project
                .tools
                .iter()
                .find(|t| &t.id == tool)
                .map_or("?", |t| t.name.as_str());
            Warning::ToolChangeAvoidable {
                tool_id: tool.clone(),
                tool: name.to_owned(),
                ops: ops.into_iter().cloned().collect(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engrave::generate_engrave;
    use crate::error::ShapeRef;
    use crate::pocket::generate_pocket;
    use crate::profile::generate_profile;
    use crate::warning::WarningCode;
    use dc_geometry::{Point, Polyline, Transform, Vertex};
    use dc_project::test_support::{
        sample_bitmap, sample_photo_v_carve, sample_pocket, sample_project, sample_v_carve,
        tool_6_35_upcut, tool_v_bit_90,
    };
    use dc_project::{
        DefinitionId, EngraveOp, FeatureDefinition, FeatureInstance, InstanceId, MachiningOrder,
        OperationId, PhotoVCarveOp, PocketOp, Problem, ProfileOp, Severity, Side, Stock,
        TabPlacement, TabShape, TabSpec, ToolId, VCarveOp, validate,
    };

    /// The sample project (100 × 100 × 6 mm stock, the 50 × 30 mm rectangle
    /// `i1` at (10, 10)) with a 10 mm circle `i2` centred in the rectangle
    /// and no operations: each test lists its own.
    fn part_and_hole() -> Project {
        let mut project = sample_project();
        let circle = FeatureDefinition {
            id: DefinitionId::new("d2"),
            name: "Circle".into(),
            shape: None,
            profiles: vec![Polyline::circle(Point { x: 0.0, y: 0.0 }, 5.0)],
            model: None,
        };
        project.definitions.insert(circle.id.clone(), circle);
        project.instances.push(FeatureInstance {
            id: InstanceId::new("i2"),
            definition: DefinitionId::new("d2"),
            transform: Transform::translate(35.0, 25.0),
            name: "Hole".into(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(6.0),
            z_bottom_mm: Some(0.0),
        });
        project.operations.clear();
        project
    }

    /// A Profile `id` on `target` with `side`, `depth_mm` deep, no tabs,
    /// cutting with `t1`.
    fn profile(id: &str, target: &str, side: Side, depth_mm: f64) -> ProfileOp {
        let sample = sample_project();
        let Some(Operation::Profile(template)) = sample.operations.first() else {
            panic!("the sample project starts with a Profile");
        };
        ProfileOp {
            id: OperationId::new(id),
            name: id.to_uppercase(),
            targets: vec![InstanceId::new(target)],
            side,
            depth: Some(dc_project::Depth::Mm(depth_mm)),
            tabs: None,
            ..template.clone()
        }
    }

    /// Four 6 mm tabs 2 mm high, as the sample project has.
    fn four_tabs() -> TabSpec {
        TabSpec {
            placement: TabPlacement::Count { count: 4 },
            width_mm: 6.0,
            height_mm: 2.0,
            shape: TabShape::Rect,
            on_holes: false,
            avoid_corners: false,
        }
    }

    /// Generates every enabled operation of `project` as `export` does.
    fn generate(project: &Project) -> Vec<(Operation, Toolpath)> {
        project
            .operations
            .iter()
            .filter(|op| op.enabled())
            .map(|op| {
                let generated = match op {
                    Operation::Profile(profile) => generate_profile(project, profile),
                    Operation::Engrave(engrave) => generate_engrave(project, engrave),
                    Operation::Pocket(pocket) => generate_pocket(project, pocket),
                    Operation::Bore(bore) => crate::bore::generate_bore(project, bore),
                    Operation::Drill(_) => panic!("these tests use no Drill operations"),
                    Operation::VCarve(_) => panic!("these tests use no V-Carve operations"),
                    Operation::PhotoVCarve(_) => {
                        panic!("these tests use no Photo V-Carve operations")
                    }
                    Operation::SurfaceRough(_) | Operation::SurfaceFinish(_) => {
                        panic!("these tests use no surface operations")
                    }
                    // #436: an Inlay's V-bit run on the stock (#498: the
                    // female's, first), the one the order check is given.
                    Operation::Inlay(inlay) => {
                        crate::inlay::generate_inlay(project, inlay).map(|(runs, w)| {
                            let toolpath = runs
                                .into_iter()
                                .find(|r| r.label == crate::RunLabel::Main)
                                .map(|r| r.toolpath)
                                .unwrap_or_default();
                            (toolpath, w)
                        })
                    }
                };
                let (toolpath, _) =
                    generated.unwrap_or_else(|e| panic!("{} generates: {e}", op.id()));
                (op.clone(), toolpath)
            })
            .collect()
    }

    /// Runs [`check`] on `project` with every enabled operation generated.
    fn check_all(project: &Project) -> Vec<Warning> {
        let generated = generate(project);
        let refs: Vec<(&Operation, &Toolpath)> =
            generated.iter().map(|(op, tp)| (op, tp)).collect();
        check(project, &refs)
    }

    fn with_code(warnings: &[Warning], code: WarningCode) -> Vec<&Warning> {
        warnings.iter().filter(|w| w.code() == code).collect()
    }

    /// The operation, earlier operation, shape and freed outline of a
    /// `cut_inside_freed_part` warning.
    fn freed_of(w: &Warning) -> (&str, &str, &ShapeRef, &ShapeRef) {
        let Warning::CutInsideFreedPart {
            op,
            earlier_op,
            shape,
            freed,
        } = w
        else {
            panic!("{w:?}");
        };
        (op.as_str(), earlier_op.as_str(), shape, freed)
    }

    /// The operation and the earlier one of a `cut_inside_freed_part`
    /// warning.
    fn ops_of(w: &Warning) -> (&str, &str) {
        let (op, earlier_op, _, _) = freed_of(w);
        (op, earlier_op)
    }

    /// O8, acceptance test 32: an Outside Profile through the stock on
    /// the rectangle, then an Inside Profile on the circle inside it. The
    /// first frees the rectangle, so the second cuts in a loose part.
    #[test]
    fn cut_inside_freed_part_warns() {
        let mut project = part_and_hole();
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Outside, 6.0)),
            Operation::Profile(profile("o2", "i2", Side::Inside, 6.0)),
        ];
        let warnings = check_all(&project);
        let found = with_code(&warnings, WarningCode::CutInsideFreedPart);
        assert_eq!(found.len(), 1, "one warning: {warnings:?}");
        let w = found[0];
        let (op, earlier_op, shape, freed) = freed_of(w);
        assert_eq!((op, earlier_op), ("o2", "o1"));
        assert_eq!(
            (
                shape.instance.as_str(),
                shape.instance_name.as_str(),
                shape.profile
            ),
            ("i2", "Hole", 0)
        );
        assert_eq!(
            (
                freed.instance.as_str(),
                freed.instance_name.as_str(),
                freed.profile
            ),
            ("i1", "Rectangle 1", 0)
        );
        let text = w.to_string();
        assert!(text.contains("`o1`"), "names the earlier operation: {text}");
        assert!(text.contains("`Hole`"), "names the shape: {text}");
        assert!(
            text.contains("`Rectangle 1`"),
            "names the freed outline: {text}"
        );
    }

    /// O8: the hole first, then the outline. The outline is not inside the
    /// hole, so nothing is cut in a loose part.
    #[test]
    fn inside_before_outside_is_quiet() {
        let mut project = part_and_hole();
        project.operations = vec![
            Operation::Profile(profile("o1", "i2", Side::Inside, 6.0)),
            Operation::Profile(profile("o2", "i1", Side::Outside, 6.0)),
        ];
        let warnings = check_all(&project);
        assert!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).is_empty(),
            "quiet: {warnings:?}"
        );
    }

    /// Acceptance test 32's fixture: 160 × 120 × 6 mm stock, a 100 × 60 mm
    /// rectangle `i1` ("Frame") at (30, 30) and a 30 × 20 mm rectangle `i2`
    /// ("Recess") at (65, 50), inside it. No operations.
    fn frame_and_recess() -> Project {
        let mut project = sample_project();
        project.stock = Stock {
            width_mm: 160.0,
            height_mm: 120.0,
            thickness_mm: Some(6.0),
            sides: dc_project::Sides::One,
        };
        project.definitions.clear();
        project.instances.clear();
        for (n, name, (x, y), (w, h)) in [
            (1, "Frame", (30.0, 30.0), (100.0, 60.0)),
            (2, "Recess", (65.0, 50.0), (30.0, 20.0)),
        ] {
            let def = FeatureDefinition {
                id: DefinitionId::new(format!("d{n}")),
                name: name.into(),
                shape: None,
                profiles: vec![Polyline::rect(Point { x: 0.0, y: 0.0 }, w, h)],
                model: None,
            };
            project.instances.push(FeatureInstance {
                id: InstanceId::new(format!("i{n}")),
                definition: def.id.clone(),
                transform: Transform::translate(x, y),
                name: name.into(),
                visible: true,
                locked: false,
                construction: false,
                group: None,
                z_top_mm: Some(6.0),
                z_bottom_mm: Some(0.0),
            });
            project.definitions.insert(def.id.clone(), def);
        }
        project.operations.clear();
        project
    }

    /// A 3 mm deep offset Pocket `id` of `target`, cutting with `t1`.
    fn pocket(id: &str, target: &str) -> PocketOp {
        PocketOp {
            id: OperationId::new(id),
            name: id.to_uppercase(),
            targets: vec![InstanceId::new(target)],
            ..sample_pocket()
        }
    }

    /// O8, acceptance test 32 (#251): an Outside Profile through the stock
    /// (no tabs) frees the 100 × 60 frame; a later Pocket of the recess
    /// inside it cuts a loose part, so exactly one `cut_inside_freed_part`
    /// names both operations.
    #[test]
    fn pocket_inside_freed_part_warns() {
        let mut project = frame_and_recess();
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Outside, 6.0)),
            Operation::Pocket(pocket("o2", "i2")),
        ];
        let warnings = check_all(&project);
        let found = with_code(&warnings, WarningCode::CutInsideFreedPart);
        assert_eq!(found.len(), 1, "one warning: {warnings:?}");
        let w = found[0];
        let (op, earlier_op, shape, freed) = freed_of(w);
        assert_eq!((op, earlier_op), ("o2", "o1"));
        assert_eq!(
            (shape.instance.as_str(), shape.instance_name.as_str()),
            ("i2", "Recess")
        );
        assert_eq!(
            (freed.instance.as_str(), freed.instance_name.as_str()),
            ("i1", "Frame")
        );
        // The warning belongs to the Pocket (`op`); its text names the
        // Profile that freed the frame.
        let text = w.to_string();
        assert!(text.contains("`o1`"), "names the Profile: {text}");
        assert!(
            text.contains("`Recess`"),
            "names the pocketed shape: {text}"
        );
    }

    /// #498: an Inlay cuts its female on the stock as drawn, and its male,
    /// mirrored about its targets' centre line, on its own board, which
    /// the order check does not read. Its targets are a 6 mm square `i2`
    /// inside the frame, at X 35, and one `i3` outside it, at X 140 (their
    /// centre line is X 90.5, so the mirror would swap them). After an
    /// Outside Profile through the stock frees the frame, the warning
    /// names `i2`, as drawn, though the male board is measured. (Before
    /// #498 a male Inlay was on the stock, and named `i3`.)
    #[test]
    fn inlay_targets_are_read_as_drawn_on_the_stock() {
        let mut project = frame_and_recess();
        project
            .tools
            .push(dc_project::test_support::tool_v_bit_90());
        for (n, x) in [(2, 35.0), (3, 140.0)] {
            let def = FeatureDefinition {
                id: DefinitionId::new(format!("d{n}")),
                name: format!("Square {n}"),
                shape: None,
                profiles: vec![Polyline::rect(Point { x: 0.0, y: 0.0 }, 6.0, 6.0)],
                model: None,
            };
            project
                .instances
                .retain(|i| i.id.as_str() != format!("i{n}"));
            project.instances.push(FeatureInstance {
                id: InstanceId::new(format!("i{n}")),
                definition: def.id.clone(),
                transform: Transform::translate(x, 50.0),
                name: format!("Square {n}"),
                visible: true,
                locked: false,
                construction: false,
                group: None,
                z_top_mm: Some(6.0),
                z_bottom_mm: Some(0.0),
            });
            project.definitions.insert(def.id.clone(), def);
        }
        let male = dc_project::InlayOp {
            id: OperationId::new("o2"),
            targets: vec![InstanceId::new("i2"), InstanceId::new("i3")],
            male_board: dc_project::MaleBoard {
                width_mm: None,
                height_mm: None,
                thickness_mm: Some(6.0),
            },
            depth_mm: Some(1.0),
            glue_gap_mm: Some(0.25),
            plug_depth_mm: Some(0.5),
            margin_mm: Some(2.0),
            ..dc_project::test_support::sample_inlay()
        };
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Outside, 6.0)),
            Operation::Inlay(male),
        ];
        let warnings = check_all(&project);
        let found = with_code(&warnings, WarningCode::CutInsideFreedPart);
        assert_eq!(found.len(), 1, "one warning: {warnings:?}");
        let (op, earlier_op, shape, freed) = freed_of(found[0]);
        assert_eq!((op, earlier_op), ("o2", "o1"));
        assert_eq!(shape.instance.as_str(), "i2");
        assert_eq!(freed.instance.as_str(), "i1");
    }

    /// Format 18: a Bore is an inside cut that frees nothing, so a Bore of
    /// a hole after the Profile that freed its part warns as a Pocket does,
    /// and before it is quiet.
    #[test]
    fn bore_after_cut_out_warns_cut_inside_freed_part() {
        let bore = || {
            Operation::Bore(dc_project::BoreOp {
                id: OperationId::new("o2"),
                targets: vec![InstanceId::new("i2")],
                ..dc_project::test_support::sample_bore()
            })
        };
        let mut project = part_and_hole();
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Outside, 6.0)),
            bore(),
        ];
        let warnings = check_all(&project);
        let found = with_code(&warnings, WarningCode::CutInsideFreedPart);
        assert_eq!(found.len(), 1, "one warning: {warnings:?}");
        let (op, earlier_op, shape, _) = freed_of(found[0]);
        assert_eq!((op, earlier_op), ("o2", "o1"));
        assert_eq!(shape.instance.as_str(), "i2");
        // The Bore through the stock frees nothing itself.
        project.operations = vec![
            bore(),
            Operation::Profile(profile("o1", "i1", Side::Outside, 6.0)),
        ];
        let warnings = check_all(&project);
        assert!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).is_empty(),
            "quiet: {warnings:?}"
        );
    }

    /// O8, acceptance test 32 (#251): "the reverse order is quiet". The
    /// Pocket is cut while the frame is still held by the stock.
    #[test]
    fn pocket_before_freeing_profile_is_quiet() {
        let mut project = frame_and_recess();
        project.operations = vec![
            Operation::Pocket(pocket("o1", "i2")),
            Operation::Profile(profile("o2", "i1", Side::Outside, 6.0)),
        ];
        let warnings = check_all(&project);
        assert!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).is_empty(),
            "quiet: {warnings:?}"
        );
    }

    /// An Inside Profile through the stock on the rectangle frees the
    /// rectangle's slug, so a later cut inside that outline warns too.
    #[test]
    fn inside_profile_through_frees_its_slug() {
        let mut project = part_and_hole();
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Inside, 6.0)),
            Operation::Profile(profile("o2", "i2", Side::OnLine, 1.0)),
        ];
        let warnings = check_all(&project);
        let found = with_code(&warnings, WarningCode::CutInsideFreedPart);
        assert_eq!(found.len(), 1, "one warning: {warnings:?}");
        assert_eq!(ops_of(found[0]), ("o2", "o1"));
    }

    /// A Profile that stops above the stock bottom frees nothing.
    #[test]
    fn profile_above_the_bottom_frees_nothing() {
        let mut project = part_and_hole();
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Outside, 3.0)),
            Operation::Profile(profile("o2", "i2", Side::Inside, 6.0)),
        ];
        let warnings = check_all(&project);
        assert!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).is_empty(),
            "quiet: {warnings:?}"
        );
    }

    /// Tabs hold the part after the final pass, so a Profile with tabs
    /// frees nothing: the later operation cuts a held part (which
    /// `cut_inside_tab_held_part_warns` covers, #269).
    #[test]
    fn tabs_hold_the_part_so_nothing_is_freed() {
        let mut project = part_and_hole();
        let mut outline = profile("o1", "i1", Side::Outside, 6.0);
        outline.tabs = Some(four_tabs());
        project.operations = vec![
            Operation::Profile(outline),
            Operation::Profile(profile("o2", "i2", Side::Inside, 6.0)),
        ];
        let warnings = check_all(&project);
        assert!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).is_empty(),
            "quiet: {warnings:?}"
        );
    }

    /// The operation, earlier operation, shape and held outline of a
    /// `cut_inside_tab_held_part` warning.
    fn held_of(w: &Warning) -> (&str, &str, &ShapeRef, &ShapeRef) {
        let Warning::CutInsideTabHeldPart {
            op,
            earlier_op,
            shape,
            held,
        } = w
        else {
            panic!("{w:?}");
        };
        (op.as_str(), earlier_op.as_str(), shape, held)
    }

    /// The `(op, earlier_op, shape instance, held instance)` of every
    /// `cut_inside_tab_held_part` warning in `warnings`, in order.
    fn held_cuts(warnings: &[Warning]) -> Vec<(&str, &str, &str, &str)> {
        with_code(warnings, WarningCode::CutInsideTabHeldPart)
            .into_iter()
            .map(held_of)
            .map(|(op, earlier, shape, held)| {
                (op, earlier, shape.instance.as_str(), held.instance.as_str())
            })
            .collect()
    }

    /// #269: the two-operation star of `tests/manual/star_with_hole`
    /// redrawn. An Outside Profile through the stock with tabs on the
    /// rectangle holds it by its tabs only; a later Inside Profile of the
    /// circle inside it cuts that tab-held part, so exactly one
    /// `cut_inside_tab_held_part` names both operations and both shapes.
    /// The rectangle is held, not freed, so `cut_inside_freed_part` stays
    /// quiet. The message says what to do: move the operation earlier, or
    /// cut the hole with its part in one operation (#109).
    #[test]
    fn cut_inside_tab_held_part_warns() {
        let mut project = part_and_hole();
        let mut outline = profile("o1", "i1", Side::Outside, 6.0);
        outline.tabs = Some(four_tabs());
        project.operations = vec![
            Operation::Profile(outline),
            Operation::Profile(profile("o2", "i2", Side::Inside, 6.0)),
        ];
        let warnings = check_all(&project);
        assert!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).is_empty(),
            "the tabs hold the part: {warnings:?}"
        );
        let found = with_code(&warnings, WarningCode::CutInsideTabHeldPart);
        assert_eq!(found.len(), 1, "one warning: {warnings:?}");
        let w = found[0];
        let (op, earlier_op, shape, held) = held_of(w);
        assert_eq!((op, earlier_op), ("o2", "o1"));
        assert_eq!(
            (
                shape.instance.as_str(),
                shape.instance_name.as_str(),
                shape.profile
            ),
            ("i2", "Hole", 0)
        );
        assert_eq!(
            (
                held.instance.as_str(),
                held.instance_name.as_str(),
                held.profile
            ),
            ("i1", "Rectangle 1", 0)
        );
        assert_eq!(w.op().map(OperationId::as_str), Some("o2"));
        let text = w.to_string();
        assert!(text.contains("`o1`"), "names the earlier operation: {text}");
        assert!(text.contains("`Hole`"), "names the shape: {text}");
        assert!(
            text.contains("`Rectangle 1`"),
            "names the held outline: {text}"
        );
        assert!(text.contains("tabs"), "says the tabs hold it: {text}");
        assert!(
            text.contains("move this operation before `o1`"),
            "suggests cutting inside first: {text}"
        );
        assert!(
            text.contains("same operation"),
            "suggests one operation for the part and its hole: {text}"
        );
    }

    /// #269: a Pocket through the stock and a 4 mm Engrave of an open line
    /// inside the tab-held rectangle warn too, as for a freed part (#206):
    /// each cuts deeper than half the 6 mm stock. A Profile with tabs that
    /// stops above the stock bottom leaves the part in the stock, so it
    /// holds nothing by its tabs alone.
    #[test]
    fn deep_cut_inside_tab_held_part_warns() {
        let mut project = part_and_line((20.0, 15.0), (50.0, 15.0));
        let mut outline = profile("o1", "i1", Side::Outside, 6.0);
        outline.tabs = Some(four_tabs());
        let mut through = pocket("o2", "i2");
        through.depth = Some(dc_project::Depth::Mm(6.0));
        project.operations = vec![
            Operation::Profile(outline.clone()),
            Operation::Pocket(through),
            Operation::Engrave(engrave("o3", "i3", 4.0)),
        ];
        let warnings = check_all(&project);
        assert_eq!(
            held_cuts(&warnings),
            vec![("o2", "o1", "i2", "i1"), ("o3", "o1", "i3", "i1")],
            "{warnings:?}"
        );

        outline.depth = Some(dc_project::Depth::Mm(3.0));
        project.operations[0] = Operation::Profile(outline);
        let warnings = check_all(&project);
        assert!(held_cuts(&warnings).is_empty(), "not through: {warnings:?}");
    }

    /// #269: a light cut on a tab-held part is normal practice, as the
    /// plaque's 1 mm Engrave after its tabbed cut-out: only a cut deeper
    /// than half the stock, or through it, risks flexing the part or
    /// breaking a tab. A 1 mm Engrave and a Pocket exactly half the 6 mm
    /// stock deep are quiet.
    #[test]
    fn shallow_engrave_inside_tab_held_part_is_quiet() {
        let mut project = part_and_line((20.0, 15.0), (50.0, 15.0));
        let mut outline = profile("o1", "i1", Side::Outside, 6.0);
        outline.tabs = Some(four_tabs());
        let mut half = pocket("o3", "i2");
        half.depth = Some(dc_project::Depth::Mm(3.0));
        project.operations = vec![
            Operation::Profile(outline),
            Operation::Engrave(engrave("o2", "i3", 1.0)),
            Operation::Pocket(half),
        ];
        let warnings = check_all(&project);
        assert!(held_cuts(&warnings).is_empty(), "light cuts: {warnings:?}");
    }

    /// #269: the hole first, then the tabbed outline. The outline is not
    /// inside the hole, so nothing is cut in a tab-held part, and nothing
    /// in a freed one.
    #[test]
    fn inside_first_is_quiet() {
        let mut project = part_and_hole();
        let mut outline = profile("o2", "i1", Side::Outside, 6.0);
        outline.tabs = Some(four_tabs());
        project.operations = vec![
            Operation::Profile(profile("o1", "i2", Side::Inside, 6.0)),
            Operation::Profile(outline),
        ];
        let warnings = check_all(&project);
        for code in [
            WarningCode::CutInsideTabHeldPart,
            WarningCode::CutInsideFreedPart,
        ] {
            assert!(
                with_code(&warnings, code).is_empty(),
                "{code}: {warnings:?}"
            );
        }
    }

    /// #269, #109: one tabbed Profile of the rectangle and its hole cuts
    /// the hole first, inside its own operation, so neither order warning
    /// fires.
    #[test]
    fn one_operation_part_and_hole_is_quiet() {
        let mut project = part_and_hole();
        let mut both = profile("o1", "i1", Side::Outside, 6.0);
        both.targets.push(InstanceId::new("i2"));
        both.tabs = Some(four_tabs());
        project.operations = vec![Operation::Profile(both)];
        let warnings = check_all(&project);
        for code in [
            WarningCode::CutInsideTabHeldPart,
            WarningCode::CutInsideFreedPart,
        ] {
            assert!(
                with_code(&warnings, code).is_empty(),
                "{code}: {warnings:?}"
            );
        }
    }

    /// #269: a 4 mm cut on a hole's slug that the hole's own tabs hold
    /// (two of four fit the 24 mm hole's path, `on_holes`) names the hole, the
    /// innermost tab-held outline round it, not the part. A slug the
    /// tabbed Profile cuts free warns `cut_inside_freed_part` alone: the
    /// slug is loose, whatever holds the part round it.
    #[test]
    fn tab_held_warning_names_the_innermost_outline() {
        let mut project = slug_cut_after(true, 12.0);
        // Deeper than half the stock, so heavy enough to warn.
        if let Some(Operation::Engrave(dot)) = project.operations.get_mut(1) {
            dot.depth = Some(dc_project::Depth::Mm(4.0));
        }
        let warnings = check_all(&project);
        assert_eq!(
            held_cuts(&warnings),
            vec![("o2", "o1", "i3", "i2")],
            "{warnings:?}"
        );
        let warnings = check_all(&slug_cut_after(false, 5.0));
        assert!(held_cuts(&warnings).is_empty(), "freed slug: {warnings:?}");
        assert_eq!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).len(),
            1,
            "{warnings:?}"
        );
    }

    /// [`part_and_hole`] with the hole `hole_radius_mm` in radius, one
    /// Outside Profile `o1` of the rectangle and the hole together with
    /// [`four_tabs`] (`on_holes` as given), then an Engrave `o2` of a
    /// 3 mm circle `i3` at the hole's centre: a cut on the hole's slug.
    fn slug_cut_after(on_holes: bool, hole_radius_mm: f64) -> Project {
        let mut project = part_and_hole();
        if let Some(hole) = project.definitions.get_mut(&DefinitionId::new("d2")) {
            hole.profiles = vec![Polyline::circle(Point { x: 0.0, y: 0.0 }, hole_radius_mm)];
        }
        let dot = FeatureDefinition {
            id: DefinitionId::new("d3"),
            name: "Dot".into(),
            shape: None,
            profiles: vec![Polyline::circle(Point { x: 0.0, y: 0.0 }, 1.5)],
            model: None,
        };
        project.definitions.insert(dot.id.clone(), dot);
        project.instances.push(FeatureInstance {
            id: InstanceId::new("i3"),
            definition: DefinitionId::new("d3"),
            transform: Transform::translate(35.0, 25.0),
            name: "Dot".into(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(6.0),
            z_bottom_mm: Some(0.0),
        });
        let mut both = profile("o1", "i1", Side::Outside, 6.0);
        both.targets.push(InstanceId::new("i2"));
        both.tabs = Some(TabSpec {
            on_holes,
            ..four_tabs()
        });
        project.operations = vec![
            Operation::Profile(both),
            Operation::Engrave(engrave("o2", "i3", 1.0)),
        ];
        project
    }

    /// #109: tabs hold only the outlines they are on. A tabbed Profile
    /// cuts its hole free when the hole gets no tabs, by default or
    /// because none fits its tool path, so a later cut on the slug warns;
    /// a hole that keeps its tabs is held. The tabbed rectangle is held
    /// either way.
    #[test]
    fn tabbed_profile_frees_the_outlines_it_leaves_untabbed() {
        for (on_holes, hole_radius_mm, freed) in [
            // Holes get no tabs by default.
            (false, 5.0, true),
            // The 10 mm hole's 11.5 mm path has room for no tab.
            (true, 5.0, true),
            // Two of the four fit the 24 mm hole's 55.4 mm path.
            (true, 12.0, false),
        ] {
            let warnings = check_all(&slug_cut_after(on_holes, hole_radius_mm));
            let found: Vec<_> = with_code(&warnings, WarningCode::CutInsideFreedPart)
                .into_iter()
                .map(freed_of)
                .map(|(op, earlier, shape, outline)| {
                    (
                        op,
                        earlier,
                        shape.instance.as_str(),
                        outline.instance.as_str(),
                    )
                })
                .collect();
            let expected = if freed {
                vec![("o2", "o1", "i3", "i2")]
            } else {
                vec![]
            };
            assert_eq!(found, expected, "on_holes {on_holes}, r {hole_radius_mm}");
        }
    }

    /// Operations are never reordered (D7): the warnings come back in
    /// project order, each naming the operations as listed, and the same
    /// input gives the same output.
    #[test]
    fn operations_keep_project_order() {
        let mut project = part_and_hole();
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Outside, 6.0)),
            Operation::Profile(profile("o2", "i2", Side::Inside, 3.0)),
            Operation::Profile(profile("o3", "i2", Side::OnLine, 1.0)),
        ];
        let warnings = check_all(&project);
        let ops: Vec<_> = with_code(&warnings, WarningCode::CutInsideFreedPart)
            .iter()
            .map(|w| ops_of(w))
            .collect();
        assert_eq!(ops, vec![("o2", "o1"), ("o3", "o1")]);
        assert_eq!(warnings, check_all(&project), "deterministic");
    }

    /// [`part_and_hole`] with an open line `i3` from `from` to `to`.
    fn part_and_line(from: (f64, f64), to: (f64, f64)) -> Project {
        let mut project = part_and_hole();
        let line = FeatureDefinition {
            id: DefinitionId::new("d3"),
            name: "Line".into(),
            shape: None,
            profiles: vec![Polyline::new(
                vec![Vertex::line(from.0, from.1), Vertex::line(to.0, to.1)],
                false,
            )],
            model: None,
        };
        project.definitions.insert(line.id.clone(), line);
        project.instances.push(FeatureInstance {
            id: InstanceId::new("i3"),
            definition: DefinitionId::new("d3"),
            transform: Transform::IDENTITY,
            name: "Slot".into(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(6.0),
            z_bottom_mm: Some(0.0),
        });
        project
    }

    /// An Engrave `id` on `target`, `depth_mm` deep, cutting with `t1`.
    fn engrave(id: &str, target: &str, depth_mm: f64) -> EngraveOp {
        EngraveOp {
            twin: None,
            stop_after: None,
            id: OperationId::new(id),
            name: id.to_uppercase(),
            enabled: true,
            targets: vec![InstanceId::new(target)],
            tool: ToolId::new("t1"),
            depth: Some(dc_project::Depth::Mm(depth_mm)),
            step_down_mm: None,
            depth_passes: dc_project::DepthPasses::FullStepsFirst,
            alternate_direction: false,
            enter: dc_project::PathPoint::Auto,
            leave: dc_project::PathPoint::Auto,
            machining_order: MachiningOrder::FullDepthFirst,
            through_cut_allowance_mm: 0.0,
            safe_z_mm: 5.0,
            face: dc_project::Face::Top,
        }
    }

    /// #206, O8: an Engrave and an On line Profile of an open line inside
    /// the rectangle, after an Outside Profile freed it, both cut in a
    /// loose part. An Inside Profile of the line cuts nothing there (it
    /// skips open paths), so it is quiet. #207: a Left Profile of the line
    /// cuts beside it, in the loose part too; a Left Profile of the
    /// rectangle through the stock cuts nothing (it skips closed shapes),
    /// so it frees nothing and the Engrave after it is quiet.
    #[test]
    fn open_path_inside_freed_part_warns() {
        let mut project = part_and_line((20.0, 15.0), (50.0, 15.0));
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Outside, 6.0)),
            Operation::Engrave(engrave("o2", "i3", 1.0)),
            Operation::Profile(profile("o3", "i3", Side::OnLine, 1.0)),
            Operation::Profile(profile("o4", "i3", Side::Inside, 1.0)),
            Operation::Profile(profile("o5", "i3", Side::Left, 1.0)),
        ];
        let warnings = check_all(&project);
        let found = with_code(&warnings, WarningCode::CutInsideFreedPart);
        let ops: Vec<_> = found.iter().map(|w| ops_of(w)).collect();
        assert_eq!(
            ops,
            vec![("o2", "o1"), ("o3", "o1"), ("o5", "o1")],
            "{warnings:?}"
        );
        let mut skipped = part_and_line((20.0, 15.0), (50.0, 15.0));
        skipped.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Left, 6.0)),
            Operation::Engrave(engrave("o2", "i3", 1.0)),
        ];
        let quiet = check_all(&skipped);
        assert!(
            with_code(&quiet, WarningCode::CutInsideFreedPart).is_empty(),
            "{quiet:?}"
        );
        for w in found {
            let (_, _, shape, freed) = freed_of(w);
            assert_eq!(
                (
                    shape.instance.as_str(),
                    shape.instance_name.as_str(),
                    shape.profile
                ),
                ("i3", "Slot", 0)
            );
            assert_eq!(freed.instance.as_str(), "i1");
            assert!(w.to_string().contains("`Slot`"), "{w}");
        }
    }

    /// #206, O8: an open line that leaves the freed outline is not inside
    /// it, as crossing closed shapes are not; nor is one cut before the
    /// outline is freed.
    #[test]
    fn open_path_crossing_a_freed_outline_is_quiet() {
        let mut project = part_and_line((5.0, 15.0), (30.0, 15.0));
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::Outside, 6.0)),
            Operation::Engrave(engrave("o2", "i3", 1.0)),
        ];
        let warnings = check_all(&project);
        assert!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).is_empty(),
            "crossing: {warnings:?}"
        );

        let mut project = part_and_line((20.0, 15.0), (50.0, 15.0));
        project.operations = vec![
            Operation::Engrave(engrave("o1", "i3", 1.0)),
            Operation::Profile(profile("o2", "i1", Side::Outside, 6.0)),
        ];
        let warnings = check_all(&project);
        assert!(
            with_code(&warnings, WarningCode::CutInsideFreedPart).is_empty(),
            "cut first: {warnings:?}"
        );
    }

    /// Enabled operations using T1, T2, T1: one hint for T1 listing both
    /// of its operations. The hint reads the project, not the toolpaths.
    #[test]
    fn non_adjacent_same_tool_hints() {
        let mut project = part_and_hole();
        let mut t2 = tool_6_35_upcut();
        t2.id = ToolId::new("t2");
        t2.name = "second bit".into();
        project.tools.push(t2);
        let mut middle = profile("o2", "i2", Side::Inside, 3.0);
        middle.tool = ToolId::new("t2");
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::OnLine, 1.0)),
            Operation::Profile(middle),
            Operation::Profile(profile("o3", "i1", Side::OnLine, 2.0)),
        ];
        let warnings = check(&project, &[]);
        let hints = with_code(&warnings, WarningCode::ToolChangeAvoidable);
        assert_eq!(hints.len(), 1, "one hint: {warnings:?}");
        let Warning::ToolChangeAvoidable { tool_id, tool, ops } = hints[0] else {
            panic!("{:?}", hints[0]);
        };
        assert_eq!(tool_id.as_str(), "t1");
        assert_eq!(tool, "6.35 mm upcut");
        assert_eq!(ops, &[OperationId::new("o1"), OperationId::new("o3")]);
        let text = hints[0].to_string();
        assert!(text.contains("`o1`") && text.contains("`o3`"), "{text}");
    }

    /// Stop after (stop-after spec, capability 242): T1 with a stop, then
    /// T2, T1 is quiet, since putting the T1s together would move one
    /// across the stop; T1, T2, T1 with a stop after the last T1, and
    /// T1, T2 with a stop, then T1, T2, T1, still hint, within a stretch.
    #[test]
    fn a_stop_ends_the_stretch_the_hint_reads() {
        let mut project = part_and_hole();
        let mut t2 = tool_6_35_upcut();
        t2.id = ToolId::new("t2");
        project.tools.push(t2);
        let stop = Some(dc_project::StopAfter::default());
        let with_t2 = |mut p: ProfileOp| {
            p.tool = ToolId::new("t2");
            p
        };
        let hints = |project: &Project| -> Vec<Vec<OperationId>> {
            check(project, &[])
                .iter()
                .filter_map(|w| match w {
                    Warning::ToolChangeAvoidable { ops, .. } => Some(ops.clone()),
                    _ => None,
                })
                .collect()
        };
        let stopped = Operation::Profile(profile("o1", "i1", Side::OnLine, 1.0))
            .with_stop_after(stop.clone());
        project.operations = vec![
            stopped.clone(),
            Operation::Profile(with_t2(profile("o2", "i2", Side::Inside, 3.0))),
            Operation::Profile(profile("o3", "i1", Side::OnLine, 2.0)),
        ];
        assert_eq!(hints(&project), Vec::<Vec<OperationId>>::new());
        // Without the stop, as before.
        project.operations[0] = project.operations[0].clone().with_stop_after(None);
        assert_eq!(
            hints(&project),
            [vec![OperationId::new("o1"), OperationId::new("o3")]]
        );
        // Within the stretch after a stop.
        project.operations = vec![
            stopped,
            Operation::Profile(profile("o3", "i1", Side::OnLine, 2.0)),
            Operation::Profile(with_t2(profile("o2", "i2", Side::Inside, 3.0))),
            Operation::Profile(profile("o5", "i1", Side::OnLine, 2.5)),
        ];
        assert_eq!(
            hints(&project),
            [vec![OperationId::new("o3"), OperationId::new("o5")]]
        );
    }

    /// T1, T1, T2: every tool's operations are adjacent, so no hint. A
    /// disabled operation does not count: T1, T2 (disabled), T1 is quiet.
    #[test]
    fn adjacent_same_tool_is_quiet() {
        let mut project = part_and_hole();
        let mut t2 = tool_6_35_upcut();
        t2.id = ToolId::new("t2");
        project.tools.push(t2);
        let mut last = profile("o3", "i1", Side::OnLine, 2.0);
        last.tool = ToolId::new("t2");
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::OnLine, 1.0)),
            Operation::Profile(profile("o2", "i2", Side::Inside, 3.0)),
            Operation::Profile(last),
        ];
        let warnings = check(&project, &[]);
        assert!(
            with_code(&warnings, WarningCode::ToolChangeAvoidable).is_empty(),
            "quiet: {warnings:?}"
        );

        let mut disabled = profile("o2", "i2", Side::Inside, 3.0);
        disabled.tool = ToolId::new("t2");
        disabled.enabled = false;
        project.operations = vec![
            Operation::Profile(profile("o1", "i1", Side::OnLine, 1.0)),
            Operation::Profile(disabled),
            Operation::Profile(profile("o3", "i1", Side::OnLine, 2.0)),
        ];
        let warnings = check(&project, &[]);
        assert!(
            with_code(&warnings, WarningCode::ToolChangeAvoidable).is_empty(),
            "a disabled operation does not split a run: {warnings:?}"
        );
    }

    /// #406: a carve's clearing passes are tool runs of their own end
    /// mills, before its V-bit's. A Pocket with T1, then a carve clearing
    /// with T1 and carving with the V-bit T2: T1's runs are adjacent, so no
    /// hint. A carve clearing with T3 before a Pocket with T3: the V-bit
    /// runs between them, so a hint for T3 naming both operations, which
    /// reading each operation's one tool would miss.
    #[test]
    fn clearing_runs_count_for_the_tool_change_hint() {
        let mut project = part_and_hole();
        project.tools.push(tool_v_bit_90());
        let mut t3 = tool_6_35_upcut();
        t3.id = ToolId::new("t3");
        t3.name = "3.175 mm end mill".into();
        t3.diameter_mm = 3.175;
        project.tools.push(t3);
        let clearing = |tool: &str| dc_project::ClearingPass {
            tool: ToolId::new(tool),
            strategy: dc_project::ClearanceStrategy::Offset,
            direction: dc_project::CutDirection::Climb,
            entry: dc_project::Entry::Plunge,
        };
        let carve = |passes: Vec<dc_project::ClearingPass>| VCarveOp {
            id: OperationId::new("o6"),
            targets: vec![InstanceId::new("i1")],
            flat_depth_mm: Some(1.0),
            clearing: passes,
            ..sample_v_carve()
        };
        let pocket_with = |id: &str, tool: &str| PocketOp {
            id: OperationId::new(id),
            tool: ToolId::new(tool),
            ..sample_pocket()
        };

        project.operations = vec![
            Operation::Pocket(pocket_with("o2", "t1")),
            Operation::VCarve(carve(vec![clearing("t1")])),
        ];
        let warnings = check(&project, &[]);
        assert!(
            with_code(&warnings, WarningCode::ToolChangeAvoidable).is_empty(),
            "the Pocket and the clearing run share T1: {warnings:?}"
        );

        project.operations = vec![
            Operation::VCarve(carve(vec![clearing("t3")])),
            Operation::Pocket(pocket_with("o7", "t3")),
        ];
        let warnings = check(&project, &[]);
        let hints = with_code(&warnings, WarningCode::ToolChangeAvoidable);
        assert_eq!(hints.len(), 1, "one hint: {warnings:?}");
        let Warning::ToolChangeAvoidable { tool_id, ops, .. } = hints[0] else {
            panic!("{:?}", hints[0]);
        };
        assert_eq!(tool_id.as_str(), "t3");
        assert_eq!(ops, &[OperationId::new("o6"), OperationId::new("o7")]);
    }

    // Start depth (`docs/specs/phase-3/design.md`, "Start depth,
    // `start_depth_mismatch` and `start_depth_uncleared`"; capability 41).

    /// The sample rectangle `i1` (50 × 30 mm at (10, 10)) with a 10 mm
    /// square `i2` at (20, 20) inside it, the 90° V-bit `t2`, and a V-Carve
    /// `o6` of the square with a 1 mm flat depth (so a 2 mm start depth
    /// counted from the stock top stays within the 3.175 mm cone)
    /// starting `start_depth_mm` below the stock top; before it, when
    /// `pocket_depth_mm` is given, the Pocket `o2` of the rectangle that
    /// deep with the end mill `t1` (which is otherwise left out).
    fn carve_in_pocket(pocket_depth_mm: Option<f64>, start_depth_mm: f64) -> Project {
        let mut project = sample_project();
        project.tools.push(tool_v_bit_90());
        let square = FeatureDefinition {
            id: DefinitionId::new("d2"),
            name: "Square".into(),
            shape: None,
            profiles: vec![Polyline::rect(Point { x: 0.0, y: 0.0 }, 10.0, 10.0)],
            model: None,
        };
        project.definitions.insert(square.id.clone(), square);
        project.instances.push(FeatureInstance {
            id: InstanceId::new("i2"),
            definition: DefinitionId::new("d2"),
            transform: Transform::translate(20.0, 20.0),
            name: "Square".into(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(6.0),
            z_bottom_mm: Some(0.0),
        });
        project.operations.clear();
        match pocket_depth_mm {
            Some(depth_mm) => project.operations.push(Operation::Pocket(PocketOp {
                depth: Some(dc_project::Depth::Mm(depth_mm)),
                ..sample_pocket()
            })),
            // No operation uses the end mill.
            None => project.tools.retain(|t| t.id.as_str() != "t1"),
        }
        project.operations.push(Operation::VCarve(VCarveOp {
            targets: vec![InstanceId::new("i2")],
            flat_depth_mm: Some(1.0),
            start_depth_mm,
            ..sample_v_carve()
        }));
        project
    }

    /// The V-Carve of [`carve_in_pocket`], to edit.
    fn carve_of(project: &mut Project) -> &mut VCarveOp {
        project
            .operations
            .iter_mut()
            .find_map(|op| match op {
                Operation::VCarve(carve) => Some(carve),
                _ => None,
            })
            .expect("the project has a V-Carve")
    }

    /// The Pocket `o2` of [`carve_in_pocket`], to edit.
    fn pocket_of(project: &mut Project) -> &mut PocketOp {
        project
            .operations
            .iter_mut()
            .find_map(|op| match op {
                Operation::Pocket(pocket) if pocket.id.as_str() == "o2" => Some(pocket),
                _ => None,
            })
            .expect("the project has the Pocket o2")
    }

    /// The V-Carve `o6` of `project`, or its Photo V-Carve `o8`.
    fn the_carve(project: &Project) -> &Operation {
        project
            .operations
            .iter()
            .find(|op| matches!(op.id().as_str(), "o6" | "o8"))
            .expect("the project has the V-Carve o6 or the Photo V-Carve o8")
    }

    /// The project of [`carve_in_pocket`] with, in place of its V-Carve,
    /// the sample picture `b1` (40 × 20 mm at (15, 15), inside the
    /// rectangle) and a Photo V-Carve `o8` of it 1 mm deep at most with
    /// the 90° V-bit, starting `start_depth_mm` below the stock top.
    fn photo_in_pocket(pocket_depth_mm: Option<f64>, start_depth_mm: f64) -> Project {
        let mut project = carve_in_pocket(pocket_depth_mm, 0.0);
        project
            .operations
            .retain(|op| !matches!(op, Operation::VCarve(_)));
        project.bitmaps.push(sample_bitmap());
        project
            .operations
            .push(Operation::PhotoVCarve(PhotoVCarveOp {
                max_depth_mm: Some(1.0),
                start_depth_mm,
                ..sample_photo_v_carve()
            }));
        project
    }

    /// The design spec, "Start depth": a Photo V-Carve is a start-plane
    /// operation (sub-phase 3.5, #646), its footprint its picture's
    /// rectangle: a Pocket that holds the footprint at the start depth is
    /// quiet, a shallower one warns `start_depth_mismatch`, and none is
    /// validation's `start_depth_uncleared`, unless vouched for. A Pocket
    /// that holds only part of the picture clears nothing.
    #[test]
    fn photo_footprint_is_checked_too() {
        let project = photo_in_pocket(Some(2.0), 2.0);
        assert_eq!(validate(&project), vec![]);
        assert_eq!(plane_of(&project), Some(("cleared", Some("o2".into()))));
        assert_eq!(check(&project, &[]), vec![]);

        let project = photo_in_pocket(Some(1.0), 2.0);
        assert_eq!(uncleared(&project), vec![]);
        assert_eq!(plane_of(&project), Some(("mismatch", Some("o2".into()))));
        assert_eq!(
            mismatches(&project),
            vec![Warning::StartDepthMismatch {
                op: OperationId::new("o8"),
                cleared_by: OperationId::new("o2"),
                floor: FloorKind::Pocket,
                footprint: StartFootprint::Picture,
                start_depth_mm: 2.0,
                floor_depth_mm: Some(1.0),
            }]
        );
        // #648: the message says what the Pocket holds: the picture.
        let message = mismatches(&project)[0].to_string();
        assert!(
            message.contains("whose area contains its picture's footprint,"),
            "{message}"
        );

        let mut project = photo_in_pocket(None, 2.0);
        assert_eq!(plane_of(&project), Some(("uncleared", None)));
        let errors = uncleared(&project);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].field().as_deref(),
            Some("operations[o8].start_depth_mm")
        );
        assert!(
            errors[0]
                .to_string()
                .contains("contains its picture's footprint"),
            "{}",
            errors[0]
        );
        assert_eq!(check(&project, &[]), vec![]);
        if let Some(Operation::PhotoVCarve(photo)) = project.operations.last_mut() {
            photo.start_plane_cleared_externally = true;
        }
        assert_eq!(plane_of(&project), Some(("cleared_externally", None)));
        assert_eq!(uncleared(&project), vec![]);

        assert_eq!(
            plane_of(&photo_in_pocket(None, 0.0)),
            Some(("stock_top", None))
        );

        // The picture moved to X 45 to 85 crosses the rectangle's edge (60).
        let mut project = photo_in_pocket(Some(2.0), 2.0);
        project.bitmaps[0].x_mm = 45.0;
        assert_eq!(plane_of(&project), Some(("uncleared", None)));
        assert_eq!(uncleared(&project).len(), 1);
        assert_eq!(mismatches(&project), vec![]);
    }

    /// What [`start_plane`] says of the V-Carve `o6`, with the containing
    /// Pocket by id.
    fn plane_of(project: &Project) -> Option<(&'static str, Option<String>)> {
        start_plane(project, the_carve(project)).map(|plane| match plane {
            StartPlane::StockTop => ("stock_top", None),
            StartPlane::Cleared(plane) => ("cleared", Some(plane.by.id().to_string())),
            StartPlane::Mismatch(plane) => ("mismatch", Some(plane.by.id().to_string())),
            StartPlane::ClearedExternally => ("cleared_externally", None),
            StartPlane::Uncleared => ("uncleared", None),
        })
    }

    /// [`check`]'s `start_depth_mismatch` warnings for `project`.
    fn mismatches(project: &Project) -> Vec<Warning> {
        check(project, &[])
            .into_iter()
            .filter(|w| w.code() == WarningCode::StartDepthMismatch)
            .collect()
    }

    /// Validation's `start_depth_uncleared` errors for `project`.
    fn uncleared(project: &Project) -> Vec<Problem> {
        validate(project)
            .into_iter()
            .filter(|p| matches!(p, Problem::StartDepthUncleared { .. }))
            .collect()
    }

    /// Acceptance 53: the carve starts on the floor of a Pocket of the
    /// same depth that runs before it, so nothing is reported.
    #[test]
    fn start_depth_matching_an_earlier_pocket_is_quiet() {
        let project = carve_in_pocket(Some(2.0), 2.0);
        assert_eq!(validate(&project), vec![]);
        assert_eq!(plane_of(&project), Some(("cleared", Some("o2".into()))));
        assert_eq!(check(&project, &[]), vec![]);
        // Within EPS_MM is the same depth.
        let project = carve_in_pocket(Some(2.0 + EPS_MM / 2.0), 2.0);
        assert_eq!(plane_of(&project), Some(("cleared", Some("o2".into()))));
        assert_eq!(mismatches(&project), vec![]);
    }

    /// Security review M2: with no Pocket and a start depth above 0, the
    /// plane is uncleared, which is validation's error
    /// `start_depth_uncleared`, located at the start depth. It is reported
    /// once: `check` adds no warning for it (and `export` never reaches
    /// `check` or the generator past a validation error). From the stock
    /// top nothing needs clearing.
    #[test]
    fn start_depth_without_a_pocket_is_an_error_unless_acknowledged() {
        let mut project = carve_in_pocket(None, 2.0);
        assert_eq!(plane_of(&project), Some(("uncleared", None)));
        let errors = uncleared(&project);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].severity(), Severity::Error);
        assert_eq!(
            errors[0].field().as_deref(),
            Some("operations[o6].start_depth_mm")
        );
        assert_eq!(check(&project, &[]), vec![]);

        carve_of(&mut project).start_plane_cleared_externally = true;
        assert_eq!(plane_of(&project), Some(("cleared_externally", None)));
        assert_eq!(uncleared(&project), vec![]);

        let project = carve_in_pocket(None, 0.0);
        assert_eq!(plane_of(&project), Some(("stock_top", None)));
        assert_eq!(validate(&project), vec![]);
        assert_eq!(check(&project, &[]), vec![]);
    }

    /// The user's word that another program cleared the start plane
    /// silences both the error and the check.
    #[test]
    fn acknowledged_start_depth_is_quiet() {
        let mut project = carve_in_pocket(None, 2.0);
        carve_of(&mut project).start_plane_cleared_externally = true;
        assert_eq!(validate(&project), vec![]);
        assert_eq!(plane_of(&project), Some(("cleared_externally", None)));
        assert_eq!(check(&project, &[]), vec![]);
    }

    /// Acceptance 53: a Pocket shallower than the start depth contains the
    /// carve, so `check` warns `start_depth_mismatch` naming it, with both
    /// depths. A carve from the stock top inside a Pocket warns too; a
    /// disabled carve is not checked.
    #[test]
    fn start_depth_with_a_shallower_pocket_names_it() {
        let project = carve_in_pocket(Some(1.0), 2.0);
        assert_eq!(uncleared(&project), vec![]);
        assert_eq!(plane_of(&project), Some(("mismatch", Some("o2".into()))));
        assert_eq!(
            mismatches(&project),
            vec![Warning::StartDepthMismatch {
                op: OperationId::new("o6"),
                cleared_by: OperationId::new("o2"),
                floor: FloorKind::Pocket,
                footprint: StartFootprint::Targets,
                start_depth_mm: 2.0,
                floor_depth_mm: Some(1.0),
            }]
        );

        let project = carve_in_pocket(Some(1.0), 0.0);
        assert_eq!(
            mismatches(&project),
            vec![Warning::StartDepthMismatch {
                op: OperationId::new("o6"),
                cleared_by: OperationId::new("o2"),
                floor: FloorKind::Pocket,
                footprint: StartFootprint::Targets,
                start_depth_mm: 0.0,
                floor_depth_mm: Some(1.0),
            }]
        );

        let mut project = carve_in_pocket(Some(1.0), 2.0);
        carve_of(&mut project).enabled = false;
        assert_eq!(mismatches(&project), vec![]);
    }

    /// A disabled Pocket clears nothing: the carve's plane is uncleared
    /// (validation's error), not a mismatch with it.
    #[test]
    fn disabled_pocket_does_not_count() {
        let mut project = carve_in_pocket(Some(1.0), 2.0);
        pocket_of(&mut project).enabled = false;
        assert_eq!(plane_of(&project), Some(("uncleared", None)));
        assert_eq!(uncleared(&project).len(), 1);
        assert_eq!(mismatches(&project), vec![]);

        let mut project = carve_in_pocket(Some(2.0), 2.0);
        pocket_of(&mut project).enabled = false;
        assert_eq!(plane_of(&project), Some(("uncleared", None)));

        let mut project = carve_in_pocket(Some(1.0), 0.0);
        pocket_of(&mut project).enabled = false;
        assert_eq!(plane_of(&project), Some(("stock_top", None)));
        assert_eq!(mismatches(&project), vec![]);
    }

    /// Validation and `check` share `dc_project::cleared_start_plane`, so
    /// they agree on every layout: validation reports
    /// `start_depth_uncleared` exactly when [`start_plane`] says
    /// uncleared, and the floor `check` names is the one it finds, a
    /// Pocket's or an earlier V-Carve's flat floor (#426).
    #[test]
    fn validation_and_check_agree_on_the_containing_pocket() {
        let mut cases: Vec<(&str, Project, &str)> = vec![
            ("matching", carve_in_pocket(Some(2.0), 2.0), "cleared"),
            ("shallower", carve_in_pocket(Some(1.0), 2.0), "mismatch"),
            ("deeper", carve_in_pocket(Some(3.0), 2.0), "mismatch"),
            ("none", carve_in_pocket(None, 2.0), "uncleared"),
            ("stock top", carve_in_pocket(None, 0.0), "stock_top"),
            ("top in pocket", carve_in_pocket(Some(1.0), 0.0), "mismatch"),
        ];
        let mut acknowledged = carve_in_pocket(None, 2.0);
        carve_of(&mut acknowledged).start_plane_cleared_externally = true;
        cases.push(("acknowledged", acknowledged, "cleared_externally"));
        let mut disabled = carve_in_pocket(Some(2.0), 2.0);
        pocket_of(&mut disabled).enabled = false;
        cases.push(("disabled", disabled, "uncleared"));
        // The Pocket after the carve does not clear its plane.
        let mut after = carve_in_pocket(Some(2.0), 2.0);
        after.operations.rotate_left(1);
        cases.push(("after", after, "uncleared"));
        // The square straddling the rectangle's right edge (x 60).
        let mut crossing = carve_in_pocket(Some(2.0), 2.0);
        crossing.instances[1].transform = Transform::translate(55.0, 20.0);
        cases.push(("crossing", crossing, "uncleared"));
        // The square outside the rectangle.
        let mut outside = carve_in_pocket(Some(2.0), 2.0);
        outside.instances[1].transform = Transform::translate(70.0, 70.0);
        cases.push(("outside", outside, "uncleared"));
        // Two Pockets contain it: the last one before the carve counts.
        let mut two = carve_in_pocket(Some(1.0), 2.0);
        two.operations.insert(
            1,
            Operation::Pocket(PocketOp {
                id: OperationId::new("o3"),
                depth: Some(dc_project::Depth::Mm(2.0)),
                ..sample_pocket()
            }),
        );
        cases.push(("two", two, "cleared"));
        // An earlier V-Carve `o7` of the rectangle with the same V-bit: its
        // floor (the rectangle inset by its flat depth) holds the square.
        for (name, flat_mm, kind) in [
            ("v-carve floor", 2.0, "cleared"),
            ("shallower v-carve floor", 1.0, "mismatch"),
        ] {
            let mut floored = carve_in_pocket(None, 2.0);
            floored.operations.insert(
                0,
                Operation::VCarve(VCarveOp {
                    id: OperationId::new("o7"),
                    flat_depth_mm: Some(flat_mm),
                    ..sample_v_carve()
                }),
            );
            cases.push((name, floored, kind));
        }
        // #646: a Photo V-Carve's footprint, its picture's rectangle.
        cases.push(("photo matching", photo_in_pocket(Some(2.0), 2.0), "cleared"));
        cases.push((
            "photo shallower",
            photo_in_pocket(Some(1.0), 2.0),
            "mismatch",
        ));
        cases.push(("photo deeper", photo_in_pocket(Some(3.0), 2.0), "mismatch"));
        cases.push(("photo none", photo_in_pocket(None, 2.0), "uncleared"));
        cases.push(("photo stock top", photo_in_pocket(None, 0.0), "stock_top"));
        let mut crossing = photo_in_pocket(Some(2.0), 2.0);
        crossing.bitmaps[0].x_mm = 45.0;
        cases.push(("photo crossing", crossing, "uncleared"));

        for (name, project, expected) in &cases {
            let containing = dc_project::cleared_start_plane(project, the_carve(project))
                .map(|c| c.by.id().to_string());
            let (kind, pocket) = plane_of(project).expect("a V-Carve has a start plane");
            assert_eq!(kind, *expected, "{name}");
            assert_eq!(
                !uncleared(project).is_empty(),
                kind == "uncleared",
                "{name}: validation and check disagree"
            );
            if matches!(kind, "cleared" | "mismatch") {
                assert_eq!(pocket, containing, "{name}");
            } else {
                assert_eq!(containing, None, "{name}");
            }
            let named: Vec<String> = mismatches(project)
                .iter()
                .filter_map(|w| match w {
                    Warning::StartDepthMismatch { cleared_by, .. } => Some(cleared_by.to_string()),
                    _ => None,
                })
                .collect();
            let expected_named: Vec<String> = if kind == "mismatch" {
                containing.into_iter().collect()
            } else {
                Vec::new()
            };
            assert_eq!(named, expected_named, "{name}");
        }
    }

    /// The sample rectangle `i1` with a 3.175 mm hole `i3` at (`x`, 25)
    /// inside it, the 90° V-bit `t2`, and a 6 mm countersink `o3` of the
    /// hole starting `start_depth_mm` below the stock top; before it,
    /// when `pocket_depth_mm` is given, the Pocket `o2` of the rectangle
    /// that deep with the end mill `t1` (which is otherwise left out).
    fn countersink_in_pocket(pocket_depth_mm: Option<f64>, start_depth_mm: f64, x: f64) -> Project {
        let mut project = carve_in_pocket(pocket_depth_mm, 0.0);
        project
            .operations
            .retain(|op| !matches!(op, Operation::VCarve(_)));
        let hole = FeatureDefinition {
            id: DefinitionId::new("d3"),
            name: "Hole".into(),
            shape: None,
            profiles: vec![Polyline::circle(Point { x: 0.0, y: 0.0 }, 3.175 / 2.0)],
            model: None,
        };
        project.definitions.insert(hole.id.clone(), hole);
        project.instances.push(FeatureInstance {
            id: InstanceId::new("i3"),
            definition: DefinitionId::new("d3"),
            transform: Transform::translate(x, 25.0),
            name: "Hole".into(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: Some(6.0),
            z_bottom_mm: Some(0.0),
        });
        project
            .operations
            .push(Operation::Drill(dc_project::DrillOp {
                targets: vec![InstanceId::new("i3")],
                tool: ToolId::new("t2"),
                depth: None,
                cycle: dc_project::DrillCycle::Countersink {
                    diameter_mm: 6.0,
                    start_depth_mm,
                    start_plane_cleared_externally: false,
                },
                ..dc_project::test_support::sample_drill()
            }));
        project
    }

    /// The design spec, "Start depth": the countersink Drill joins the
    /// start-plane operations (sub-phase 3.2), so `check` and validation
    /// treat it as a V-Carve, with the bit's disc at each hole as its
    /// footprint (#425): a Pocket at the start depth clears the plane, one
    /// at another depth is `start_depth_mismatch`, and none is
    /// validation's `start_depth_uncleared`, once, at the countersink's own
    /// start depth, unless vouched for. A Pocket that holds the hole but
    /// not the bit round it clears nothing. A simple Drill has no start
    /// plane.
    #[test]
    fn countersink_start_depth_is_checked_too() {
        let o3 = || OperationId::new("o3");
        let sink = |project: &Project| -> Operation {
            project
                .operations
                .iter()
                .find(|op| op.id() == &o3())
                .cloned()
                .expect("the project has the countersink o3")
        };
        let kind = |project: &Project| {
            start_plane(project, &sink(project)).map(|plane| match plane {
                StartPlane::StockTop => "stock_top",
                StartPlane::Cleared(_) => "cleared",
                StartPlane::Mismatch(_) => "mismatch",
                StartPlane::ClearedExternally => "cleared_externally",
                StartPlane::Uncleared => "uncleared",
            })
        };

        let project = countersink_in_pocket(Some(2.0), 2.0, 35.0);
        assert_eq!(validate(&project), vec![]);
        assert_eq!(kind(&project), Some("cleared"));
        assert_eq!(check(&project, &[]), vec![]);

        for (pocket_mm, start_mm) in [(1.0, 2.0), (1.0, 0.0)] {
            let project = countersink_in_pocket(Some(pocket_mm), start_mm, 35.0);
            assert_eq!(kind(&project), Some("mismatch"), "{pocket_mm} {start_mm}");
            assert_eq!(
                mismatches(&project),
                vec![Warning::StartDepthMismatch {
                    op: o3(),
                    cleared_by: OperationId::new("o2"),
                    floor: FloorKind::Pocket,
                    footprint: StartFootprint::BitAtEachHole,
                    start_depth_mm: start_mm,
                    floor_depth_mm: Some(pocket_mm),
                }]
            );
        }

        let project = countersink_in_pocket(None, 2.0, 35.0);
        assert_eq!(kind(&project), Some("uncleared"));
        let errors = uncleared(&project);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].field().as_deref(),
            Some("operations[o3].cycle.countersink.start_depth_mm")
        );
        assert_eq!(check(&project, &[]), vec![]);

        let mut vouched = countersink_in_pocket(None, 0.1, 35.0);
        if let Some(Operation::Drill(drill)) = vouched.operations.last_mut()
            && let dc_project::DrillCycle::Countersink {
                start_plane_cleared_externally,
                ..
            } = &mut drill.cycle
        {
            *start_plane_cleared_externally = true;
        }
        assert_eq!(kind(&vouched), Some("cleared_externally"));
        assert_eq!(validate(&vouched), vec![]);

        assert_eq!(
            kind(&countersink_in_pocket(None, 0.0, 35.0)),
            Some("stock_top")
        );

        // The hole at x 12 is inside the rectangle (x 10..60), but the
        // 6.35 mm bit round it reaches x 8.8: the Pocket does not hold it.
        let project = countersink_in_pocket(Some(2.0), 2.0, 12.0);
        assert_eq!(kind(&project), Some("uncleared"));
        assert_eq!(uncleared(&project).len(), 1);
        assert_eq!(mismatches(&project), vec![]);

        let mut simple = countersink_in_pocket(Some(2.0), 2.0, 35.0);
        if let Some(Operation::Drill(drill)) = simple.operations.last_mut() {
            drill.cycle = dc_project::DrillCycle::Simple;
            drill.depth = Some(dc_project::Depth::Mm(1.0));
        }
        assert_eq!(kind(&simple), None);
    }

    /// Issue #426: the countersink of [`countersink_in_pocket`] with no
    /// Pocket, `start_depth_mm` down, after a V-Carve `o6` of the sample
    /// rectangle with the same 90° V-bit and a 2.5 mm flat depth from the
    /// stock top, whose floor (the rectangle inset 2.5 mm) holds the
    /// 6.35 mm bit at the hole.
    fn countersink_on_v_carve_floor(start_depth_mm: f64) -> Project {
        let mut project = countersink_in_pocket(None, start_depth_mm, 35.0);
        project.operations.insert(
            0,
            Operation::VCarve(VCarveOp {
                flat_depth_mm: Some(2.5),
                ..sample_v_carve()
            }),
        );
        project
    }

    /// Issue #426: a V-Carve's flat floor that holds a countersink's bit
    /// at every hole clears its start plane at the floor's depth, the
    /// V-Carve's start depth plus its flat depth. At that depth nothing
    /// is reported; at another, `check` warns `start_depth_mismatch`
    /// naming the V-Carve and both depths, and validation reports no
    /// uncleared plane.
    #[test]
    fn countersink_on_a_v_carve_floor_at_another_depth_warns_mismatch() {
        let kind = |project: &Project| {
            let sink = project.operations.last().expect("the countersink");
            start_plane(project, sink).map(|plane| match plane {
                StartPlane::StockTop => "stock_top",
                StartPlane::Cleared(_) => "cleared",
                StartPlane::Mismatch(_) => "mismatch",
                StartPlane::ClearedExternally => "cleared_externally",
                StartPlane::Uncleared => "uncleared",
            })
        };

        let project = countersink_on_v_carve_floor(2.5);
        assert_eq!(kind(&project), Some("cleared"));
        assert_eq!(uncleared(&project), vec![]);
        assert_eq!(check(&project, &[]), vec![]);

        let project = countersink_on_v_carve_floor(2.0);
        assert_eq!(kind(&project), Some("mismatch"));
        assert_eq!(uncleared(&project), vec![]);
        let warnings = mismatches(&project);
        assert_eq!(
            warnings,
            vec![Warning::StartDepthMismatch {
                op: OperationId::new("o3"),
                cleared_by: OperationId::new("o6"),
                floor: FloorKind::VCarve,
                footprint: StartFootprint::BitAtEachHole,
                start_depth_mm: 2.0,
                floor_depth_mm: Some(2.5),
            }]
        );
        let message = warnings[0].to_string();
        assert!(
            message.contains("`o6`, the V-Carve before it whose flat floor contains the whole of its V-bit at each hole,"),
            "{message}"
        );
    }

    /// A 3.175 mm end mill `t3` and a clearing pass with it, as capability
    /// 40 lists one in a carve.
    fn clearing_with_t3(project: &mut Project) -> dc_project::ClearingPass {
        let mut t3 = tool_6_35_upcut();
        t3.id = ToolId::new("t3");
        t3.name = "3.175 mm end mill".into();
        t3.diameter_mm = 3.175;
        project.tools.push(t3);
        dc_project::ClearingPass {
            tool: ToolId::new("t3"),
            strategy: dc_project::ClearanceStrategy::Offset,
            direction: dc_project::CutDirection::Climb,
            entry: dc_project::Entry::Plunge,
        }
    }

    /// The design spec's test plan, "dc-cam — order". The name is from the
    /// first design, where a Pocket naming a carve cleared its floor and
    /// the rule read "the last enabled Pocket earlier in the list (not a
    /// clearing Pocket)". Since capability 40 the clearing passes are
    /// listed in the carve, each a run of its own end mill before the
    /// V-bit's, and the rule is the same: a carve's own clearing pass cuts
    /// its floor, at the start depth plus the flat depth, and is no floor
    /// the carve starts from. So with a pass the start plane is what it is
    /// without one: the stock top, uncleared, or the earlier Pocket's, at
    /// the Pocket's depth. A later countersink reads the carve's flat
    /// floor as the V-Carve's (#426), with or without a pass.
    #[test]
    fn clearing_pockets_are_not_containing_pockets() {
        // The carve's floor is at 0 + 1 mm and 2 + 1 mm in turn.
        for (pocket_depth_mm, start_depth_mm, expected) in [
            (None, 0.0, ("stock_top", None)),
            (None, 2.0, ("uncleared", None)),
            (Some(2.0), 2.0, ("cleared", Some("o2".to_string()))),
            (Some(1.0), 2.0, ("mismatch", Some("o2".to_string()))),
        ] {
            let case = format!("Pocket {pocket_depth_mm:?}, start depth {start_depth_mm}");
            let mut project = carve_in_pocket(pocket_depth_mm, start_depth_mm);
            let without = plane_of(&project);
            let pass = clearing_with_t3(&mut project);
            carve_of(&mut project).clearing = vec![pass];
            assert_eq!(plane_of(&project), Some(expected), "{case}");
            assert_eq!(plane_of(&project), without, "{case}: the pass changes it");
        }

        let mut project = carve_in_pocket(None, 2.0);
        let pass = clearing_with_t3(&mut project);
        carve_of(&mut project).clearing = vec![pass];
        assert_eq!(
            uncleared(&project).len(),
            1,
            "the pass clears no start plane"
        );
        assert_eq!(mismatches(&project), vec![]);

        // The mismatch names the Pocket and its 1 mm, not the pass's 3 mm.
        let mut project = carve_in_pocket(Some(1.0), 2.0);
        let pass = clearing_with_t3(&mut project);
        carve_of(&mut project).clearing = vec![pass];
        assert_eq!(
            mismatches(&project),
            vec![Warning::StartDepthMismatch {
                op: OperationId::new("o6"),
                cleared_by: OperationId::new("o2"),
                floor: FloorKind::Pocket,
                footprint: StartFootprint::Targets,
                start_depth_mm: 2.0,
                floor_depth_mm: Some(1.0),
            }]
        );

        // An earlier carve's floor is the V-Carve's, pass or no pass.
        let mut project = countersink_on_v_carve_floor(2.0);
        let before = mismatches(&project);
        let pass = clearing_with_t3(&mut project);
        carve_of(&mut project).clearing = vec![pass];
        let after = mismatches(&project);
        assert_eq!(after, before);
        assert!(
            matches!(
                after.as_slice(),
                [Warning::StartDepthMismatch {
                    floor: FloorKind::VCarve,
                    ..
                }]
            ),
            "{after:?}"
        );
    }

    /// The design spec, "Start depth": an Inlay is exempt from the
    /// start-plane checks, since the female starts at the stock top and
    /// the male at the plug's own design. The square as an Inlay inside a
    /// Pocket 1 mm deep that runs before it has no start plane, so `check`
    /// warns no `start_depth_mismatch` and validation reports no
    /// `start_depth_uncleared`, with the male board unset and set. The
    /// same square as a V-Carve from the stock top is a mismatch.
    #[test]
    fn inlay_is_exempt() {
        let as_v_carve = carve_in_pocket(Some(1.0), 0.0);
        assert_eq!(mismatches(&as_v_carve).len(), 1, "the V-Carve is checked");

        for thickness_mm in [None, Some(6.0)] {
            let mut project = as_v_carve.clone();
            project
                .operations
                .retain(|op| !matches!(op, Operation::VCarve(_)));
            project
                .operations
                .push(Operation::Inlay(dc_project::InlayOp {
                    targets: vec![InstanceId::new("i2")],
                    male_board: dc_project::MaleBoard {
                        width_mm: None,
                        height_mm: None,
                        thickness_mm,
                    },
                    depth_mm: Some(1.0),
                    glue_gap_mm: Some(0.25),
                    plug_depth_mm: Some(0.5),
                    margin_mm: Some(2.0),
                    ..dc_project::test_support::sample_inlay()
                }));
            let inlay = project.operations.last().expect("the Inlay");
            assert!(
                start_plane(&project, inlay).is_none(),
                "male board {thickness_mm:?}: an Inlay has no start plane"
            );
            assert_eq!(mismatches(&project), vec![], "male board {thickness_mm:?}");
            assert_eq!(uncleared(&project), vec![], "male board {thickness_mm:?}");
        }
    }

    /// Acceptance 202 (two-sided functional spec, capability 165): a
    /// bottom side rough listed before the top side's finish of the
    /// same model warns, on the rough, naming the finish; listed after
    /// it, it does not. With one turn the top is always cut first, so
    /// it is the list's order that is read.
    #[test]
    fn a_bottom_rough_listed_before_the_top_finish_warns() {
        use dc_project::test_support::{sample_surface_finish, sample_surface_rough};
        use dc_project::{Face, Flip, Sides, SurfaceFinishOp, SurfaceRoughOp};
        let rough = |id: &str, face| {
            Operation::SurfaceRough(SurfaceRoughOp {
                id: OperationId::new(id),
                face,
                ..sample_surface_rough()
            })
        };
        let finish = |id: &str, face| {
            Operation::SurfaceFinish(SurfaceFinishOp {
                id: OperationId::new(id),
                face,
                ..sample_surface_finish()
            })
        };
        let mut project = sample_project();
        project.stock.sides = Sides::Two {
            flip: Flip::LeftToRight,
        };
        // The order cut: nothing to say.
        project.operations = vec![
            rough("tr", Face::Top),
            finish("tf", Face::Top),
            rough("br", Face::Bottom),
            finish("bf", Face::Bottom),
        ];
        assert_eq!(sides(&project), []);

        // Both roughs, then both finishes.
        project.operations = vec![
            rough("tr", Face::Top),
            rough("br", Face::Bottom),
            finish("tf", Face::Top),
            finish("bf", Face::Bottom),
        ];
        let warnings = sides(&project);
        // The sample's operations name two models: once for each.
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        for warning in &warnings {
            assert_eq!(warning.code(), WarningCode::SideOrder);
            assert_eq!(warning.op(), Some(&OperationId::new("br")));
            let Warning::SideOrder { rough, finish, .. } = warning else {
                panic!("{warning:?}");
            };
            assert_eq!((rough.as_str(), finish.as_str()), ("br", "tf"));
        }

        // A finish of another model, a disabled one, and a project with
        // one side say nothing.
        let mut other = project.clone();
        if let Some(Operation::SurfaceFinish(finish)) = other.operations.get_mut(2) {
            finish.targets = vec![InstanceId::new("elsewhere")];
        }
        assert_eq!(sides(&other), []);
        let mut disabled = project.clone();
        if let Some(Operation::SurfaceFinish(finish)) = disabled.operations.get_mut(2) {
            finish.enabled = false;
        }
        assert_eq!(sides(&disabled), []);
        project.stock.sides = Sides::One;
        assert_eq!(sides(&project), []);
    }
}
