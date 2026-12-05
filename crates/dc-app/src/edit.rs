// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/store/helpers/profileEdit.ts (applyLineCornerFillet)

//! The commands that change a shape's outline as a whole
//! (`docs/specs/phase-5/design.md`, "Module layout"; functional
//! capabilities 93 to 97): the corners **Shape ▸ Fillet or Chamfer
//! Corners…** cuts, **Offset…**, **Weld**, **Subtract**, **Intersect**
//! and **Join** here; Trim and the corner picking are tools
//! (`dc_app::tool`). Each is a
//! pure function of the project that gives the one command to run, as
//! `dc_app::properties` and `dc_app::shape` do.
//!
//! A shape's outline is read as paths (`paths_of`): its own, where it
//! keeps curves, else each profile exactly. A shape that keeps its sizes
//! is no path until it is converted (capability 84), which cutting a
//! corner of it does in the same step (`editable_paths`).

use std::collections::BTreeSet;

use dc_geometry::{
    BooleanOp, Contour, CornerError, EPS_MM, GeometryError, Path, PathNode, Point, Polyline, Region,
};
use dc_project::{FeatureDefinition, FeatureInstance, InstanceId, Project, Shape, Units};

use crate::command::{Command, Edit, NewShape, copy_name, find_instance};
use crate::error::CommandError;
use crate::strings::{StrKey, Strings};
use crate::units;

/// The paths a definition's outline is: its own, when it keeps curves,
/// else each profile as a path. `None` for a shape that keeps its sizes.
pub(crate) fn paths_of(definition: &FeatureDefinition) -> Option<Vec<Path>> {
    match &definition.shape {
        Some(Shape::Path { paths }) => Some(paths.clone()),
        Some(_) => None,
        None => Some(
            definition
                .profiles
                .iter()
                .map(Path::from_polyline)
                .collect(),
        ),
    }
}

/// The outline `paths` give, flattened to `tolerance_mm`, and the shape
/// that keeps them: the paths where one has a curve, else nothing, since
/// lines and arcs are the outline itself (ADR-0006).
pub(crate) fn outline_of(paths: Vec<Path>, tolerance_mm: f64) -> (Option<Shape>, Vec<Polyline>) {
    let profiles = paths
        .iter()
        .map(|path| path.to_polyline(tolerance_mm))
        .collect();
    let shape = paths
        .iter()
        .any(Path::has_curves)
        .then_some(Shape::Path { paths });
    (shape, profiles)
}

/// Why a corner could not be cut by `cut` of `size_mm`, as the shape is
/// seen (after the maintainer's testing, 2026-11-30): a sentence for the
/// tool bar and the status bar, its lengths in project units with their
/// unit, `scale` times the definition's as the shape is placed.
pub(crate) fn corner_reason(
    strings: &Strings,
    units: Units,
    error: CornerError,
    scale: f64,
    (cut, size_mm): (CornerCut, f64),
) -> String {
    let length = |mm: f64| {
        format!(
            "{} {}",
            units::summary_text(mm, units),
            units::suffix(units)
        )
    };
    match error {
        CornerError::TooLarge { max_mm, sides_mm } => {
            let limit = format!(
                "{} {}",
                units::limit_text(max_mm * scale, units),
                units::suffix(units)
            );
            let key = match cut {
                CornerCut::Fillet => StrKey::CornersReasonFilletTooLarge,
                CornerCut::Chamfer => StrKey::CornersReasonChamferTooLarge,
            };
            strings.fmt(
                key,
                &[
                    ("size", &length(size_mm)),
                    ("first", &length(sides_mm[0] * scale)),
                    ("second", &length(sides_mm[1] * scale)),
                    ("max", &limit),
                ],
            )
        }
        CornerError::OnCurve => strings.get(StrKey::CornersReasonOnCurve).to_owned(),
        CornerError::End => strings.get(StrKey::CornersReasonEnd).to_owned(),
        CornerError::Flat => strings.get(StrKey::CornersReasonFlat).to_owned(),
        CornerError::NotPositive => strings.get(StrKey::CornersReasonNotPositive).to_owned(),
    }
}

/// Whether `corner` can be cut by `cut` of `size_mm`, as its shape is
/// seen; why not when it cannot (the Fillet or Chamfer tool's pick, after
/// the maintainer's testing, 2026-11-30).
pub(crate) fn corner_fit(
    project: &Project,
    strings: &Strings,
    corner: &CornerRef,
    cut: CornerCut,
    size_mm: f64,
) -> Result<(), String> {
    let instance = find_instance(project, &corner.instance).map_err(|e| e.to_string())?;
    let Some(scale) = crate::shape::even_scale(instance.transform) else {
        return Err(CommandError::Stretched {
            name: instance.name.clone(),
        }
        .to_string());
    };
    let paths = project
        .definitions
        .get(&instance.definition)
        .map(editable_paths)
        .unwrap_or_default();
    let Some(path) = paths.get(corner.path) else {
        return Err(strings.get(StrKey::CornersReasonEnd).to_owned());
    };
    let made = match cut {
        CornerCut::Fillet => path.fillet(corner.node, size_mm / scale),
        CornerCut::Chamfer => path.chamfer(corner.node, size_mm / scale),
    };
    made.map(|_| ()).map_err(|error| {
        corner_reason(strings, project.display_units, error, scale, (cut, size_mm))
    })
}

/// A corner of a shape (capability 93): node `node` of outline `path`
/// of shape `instance`, its outlines read as paths: a shape's own, or
/// for one that keeps its sizes, its profiles.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CornerRef {
    /// The shape.
    pub instance: InstanceId,
    /// The outline, an index into the definition's.
    pub path: usize,
    /// The node of that outline.
    pub node: usize,
}

/// How a corner is cut (capability 93).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CornerCut {
    /// Rounded by an arc tangent to both sides, of a radius.
    #[default]
    Fillet,
    /// Cut off straight, an equal distance back along each side.
    Chamfer,
}

/// What [`cut_corners`] makes of the corners it is given.
#[derive(Debug, Clone, PartialEq)]
pub struct CutCorners {
    /// One `SetOutline`, or for several shapes one `Together` of them:
    /// one undo step.
    pub command: Command,
    /// The shapes whose corners are cut, in the order first picked.
    pub shapes: Vec<InstanceId>,
    /// How many corners are cut.
    pub cut: usize,
    /// How many are left as they are.
    pub left: usize,
    /// Why the first of those was left.
    pub reason: Option<String>,
    /// The shapes' outlines as the command leaves them, placed: the
    /// tool's preview.
    pub preview: Vec<Polyline>,
}

/// The outlines of `definition` as paths to edit: its own, or, for a
/// shape that keeps its sizes, its profiles, which it becomes once a
/// corner of it is cut (as a trimmed one does).
pub(crate) fn editable_paths(definition: &FeatureDefinition) -> Vec<Path> {
    paths_of(definition).unwrap_or_else(|| {
        definition
            .profiles
            .iter()
            .map(Path::from_polyline)
            .collect()
    })
}

/// Whether shape `instance`'s outline can be changed: neither it nor a
/// linked copy of it is locked.
pub(crate) fn outline_editable(project: &Project, instance: &FeatureInstance) -> bool {
    !project
        .instances
        .iter()
        .any(|i| i.definition == instance.definition && i.locked)
}

/// Every corner of shape `id` ([`Path::is_corner`]), in path and node
/// order.
///
/// # Errors
///
/// [`CommandError::UnknownInstance`] for a shape the project does not
/// have.
pub fn corners_of(project: &Project, id: &InstanceId) -> Result<Vec<CornerRef>, CommandError> {
    let instance = find_instance(project, id)?;
    let paths = project
        .definitions
        .get(&instance.definition)
        .map(editable_paths)
        .unwrap_or_default();
    Ok(paths
        .iter()
        .enumerate()
        .flat_map(|(path, p)| {
            (0..p.nodes().len())
                .filter(|node| p.is_corner(*node))
                .map(move |node| CornerRef {
                    instance: id.clone(),
                    path,
                    node,
                })
        })
        .collect())
}

/// `corners` cut by `size_mm`, as the shapes are placed (capability 93,
/// the Fillet or Chamfer tool): each rounded by an arc of that radius,
/// or cut back that far along both sides, a line or an arc (an arc's
/// distance along it, its circle kept). A corner that cannot take it
/// (a side too short, a side that is a curve, a shape stretched
/// unevenly) is left as it is and counted, with the reason
/// for the first. A shape that keeps its sizes becomes a plain path in
/// the same step, as a trimmed one does; a linked copy follows, the
/// edit being its definition's, as a node edit is. Corners of two copies
/// of one definition are one corner.
///
/// # Errors
///
/// [`CommandError::NothingSelected`] for no corners;
/// [`CommandError::UnknownInstance`] for a shape the project does not
/// have; [`CommandError::NotAQuantity`] with the reason when the size is
/// not above 0, or no corner can take it.
pub fn cut_corners(
    project: &Project,
    strings: &Strings,
    corners: &[CornerRef],
    cut: CornerCut,
    size_mm: f64,
) -> Result<CutCorners, CommandError> {
    let units = project.display_units;
    let refused = |reason: String| CommandError::NotAQuantity {
        text: units::field_text(size_mm, units),
        reason,
    };
    if corners.is_empty() {
        return Err(CommandError::NothingSelected);
    }
    if !(size_mm.is_finite() && size_mm > 0.0) {
        return Err(refused(
            strings.get(StrKey::DrawProblemNotPositive).to_owned(),
        ));
    }
    // By definition, in the order first picked: the shape picked first
    // is the one the edit is made through.
    let mut shapes: Vec<(&FeatureInstance, BTreeSet<(usize, usize)>)> = Vec::new();
    for corner in corners {
        let instance = find_instance(project, &corner.instance)?;
        let at = (corner.path, corner.node);
        match shapes
            .iter_mut()
            .find(|(i, _)| i.definition == instance.definition)
        {
            Some((_, nodes)) => {
                nodes.insert(at);
            }
            None => shapes.push((instance, BTreeSet::from([at]))),
        }
    }
    let tolerance_mm = project.flatten_tolerance_mm;
    let mut steps = Vec::new();
    let mut ids = Vec::new();
    let mut preview = Vec::new();
    let (mut total, mut left) = (0, 0);
    let mut reason: Option<String> = None;
    for (instance, nodes) in shapes {
        let Some(definition) = project.definitions.get(&instance.definition) else {
            continue;
        };
        // The size is the one seen: as the shape is placed.
        let Some(scale) = crate::shape::even_scale(instance.transform) else {
            left += nodes.len();
            reason.get_or_insert_with(|| {
                CommandError::Stretched {
                    name: instance.name.clone(),
                }
                .to_string()
            });
            continue;
        };
        let mut paths = editable_paths(definition);
        let picked: Vec<(usize, usize, Option<Point>)> = nodes
            .iter()
            .rev()
            .map(|&(path, node)| {
                let at = paths
                    .get(path)
                    .and_then(|p| p.nodes().get(node))
                    .map(PathNode::point);
                (path, node, at)
            })
            .collect();
        let mut count = 0;
        // From each path's last node back: a cut corner is two nodes. A
        // side that runs on across a closed path's start drops nodes
        // before the others, which are found where they are: a cut
        // never moves another corner.
        for (path, node, at) in picked {
            let node = paths
                .get(path)
                .and_then(|p| node_at(p, node, at))
                .unwrap_or(node);
            let made = paths.get(path).map(|p| match cut {
                CornerCut::Fillet => p.fillet(node, size_mm / scale),
                CornerCut::Chamfer => p.chamfer(node, size_mm / scale),
            });
            match (made, paths.get_mut(path)) {
                (Some(Ok(done)), Some(slot)) => {
                    *slot = done;
                    count += 1;
                }
                (Some(Err(error)), _) => {
                    left += 1;
                    reason.get_or_insert_with(|| {
                        corner_reason(strings, units, error, scale, (cut, size_mm))
                    });
                }
                _ => left += 1,
            }
        }
        if count == 0 {
            continue;
        }
        let (shape, profiles) = outline_of(paths, tolerance_mm);
        preview.extend(
            profiles
                .iter()
                .filter_map(|profile| instance.transform.apply_polyline(profile).ok()),
        );
        total += count;
        ids.push(instance.id.clone());
        steps.push(Command::SetOutline {
            instance: instance.id.clone(),
            shape,
            profiles,
            what: match cut {
                CornerCut::Fillet => Edit::Fillet { count },
                CornerCut::Chamfer => Edit::Chamfer { count },
            },
        });
    }
    if steps.len() <= 1 {
        let Some(command) = steps.pop() else {
            return Err(refused(reason.unwrap_or_else(|| {
                strings.get(StrKey::NodeRefusedNoCorner).to_owned()
            })));
        };
        return Ok(CutCorners {
            command,
            shapes: ids,
            cut: total,
            left,
            reason,
            preview,
        });
    }
    Ok(CutCorners {
        command: Command::Together {
            verb: match cut {
                CornerCut::Fillet => StrKey::CommandLabelFilletShapes,
                CornerCut::Chamfer => StrKey::CommandLabelChamferShapes,
            },
            instances: ids.clone(),
            bitmaps: Vec::new(),
            steps,
        },
        shapes: ids,
        cut: total,
        left,
        reason,
        preview,
    })
}

/// The node of `path` at `at`: `node` while it is still there, else the
/// one now at that point; `None` when none is.
fn node_at(path: &Path, node: usize, at: Option<Point>) -> Option<usize> {
    let at = at?;
    let here = |n: &PathNode| n.point().distance_to(at) <= EPS_MM;
    if path.nodes().get(node).is_some_and(here) {
        return Some(node);
    }
    path.nodes().iter().position(here)
}

/// Why the commands that change a shape's outline are off for the
/// selection `ids` (phase 7 functional spec, capability 154): one of
/// them is a model, which cannot be node-edited, joined, offset,
/// filleted or used in a boolean. `None` when none is. The window shows
/// it on each such command, disabled; the commands themselves refuse
/// with the same words ([`CommandError::ModelShape`]).
#[must_use]
pub fn model_refusal(project: &Project, strings: &Strings, ids: &[InstanceId]) -> Option<String> {
    let dc_project::Problem::ModelInShapeCommand { name, .. } =
        crate::command::model_among(project, ids, "")?
    else {
        return None;
    };
    Some(strings.fmt(StrKey::EditRefusedModel, &[("name", &name)]))
}

/// **Shape ▸ Fillet Corners…** on shape `id` with the radius typed as
/// `text`: every corner between two straight sides that can take the
/// radius is rounded, the way an inside pocket is prepared for a round
/// tool ([`cut_corners`] on [`corners_of`] the shape). A shape that
/// keeps its sizes becomes a plain path in the same step. One
/// `SetOutline`.
///
/// # Errors
///
/// [`CommandError::NotAQuantity`] when the text is no length above 0,
/// and when no corner can take the radius, with the reason.
pub fn fillet_corners(
    project: &Project,
    strings: &Strings,
    id: &InstanceId,
    text: &str,
) -> Result<Command, CommandError> {
    let radius_mm = units::parse_length_mm(text, project.display_units)?;
    let corners = corners_of(project, id)?;
    if corners.is_empty() {
        return Err(CommandError::NotAQuantity {
            text: text.trim().to_owned(),
            reason: strings.get(StrKey::NodeRefusedNoCorner).to_owned(),
        });
    }
    cut_corners(project, strings, &corners, CornerCut::Fillet, radius_mm).map(|made| made.command)
}

/// Which side of an outline an offset is made on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OffsetSide {
    /// Outside a closed outline; left of an open path's direction.
    #[default]
    Outward,
    /// Inside a closed outline; right of an open path's direction.
    Inward,
    /// Both.
    Both,
}

/// What **Shape ▸ Offset…** asks for (capability 94).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offset {
    /// How far from the outline, mm, as the shape is placed; above 0.
    pub distance_mm: f64,
    /// Which side.
    pub side: OffsetSide,
    /// Whether the shape offset stays.
    pub keep_original: bool,
}

/// The command an offset makes, and the shapes it made nothing of.
#[derive(Debug, Clone, PartialEq)]
pub struct Offsets {
    /// One `ReplaceShapes`: a new path beside, or in place of, each shape
    /// that has an offset.
    pub command: Command,
    /// The shapes whose offset vanished (inward by more than half their
    /// width), by name.
    pub vanished: Vec<String>,
}

/// A definition's closed outlines as the regions they enclose, holes
/// known as holes; `None` when they cross each other or themselves.
fn regions(profiles: &[Polyline]) -> Option<Vec<Region>> {
    let contours: Vec<Contour> = profiles
        .iter()
        .filter(|profile| profile.is_closed())
        .map(|profile| Contour::new(profile.clone()))
        .collect::<Result<_, _>>()
        .ok()?;
    dc_geometry::nest(contours).ok().map(|(regions, _)| regions)
}

/// The offsets of `profiles`, a definition's outlines, by `distance_mm`
/// in definition space on `side`: a closed outline grown or shrunk with
/// its holes the other way, arcs kept and outside corners rounded
/// (`dc_geometry::offset`, the engine's own); an open path moved to its
/// left or its right.
fn offset_profiles(profiles: &[Polyline], distance_mm: f64, side: OffsetSide) -> Vec<Polyline> {
    let signs: &[f64] = match side {
        OffsetSide::Outward => &[1.0],
        OffsetSide::Inward => &[-1.0],
        OffsetSide::Both => &[1.0, -1.0],
    };
    let mut out = Vec::new();
    let closed = regions(profiles);
    for sign in signs {
        let delta = sign * distance_mm;
        if let Some(closed) = &closed {
            for region in closed {
                // The outline moves away from the material it bounds, or
                // into it; a hole's edge moves the same way through the
                // material, which is the other way for the hole.
                let outer = dc_geometry::offset(region.outer(), delta);
                out.extend(outer.into_iter().map(Contour::into_polyline));
                for hole in region.holes() {
                    let moved = dc_geometry::offset(hole, -delta);
                    out.extend(moved.into_iter().map(Contour::into_polyline));
                }
            }
        }
        for open in profiles.iter().filter(|profile| !profile.is_closed()) {
            out.extend(dc_geometry::offset_open(open, delta));
        }
    }
    out
}

/// A name for a shape made from `instance`: its name and `suffix`
/// (*Plate offset*), or the next copy of that when it is taken.
fn derived_name(strings: &Strings, taken: &[String], name: &str, suffix: StrKey) -> String {
    let derived = strings.fmt(suffix, &[("name", name)]);
    if taken.iter().any(|t| t == &derived) {
        let taken: Vec<&str> = taken.iter().map(String::as_str).collect();
        copy_name(&taken, &derived)
    } else {
        derived
    }
}

/// The offsets of shapes `ids` as [`offset`] would make them, in project
/// space: the popover's preview. Empty for a distance that is not above
/// 0.
#[must_use]
pub fn offset_outlines(project: &Project, ids: &[InstanceId], offset: &Offset) -> Vec<Polyline> {
    if !(offset.distance_mm.is_finite() && offset.distance_mm > 0.0) {
        return Vec::new();
    }
    ids.iter()
        .filter_map(|id| find_instance(project, id).ok())
        .flat_map(|instance| {
            let scale = crate::shape::even_scale(instance.transform);
            let profiles = project
                .definitions
                .get(&instance.definition)
                .map(|definition| definition.profiles.as_slice())
                .unwrap_or_default();
            scale
                .map(|scale| offset_profiles(profiles, offset.distance_mm / scale, offset.side))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|outline| instance.transform.apply_polyline(&outline).ok())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// **Shape ▸ Offset…** on shapes `ids` (capability 94): each offset by
/// itself, the result a new plain path named `<name> offset`, placed as
/// its source is, beside it or, with `keep_original` off, in its place
/// with what cut it.
///
/// # Errors
///
/// [`CommandError::NothingSelected`] for no shapes;
/// [`CommandError::InvalidValue`] for a distance that is not above 0;
/// [`CommandError::Stretched`] for a shape whose placement is not an even
/// scale; [`CommandError::NotAQuantity`] with the reason when every
/// offset vanishes.
pub fn offset(
    project: &Project,
    strings: &Strings,
    ids: &[InstanceId],
    offset: &Offset,
) -> Result<Offsets, CommandError> {
    if ids.is_empty() {
        return Err(CommandError::NothingSelected);
    }
    if !(offset.distance_mm.is_finite() && offset.distance_mm > 0.0) {
        return Err(CommandError::InvalidValue {
            field: "distance",
            value: offset.distance_mm,
        });
    }
    let mut taken: Vec<String> = project.instances.iter().map(|i| i.name.clone()).collect();
    let mut made = Vec::new();
    let mut from = Vec::new();
    let mut inherit = Vec::new();
    let mut vanished = Vec::new();
    for id in ids {
        let instance = find_instance(project, id)?;
        let scale = crate::shape::even_scale(instance.transform).ok_or_else(|| {
            CommandError::Stretched {
                name: instance.name.clone(),
            }
        })?;
        let profiles = project
            .definitions
            .get(&instance.definition)
            .map(|definition| definition.profiles.as_slice())
            .unwrap_or_default();
        let outlines = offset_profiles(profiles, offset.distance_mm / scale, offset.side);
        if outlines.is_empty() {
            vanished.push(instance.name.clone());
            continue;
        }
        let name = derived_name(strings, &taken, &instance.name, StrKey::EditNameOffset);
        taken.push(name.clone());
        inherit.push((id.clone(), made.len()));
        from.push(id.clone());
        made.push(derived(instance, name, outlines));
    }
    if made.is_empty() {
        let units = project.display_units;
        return Err(CommandError::NotAQuantity {
            text: units::field_text(offset.distance_mm, units),
            reason: strings.fmt(
                StrKey::EditRefusedOffsetNothing,
                &[("names", &vanished.join(", "))],
            ),
        });
    }
    Ok(Offsets {
        command: Command::ReplaceShapes {
            from,
            keep: offset.keep_original,
            add: made,
            inherit,
            what: Edit::Offset,
        },
        vanished,
    })
}

/// A plain path made from `instance`: placed, filed and marked as it is.
fn derived(instance: &FeatureInstance, name: String, profiles: Vec<Polyline>) -> NewShape {
    NewShape {
        name,
        shape: None,
        profiles,
        transform: instance.transform,
        construction: instance.construction,
        group: instance.group.clone(),
    }
}

/// What **Shape ▸ Weld**, **Subtract** and **Intersect** make of two or
/// more closed shapes (capability 95).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boolean {
    /// Their union, one shape.
    Weld,
    /// The first less every other.
    Subtract,
    /// What all of them share.
    Intersect,
}

/// The area shape `instance` encloses, in project space.
fn placed_regions(
    project: &Project,
    strings: &Strings,
    instance: &FeatureInstance,
) -> Result<Vec<Region>, CommandError> {
    let not_closed = || CommandError::NotAQuantity {
        text: instance.name.clone(),
        reason: strings.fmt(StrKey::EditRefusedNotClosed, &[("name", &instance.name)]),
    };
    let profiles = project
        .definitions
        .get(&instance.definition)
        .map(|definition| definition.profiles.as_slice())
        .unwrap_or_default();
    if profiles.is_empty() || profiles.iter().any(|profile| !profile.is_closed()) {
        return Err(not_closed());
    }
    let placed: Vec<Polyline> = profiles
        .iter()
        .map(|profile| instance.transform.apply_polyline(profile))
        .collect::<Result<_, _>>()?;
    regions(&placed)
        .filter(|r| !r.is_empty())
        .ok_or_else(not_closed)
}

/// **Shape ▸ Weld**, **Subtract** or **Intersect** on shapes `ids`, in
/// the order they were selected: the originals are replaced by the one
/// result, a plain path named for the first (`<name> weld`), placed as
/// the first is, with holes where the result has holes, and what cut the
/// first cuts it. Curved edges keep their arcs, on their source's centre
/// and radius ([`dc_geometry::boolean_keeping_arcs`]); where the first
/// shape is placed stretched unevenly, which no arc survives, they are
/// straight segments within the project's flatten tolerance.
///
/// With `keep_tools` (**Shape ▸ Keep Tool Shapes**, after the
/// maintainer's request of 2026-11-29) only the first is replaced: the
/// others, the tools, stay where they are, unchanged, with what cuts
/// them. The undo step is named as it is without.
///
/// # Errors
///
/// [`CommandError::NotAQuantity`] with the reason: fewer than two
/// shapes, one that is not closed, or a result of nothing (no overlap to
/// intersect, a first shape wholly taken away).
pub fn boolean(
    project: &Project,
    strings: &Strings,
    ids: &[InstanceId],
    op: Boolean,
    keep_tools: bool,
) -> Result<Command, CommandError> {
    let refused = |key: StrKey| CommandError::NotAQuantity {
        text: String::new(),
        reason: strings.get(key).to_owned(),
    };
    let [first_id, rest @ ..] = ids else {
        return Err(refused(StrKey::EditRefusedTwoShapes));
    };
    if rest.is_empty() {
        return Err(refused(StrKey::EditRefusedTwoShapes));
    }
    let first = find_instance(project, first_id)?;
    let tolerance_mm = project.flatten_tolerance_mm;
    let mut result = placed_regions(project, strings, first)?;
    for id in rest {
        let other = placed_regions(project, strings, find_instance(project, id)?)?;
        let engine = match op {
            Boolean::Weld => BooleanOp::Union,
            Boolean::Subtract => BooleanOp::Difference,
            Boolean::Intersect => BooleanOp::Intersection,
        };
        result = dc_geometry::boolean_keeping_arcs(&result, &other, engine, tolerance_mm);
    }
    if result.is_empty() {
        return Err(refused(match op {
            Boolean::Intersect => StrKey::EditRefusedNoOverlap,
            Boolean::Weld | Boolean::Subtract => StrKey::EditRefusedNothingLeft,
        }));
    }
    // Back into the first shape's own space, where the result is placed.
    let to_definition = first
        .transform
        .inverse()
        .ok_or(CommandError::SingularTransform)?;
    // An arc does not survive an uneven stretch: under one, the outline
    // goes back as straight segments within the tolerance, as every
    // result did before booleans kept arcs.
    let back = |outline: &Polyline| match to_definition.apply_polyline(outline) {
        Err(GeometryError::ArcUnderNonUniformTransform) => {
            to_definition.apply_polyline(&outline.with_arcs_flattened(tolerance_mm))
        }
        placed => placed,
    };
    let mut profiles = Vec::new();
    for region in &result {
        profiles.push(back(region.outer().polyline())?);
        for hole in region.holes() {
            profiles.push(back(hole.polyline())?);
        }
    }
    let (suffix, what, verb) = match op {
        Boolean::Weld => (StrKey::EditNameWeld, Edit::Weld, StrKey::CommandLabelWeld),
        Boolean::Subtract => (
            StrKey::EditNameSubtract,
            Edit::Subtract,
            StrKey::CommandLabelSubtract,
        ),
        Boolean::Intersect => (
            StrKey::EditNameIntersect,
            Edit::Intersect,
            StrKey::CommandLabelIntersect,
        ),
    };
    let taken: Vec<String> = project.instances.iter().map(|i| i.name.clone()).collect();
    let name = derived_name(strings, &taken, &first.name, suffix);
    let replace = |from: Vec<InstanceId>| Command::ReplaceShapes {
        from,
        keep: false,
        add: vec![derived(first, name.clone(), profiles.clone())],
        inherit: vec![(first_id.clone(), 0)],
        what,
    };
    if !keep_tools {
        return Ok(replace(ids.to_vec()));
    }
    // The first alone is replaced; the step is still named for every
    // shape it was made from, as it is when they all go.
    Ok(Command::Together {
        verb,
        instances: ids.to_vec(),
        bitmaps: Vec::new(),
        steps: vec![replace(vec![first_id.clone()])],
    })
}

/// **Shape ▸ Repair Outline** on shapes `ids` (the maintainer's testing,
/// 2026-11-29): each closed outline that a cut cannot use is made one it
/// can. An outline whose end is within the project's flatten tolerance
/// of its start is closed on it, and its spikes within the tolerance go
/// (`Polyline::without_spikes`), as a drawing is now imported; one that
/// still crosses itself is untangled into the simple outlines it
/// encloses, even-odd as the shape's outlines are read, and its arcs
/// flattened within the tolerance. Each shape keeps its name and place,
/// and what cut it cuts it. Open outlines are left as they are.
///
/// # Errors
///
/// [`CommandError::NothingSelected`] for no shapes, and
/// [`CommandError::NotAQuantity`] with the reason when no selected
/// outline needs repair.
pub fn repair(
    project: &Project,
    strings: &Strings,
    ids: &[InstanceId],
) -> Result<Command, CommandError> {
    if ids.is_empty() {
        return Err(CommandError::NothingSelected);
    }
    let tolerance_mm = project.flatten_tolerance_mm;
    let mut add = Vec::new();
    let mut inherit = Vec::new();
    let mut from = Vec::new();
    for id in ids {
        let instance = find_instance(project, id)?;
        let profiles = project
            .definitions
            .get(&instance.definition)
            .map(|definition| definition.profiles.as_slice())
            .unwrap_or_default();
        let Some(repaired) = repaired_profiles(profiles, tolerance_mm) else {
            continue;
        };
        inherit.push((id.clone(), add.len()));
        from.push(id.clone());
        add.push(derived(instance, instance.name.clone(), repaired));
    }
    if add.is_empty() {
        return Err(CommandError::NotAQuantity {
            text: String::new(),
            reason: strings.get(StrKey::EditRefusedRepairNothing).to_owned(),
        });
    }
    Ok(Command::ReplaceShapes {
        from,
        keep: false,
        add,
        inherit,
        what: Edit::Repair,
    })
}

/// `profiles` repaired as [`repair`] says, or `None` when every closed one
/// is a contour already.
fn repaired_profiles(profiles: &[Polyline], tolerance_mm: f64) -> Option<Vec<Polyline>> {
    let mut changed = false;
    let mut tidied = Vec::with_capacity(profiles.len());
    for profile in profiles {
        if !profile.is_closed() {
            tidied.push(profile.clone());
            continue;
        }
        let closed = closed_on_start(profile, tolerance_mm).without_spikes(tolerance_mm);
        changed |= closed != *profile;
        tidied.push(closed);
    }
    let crossing = tidied
        .iter()
        .any(|p| p.is_closed() && Contour::new(p.clone()).is_err());
    if !changed && !crossing {
        return None;
    }
    if !crossing {
        return Some(tidied);
    }
    let (closed, open): (Vec<Polyline>, Vec<Polyline>) =
        tidied.into_iter().partition(Polyline::is_closed);
    let mut out = Vec::new();
    for region in dc_geometry::resolve_fill(&closed, dc_geometry::FillRule::EvenOdd, tolerance_mm) {
        out.push(region.outer().polyline().clone());
        out.extend(region.holes().iter().map(|hole| hole.polyline().clone()));
    }
    out.extend(open);
    Some(out)
}

/// Closed `profile` without a last vertex within `tolerance_mm` of its
/// first: it ends on its first, the last segment's bulge kept.
fn closed_on_start(profile: &Polyline, tolerance_mm: f64) -> Polyline {
    let vertices = profile.vertices();
    match vertices {
        [first, .., before, last]
            if vertices.len() > 3 && last.point().distance_to(first.point()) <= tolerance_mm =>
        {
            let mut kept: Vec<_> = vertices.iter().take(vertices.len() - 1).copied().collect();
            if let Some(end) = kept.last_mut() {
                // The segment to the dropped vertex now closes the outline.
                end.bulge = before.bulge;
            }
            Polyline::new(kept, true)
        }
        _ => profile.clone(),
    }
}

/// How near two ends must be for **Shape ▸ Join** to join them, mm, until
/// another is typed (capability 97).
pub const JOIN_TOLERANCE_MM: f64 = 0.1;

/// The command a join makes, and how many of the selected shapes it left
/// as they were.
#[derive(Debug, Clone, PartialEq)]
pub struct Joins {
    /// One `ReplaceShapes`: each chain of paths one shape, named, placed
    /// and cut as the first of them was.
    pub command: Command,
    /// The selected shapes that reached nothing, or are no single open
    /// path of their own: left alone, to be counted in the status bar.
    pub alone: usize,
}

/// **Shape ▸ Join** on shapes `ids` (capability 97): the open paths among
/// them whose ends meet, or lie within `tolerance_mm` as they are placed,
/// become one path, end to end, a straight segment bridging any gap; a
/// chain whose two ends meet closes. A shape takes part when it is one
/// open outline of its own, with no linked copy.
///
/// # Errors
///
/// [`CommandError::NothingSelected`] for no shapes;
/// [`CommandError::NotAQuantity`] with the reason when no two ends are
/// within the tolerance.
pub fn join(
    project: &Project,
    strings: &Strings,
    ids: &[InstanceId],
    tolerance_mm: f64,
) -> Result<Joins, CommandError> {
    if ids.is_empty() {
        return Err(CommandError::NothingSelected);
    }
    // The shapes that can take part, each with its outline as placed.
    let mut members: Vec<(&FeatureInstance, Polyline)> = Vec::new();
    for id in ids {
        let instance = find_instance(project, id)?;
        let Some(definition) = project.definitions.get(&instance.definition) else {
            continue;
        };
        let linked = project
            .instances
            .iter()
            .filter(|i| i.definition == instance.definition)
            .count()
            > 1;
        if let [outline] = definition.profiles.as_slice()
            && !outline.is_closed()
            && !linked
            && !instance.locked
            && let Ok(placed) = instance.transform.apply_polyline(outline)
        {
            members.push((instance, placed));
        }
    }
    let placed: Vec<Polyline> = members.iter().map(|(_, outline)| outline.clone()).collect();
    let joined = dc_geometry::join_open(&placed, tolerance_mm);
    let mut from = Vec::new();
    let mut made = Vec::new();
    let mut inherit = Vec::new();
    for chain in &joined.chains {
        let Some((first, _)) = chain.from.first().and_then(|index| members.get(*index)) else {
            continue;
        };
        // The chain in its first path's own space, placed as that is.
        let Some(to_definition) = first.transform.inverse() else {
            continue;
        };
        let outline = to_definition.apply_polyline(&chain.outline)?;
        inherit.push((first.id.clone(), made.len()));
        made.push(derived(first, first.name.clone(), vec![outline]));
        from.extend(
            chain
                .from
                .iter()
                .filter_map(|index| members.get(*index))
                .map(|(instance, _)| instance.id.clone()),
        );
    }
    if made.is_empty() {
        let units = project.display_units;
        return Err(CommandError::NotAQuantity {
            text: units::field_text(tolerance_mm, units),
            reason: strings.fmt(
                StrKey::EditRefusedJoinNothing,
                &[("tolerance", &units::field_text(tolerance_mm, units))],
            ),
        });
    }
    let alone = ids.len() - from.len();
    Ok(Joins {
        command: Command::ReplaceShapes {
            from,
            keep: false,
            add: made,
            inherit,
            what: Edit::Join,
        },
        alone,
    })
}
