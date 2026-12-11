// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Changes to a model already in a project (functional spec,
//! capabilities 131 and 132): each a pure function of the project, and
//! each one undo step in the app.
//!
//! Two kinds. A change to **how the model stands** (its units, Up, the
//! flip, a turn; a heightmap's footprint, curve and smoothing) is the
//! model's, so linked copies follow: the outline is made again, and each
//! instance keeps its transform, its top and its Z scale. A change to
//! **how it is placed** (Size, Top, a heightmap's Depth) is one
//! instance's.

use dc_geometry::{EPS_MM, MAX_COORDINATE_MM, Transform};
use dc_import::model::outline_of_rect;
use dc_project::{
    FeatureInstance, InstanceId, MeshModel, MeshUnits, Model, ModelId, ModelShape, Project, Turn,
    UpAxis, round_length_mm,
};

use super::contour::{ContourEdit, Span, change_contour, footprint_outline, invert_contour};
use super::{
    bottom_under, box_of, check_gamma, check_heights, check_smoothing, find, footprint_mm,
    heights_of, instances_of, placed_model, plan_scales, setting, stock_top_mm, stood,
};
use crate::error::JobError;

/// Which of a model's sizes is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeAxis {
    /// Along the model's own X.
    X,
    /// Along the model's own Y.
    Y,
    /// Its height.
    Z,
}

/// Whether a typed size scales the whole model (capability 131).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeLock {
    /// X, Y and Z scale together.
    Locked,
    /// Z is set alone, which is how a relief is made shallower; X or Y
    /// scales the plan, which is never stretched, and leaves Z.
    Unlocked,
}

/// One change to a model ([`edit`]).
#[derive(Debug, Clone, PartialEq)]
pub enum ModelEdit {
    /// A new name, for the model, its definition, and each instance
    /// that still has the model's old name.
    Rename {
        /// The name.
        name: String,
    },
    /// One instance's size along `axis`, mm. The plan is scaled about
    /// the middle of the model's box; the top stays where it is.
    Size {
        /// The instance.
        instance: InstanceId,
        /// The size typed.
        axis: SizeAxis,
        /// Its new value, mm, above 0.
        size_mm: f64,
        /// Whether the other sizes follow.
        lock: SizeLock,
    },
    /// One instance's Top: how far the model's highest point is below
    /// the stock top, mm. The model moves in Z and keeps its height.
    Top {
        /// The instance.
        instance: InstanceId,
        /// The depth, mm; negative stands the model above the stock.
        top_mm: f64,
    },
    /// What a mesh's stored numbers are.
    Units(MeshUnits),
    /// Which of a mesh file's axes is up.
    Up(UpAxis),
    /// Whether a mesh is upside down.
    Flipped(bool),
    /// A mesh's turns about X and about Y, degrees.
    Turn {
        /// About X.
        x_deg: f64,
        /// About Y.
        y_deg: f64,
    },
    /// A heightmap's footprint, mm. A side that is not given follows the
    /// picture's proportions.
    Footprint {
        /// The width.
        width_mm: Option<f64>,
        /// The height.
        height_mm: Option<f64>,
    },
    /// Depth for one instance of a heightmap: the relief's height from
    /// its top to its bottom, mm, above 0. The top stays; the bottom
    /// moves (the maintainer's decision of 2026-12-09, which replaced
    /// White at and Black at with Top, Depth and Invert).
    Depth {
        /// The instance.
        instance: InstanceId,
        /// The relief's height.
        depth_mm: f64,
    },
    /// Turn a heightmap's Invert over: white the low end, or the top
    /// again. The model stays where it is. Which end is white is the
    /// model's, so linked copies follow it.
    Invert,
    /// A heightmap's curve.
    Gamma(f64),
    /// A heightmap's smoothing, pixels.
    Smoothing {
        /// The radius.
        smoothing_px: f64,
    },
    /// The model's Update automatically switch (capability 139): whether
    /// a change of its file is taken without asking while the project is
    /// open in the app.
    Follow(bool),
    /// *Centre in thickness* for one instance of a model in a two-sided
    /// project (two-sided functional spec, capability 158; the
    /// maintainer's decision of 2026-12-07): the model moved in Z,
    /// keeping its height, so that its overall height, from its bottom to
    /// its top, is centred in the stock's thickness, with as much stock
    /// above it as below. A mesh or a heightmap alike.
    CentreInThickness {
        /// The instance.
        instance: InstanceId,
    },
    /// A contour heightmap's own setting (contour heightmap addendum,
    /// capability 174). A custom height typed past the Top or the bottom
    /// moves `instance`'s heights; the rest are the model's, so linked
    /// copies follow.
    Contour {
        /// The instance whose Top and Depth custom heights are read
        /// against.
        instance: InstanceId,
        /// The change.
        change: ContourEdit,
    },
}

/// `project` with `change` made to its model `id`.
///
/// # Errors
///
/// [`JobError::UnknownModel`] when the project has no such model;
/// [`JobError::NotAnInstanceOf`] when a change names an instance that
/// does not place it; [`JobError::ModelKind`] for a mesh's setting on a
/// heightmap or the reverse; [`JobError::ModelSetting`] for a value that
/// cannot be used; [`JobError::ModelWithoutSource`] for Update
/// automatically on a model with no file;
/// [`JobError::ModelNeedsThickness`] for *Centre in thickness* on a
/// stock with no thickness; [`JobError::ModelOutOfRange`] and
/// [`JobError::ModelFlat`] when the result reaches past the coordinate
/// limit or has no height; and whatever reading the model or making its
/// outline fails with.
pub fn edit(project: &Project, id: &ModelId, change: &ModelEdit) -> Result<Project, JobError> {
    find(project, id)?;
    let mut next = project.clone();
    match change {
        ModelEdit::Rename { name } => rename(&mut next, id, name),
        ModelEdit::Size {
            instance,
            axis,
            size_mm,
            lock,
        } => resize(&mut next, id, instance, *axis, *size_mm, *lock)?,
        ModelEdit::Top { instance, top_mm } => {
            let thickness_mm = stock_top_mm(&next);
            if !top_mm.is_finite() {
                return Err(setting("top_mm", *top_mm, "a depth in mm"));
            }
            let name = find(project, id)?.name.clone();
            let instance = instance_mut(&mut next, id, instance)?;
            let (top, bottom) = heights_of(instance)?;
            let z_top_mm = round_length_mm(thickness_mm - top_mm);
            let z_bottom_mm = round_length_mm(z_top_mm - (top - bottom));
            check_heights(&name, z_top_mm, z_bottom_mm)?;
            instance.z_top_mm = Some(z_top_mm);
            instance.z_bottom_mm = Some(z_bottom_mm);
        }
        ModelEdit::Units(units) => restand(&mut next, id, |mesh| mesh.units = *units)?,
        ModelEdit::Up(up) => restand(&mut next, id, |mesh| mesh.up = *up)?,
        ModelEdit::Flipped(flipped) => restand(&mut next, id, |mesh| mesh.flipped = *flipped)?,
        ModelEdit::Turn { x_deg, y_deg } => {
            for (field, value) in [("turn_x_deg", *x_deg), ("turn_y_deg", *y_deg)] {
                if !value.is_finite() {
                    return Err(setting(field, value, "a finite number of degrees"));
                }
            }
            restand(&mut next, id, |mesh| {
                mesh.turn_x_deg = *x_deg;
                mesh.turn_y_deg = *y_deg;
            })?;
        }
        ModelEdit::Footprint {
            width_mm,
            height_mm,
        } if is_contour(project, id) => {
            let contour = contour_mut(&mut next, id)?;
            let (page_w, page_h) = (
                contour.drawing.page_width_mm(),
                contour.drawing.page_height_mm(),
            );
            let (width_mm, height_mm) = match (width_mm, height_mm) {
                (Some(w), Some(h)) => (*w, *h),
                (Some(w), None) => (*w, w * page_h / page_w),
                (None, Some(h)) => (h * page_w / page_h, *h),
                (None, None) => (contour.width_mm, contour.height_mm),
            };
            for (field, mm) in [("width_mm", width_mm), ("height_mm", height_mm)] {
                if !(mm.is_finite() && mm > 0.0 && mm <= MAX_COORDINATE_MM) {
                    return Err(setting(field, mm, "a length above 0"));
                }
            }
            contour.width_mm = round_length_mm(width_mm);
            contour.height_mm = round_length_mm(height_mm);
            reoutline(&mut next, id)?;
        }
        ModelEdit::Footprint {
            width_mm,
            height_mm,
        } => {
            let heightmap = heightmap_mut(&mut next, id)?;
            let header = heightmap.picture.header().map_err(|reason| {
                JobError::Model(dc_project::LoadError::Model {
                    id: id.clone(),
                    reason,
                })
            })?;
            let (width_mm, height_mm) =
                footprint_mm(*width_mm, *height_mm, header.width_px, header.height_px)?;
            heightmap.width_mm = width_mm;
            heightmap.height_mm = height_mm;
            let outline = vec![outline_of_rect(width_mm, height_mm)];
            for definition in next.definitions.values_mut() {
                if definition.model.as_ref() == Some(id) {
                    definition.profiles.clone_from(&outline);
                }
            }
        }
        ModelEdit::Depth { instance, depth_mm } => {
            if !is_contour(project, id) {
                heightmap_mut(&mut next, id)?;
            }
            let name = find(project, id)?.name.clone();
            let instance = instance_mut(&mut next, id, instance)?;
            let (top, _) = heights_of(instance)?;
            let z_bottom_mm = bottom_under(top, *depth_mm)?;
            check_heights(&name, top, z_bottom_mm)?;
            instance.z_bottom_mm = Some(z_bottom_mm);
        }
        ModelEdit::Invert if is_contour(project, id) => {
            invert_contour(contour_mut(&mut next, id)?);
        }
        ModelEdit::Invert => {
            let heightmap = heightmap_mut(&mut next, id)?;
            heightmap.white_is_high = !heightmap.white_is_high;
        }
        ModelEdit::Gamma(gamma) => {
            check_gamma(*gamma)?;
            heightmap_mut(&mut next, id)?.gamma = *gamma;
        }
        ModelEdit::Smoothing { smoothing_px } => {
            check_smoothing(*smoothing_px)?;
            heightmap_mut(&mut next, id)?.smoothing_px = *smoothing_px;
        }
        ModelEdit::CentreInThickness { instance } => {
            centre_in_thickness(&mut next, id, instance)?;
        }
        ModelEdit::Contour { instance, change } => {
            contour_edit(&mut next, id, instance, change)?;
        }
        ModelEdit::Follow(follow) => {
            let model = model_mut(&mut next, id)?;
            let Some(source) = &mut model.source else {
                return Err(JobError::ModelWithoutSource {
                    name: model.name.clone(),
                });
            };
            source.follow = *follow;
        }
    }
    Ok(next)
}

/// [`ModelEdit::CentreInThickness`]: the instance `instance` of model
/// `id` moved in Z so that the stock above it and below it are equal:
/// its bottom at `(T − h) / 2` and its top `h` above that, `h` its
/// height. The heights are not rounded to the six places an edit
/// usually keeps: rounding either would leave the two sides unequal by
/// up to a millionth of a millimetre, or change the model's height
/// (its scale). One already centred within 10⁻⁹ mm is left as it is, so
/// a second centring moves nothing.
///
/// It succeeds whenever the model is no taller than the stock, within
/// [`EPS_MM`], and is refused by name when it is taller
/// ([`JobError::ModelTallerThanStock`]).
fn centre_in_thickness(
    project: &mut Project,
    id: &ModelId,
    instance: &InstanceId,
) -> Result<(), JobError> {
    // Only a stock cut from both sides has two faces to leave stock at.
    Turn::of(project)?;
    let thickness_mm = project
        .stock
        .thickness_mm
        .ok_or(JobError::ModelNeedsThickness)?;
    let name = find(project, id)?.name.clone();
    let placed = instance_mut(project, id, instance)?;
    let (top, bottom) = heights_of(placed)?;
    let height_mm = top - bottom;
    if height_mm > thickness_mm + EPS_MM {
        return Err(JobError::ModelTallerThanStock {
            name,
            height_mm,
            thickness_mm,
        });
    }
    if ((thickness_mm - top) - bottom).abs() <= CENTRED_MM {
        return Ok(());
    }
    let z_bottom_mm = (thickness_mm - height_mm) / 2.0;
    let z_top_mm = z_bottom_mm + height_mm;
    check_heights(&name, z_top_mm, z_bottom_mm)?;
    placed.z_top_mm = Some(z_top_mm);
    placed.z_bottom_mm = Some(z_bottom_mm);
    Ok(())
}

/// How near equal the stock above and below a model must be for it to
/// be centred in the thickness already, mm.
const CENTRED_MM: f64 = 1e-9;

/// `project`, whose stock's thickness was `thickness_before_mm` and is
/// now what it holds, with every model's Top kept (design, "Data model →
/// dc-project": *`SetStock` keeps every model's Top*): both heights of
/// each instance of a model move by what the stock top moved. A stock
/// with no thickness has its top at its bottom, so a
/// model added before the thickness is set rises with the top once it
/// is, and one whose Top was set by hand keeps it.
#[must_use]
pub fn keep_tops(project: &Project, thickness_before_mm: Option<f64>) -> Project {
    let mut next = project.clone();
    let rise_mm = stock_top_mm(project) - thickness_before_mm.unwrap_or(0.0);
    if rise_mm == 0.0 || !rise_mm.is_finite() {
        return next;
    }
    let definitions = &next.definitions;
    for instance in &mut next.instances {
        let places_a_model = definitions
            .get(&instance.definition)
            .is_some_and(|definition| definition.model.is_some());
        if !places_a_model {
            continue;
        }
        if let (Some(top), Some(bottom)) = (instance.z_top_mm, instance.z_bottom_mm) {
            instance.z_top_mm = Some(round_length_mm(top + rise_mm));
            instance.z_bottom_mm = Some(round_length_mm(bottom + rise_mm));
        }
    }
    next
}

/// The model `id` of `project`, to change.
fn model_mut<'a>(project: &'a mut Project, id: &ModelId) -> Result<&'a mut Model, JobError> {
    project
        .models
        .iter_mut()
        .find(|m| m.id == *id)
        .ok_or_else(|| JobError::UnknownModel { id: id.clone() })
}

/// The heightmap the model `id` is, to change.
fn heightmap_mut<'a>(
    project: &'a mut Project,
    id: &ModelId,
) -> Result<&'a mut dc_project::HeightmapModel, JobError> {
    let model = model_mut(project, id)?;
    match &mut model.shape {
        ModelShape::Heightmap(heightmap) => Ok(heightmap),
        ModelShape::Mesh(_) | ModelShape::Contour(_) => Err(JobError::ModelKind {
            name: model.name.clone(),
            wanted: "heightmap",
        }),
    }
}

/// Whether the model `id` of `project` is a contour heightmap.
fn is_contour(project: &Project, id: &ModelId) -> bool {
    project
        .models
        .iter()
        .any(|m| m.id == *id && matches!(m.shape, ModelShape::Contour(_)))
}

/// The contour heightmap the model `id` is, to change.
fn contour_mut<'a>(
    project: &'a mut Project,
    id: &ModelId,
) -> Result<&'a mut dc_project::ContourModel, JobError> {
    let model = model_mut(project, id)?;
    match &mut model.shape {
        ModelShape::Contour(contour) => Ok(contour),
        ModelShape::Mesh(_) | ModelShape::Heightmap(_) => Err(JobError::ModelKind {
            name: model.name.clone(),
            wanted: "contour heightmap",
        }),
    }
}

/// The outline of the contour heightmap `id` made again and stored on
/// every definition that names it.
fn reoutline(project: &mut Project, id: &ModelId) -> Result<(), JobError> {
    let outline = footprint_outline(contour_mut(project, id)?)?;
    for definition in project.definitions.values_mut() {
        if definition.model.as_ref() == Some(id) {
            definition.profiles.clone_from(&outline);
        }
    }
    Ok(())
}

/// [`ModelEdit::Contour`]: `change` made to the contour heightmap `id`,
/// read against `instance`'s Top and Depth, which move when a custom
/// height extends the range.
fn contour_edit(
    project: &mut Project,
    id: &ModelId,
    instance: &InstanceId,
    change: &ContourEdit,
) -> Result<(), JobError> {
    let stock_top = stock_top_mm(project);
    let name = find(project, id)?.name.clone();
    let (top, bottom) = heights_of(instance_mut(project, id, instance)?)?;
    let mut span = Span {
        top_mm: stock_top - top,
        depth_mm: top - bottom,
    };
    let before = span;
    change_contour(contour_mut(project, id)?, &mut span, change)?;
    if change.moves_footprint() {
        reoutline(project, id)?;
    }
    if span != before {
        let z_top_mm = round_length_mm(stock_top - span.top_mm);
        let z_bottom_mm = bottom_under(z_top_mm, span.depth_mm)?;
        check_heights(&name, z_top_mm, z_bottom_mm)?;
        let placed = instance_mut(project, id, instance)?;
        placed.z_top_mm = Some(z_top_mm);
        placed.z_bottom_mm = Some(z_bottom_mm);
    }
    Ok(())
}

/// The instance `instance` of the model `id`, to change.
fn instance_mut<'a>(
    project: &'a mut Project,
    id: &ModelId,
    instance: &InstanceId,
) -> Result<&'a mut FeatureInstance, JobError> {
    if !instances_of(project, id).contains(instance) {
        return Err(JobError::NotAnInstanceOf {
            instance: instance.clone(),
            model: id.clone(),
        });
    }
    project
        .instances
        .iter_mut()
        .find(|i| i.id == *instance)
        .ok_or_else(|| JobError::NotAnInstanceOf {
            instance: instance.clone(),
            model: id.clone(),
        })
}

/// [`ModelEdit::Rename`].
fn rename(project: &mut Project, id: &ModelId, name: &str) {
    let mut old = String::new();
    for model in &mut project.models {
        if model.id == *id {
            old.clone_from(&model.name);
            name.clone_into(&mut model.name);
        }
    }
    let mut definitions = Vec::new();
    for definition in project.definitions.values_mut() {
        if definition.model.as_ref() == Some(id) {
            name.clone_into(&mut definition.name);
            definitions.push(definition.id.clone());
        }
    }
    for instance in &mut project.instances {
        if definitions.contains(&instance.definition) && instance.name == old {
            name.clone_into(&mut instance.name);
        }
    }
}

/// [`ModelEdit::Size`].
fn resize(
    project: &mut Project,
    id: &ModelId,
    instance: &InstanceId,
    axis: SizeAxis,
    size_mm: f64,
    lock: SizeLock,
) -> Result<(), JobError> {
    if !(size_mm.is_finite() && size_mm > 0.0) {
        return Err(setting("size_mm", size_mm, "a length above 0"));
    }
    let (plan, name) = {
        let (_, model) = placed_model(project, instance)?;
        (box_of(model)?.0, model.name.clone())
    };
    let instance = instance_mut(project, id, instance)?;
    let (scale_x, scale_y) = plan_scales(instance.transform);
    let (top, bottom) = heights_of(instance)?;
    let now_mm = match axis {
        SizeAxis::X => plan.width_mm() * scale_x,
        SizeAxis::Y => plan.height_mm() * scale_y,
        SizeAxis::Z => top - bottom,
    };
    if !(now_mm.is_finite() && now_mm > 0.0) {
        return Err(JobError::ModelFlat { name });
    }
    let factor = size_mm / now_mm;
    let (in_plan, in_z) = match (lock, axis) {
        (SizeLock::Locked, _) => (true, true),
        (SizeLock::Unlocked, SizeAxis::Z) => (false, true),
        (SizeLock::Unlocked, SizeAxis::X | SizeAxis::Y) => (true, false),
    };
    if in_plan {
        let middle = instance.transform.apply(dc_geometry::Point::new(
            f64::midpoint(plan.min.x, plan.max.x),
            f64::midpoint(plan.min.y, plan.max.y),
        ));
        let about = Transform::translate(-middle.x, -middle.y)
            .then(Transform::scale(factor, factor))
            .then(Transform::translate(middle.x, middle.y));
        let placed = instance.transform.then(about);
        let within = |v: f64| v.is_finite() && v.abs() <= MAX_COORDINATE_MM;
        let corners = [
            plan.min,
            plan.max,
            dc_geometry::Point::new(plan.min.x, plan.max.y),
            dc_geometry::Point::new(plan.max.x, plan.min.y),
        ];
        if !corners
            .into_iter()
            .map(|corner| placed.apply(corner))
            .all(|p| within(p.x) && within(p.y))
        {
            return Err(JobError::ModelOutOfRange {
                name,
                limit_mm: MAX_COORDINATE_MM,
            });
        }
        instance.transform = placed;
    }
    if in_z {
        let z_bottom_mm = round_length_mm(top - (top - bottom) * factor);
        check_heights(&name, top, z_bottom_mm)?;
        instance.z_bottom_mm = Some(z_bottom_mm);
    }
    Ok(())
}

/// `project` with the height of the model that `instance` places
/// multiplied by `factor`, from its top: what a scale in plan does to a
/// model scaled as a whole (functional spec, capability 131), where
/// [`ModelEdit::Size`] sets one size about the model's own middle.
///
/// # Errors
///
/// [`JobError::NotAModel`] when `instance` places no model,
/// [`JobError::ModelWithoutHeights`] when it lacks a height, and
/// [`JobError::ModelFlat`] or [`JobError::ModelOutOfRange`] for a
/// factor that leaves it no height or takes it past the limit.
pub fn scale_height(
    project: &Project,
    instance: &InstanceId,
    factor: f64,
) -> Result<Project, JobError> {
    let name = placed_model(project, instance)?.1.name.clone();
    if !(factor.is_finite() && factor > 0.0) {
        return Err(JobError::ModelFlat { name });
    }
    let mut next = project.clone();
    let placed = next
        .instances
        .iter_mut()
        .find(|i| i.id == *instance)
        .ok_or_else(|| JobError::NotAModel {
            id: instance.clone(),
        })?;
    let (top, bottom) = heights_of(placed)?;
    let z_bottom_mm = round_length_mm(top - (top - bottom) * factor);
    check_heights(&name, top, z_bottom_mm)?;
    placed.z_bottom_mm = Some(z_bottom_mm);
    Ok(next)
}

/// A mesh stood another way: `change` made to the model `id`, its
/// outline made again and stored on every definition that names it, and
/// each of its instances keeping its transform, its top and its Z scale
/// (the height it has for each millimetre of the model's own).
pub(super) fn restand(
    project: &mut Project,
    id: &ModelId,
    change: impl FnOnce(&mut MeshModel),
) -> Result<(), JobError> {
    let model = model_mut(project, id)?;
    let name = model.name.clone();
    let before_mm = model.natural_height_mm()?;
    let ModelShape::Mesh(mesh) = &mut model.shape else {
        return Err(JobError::ModelKind {
            name,
            wanted: "mesh",
        });
    };
    change(mesh);
    let (local, outline) = stood(&name, &model.shape)?;
    let after_mm = local.bounds().height_mm();
    let placing = instances_of(project, id);
    for definition in project.definitions.values_mut() {
        if definition.model.as_ref() == Some(id) {
            definition.profiles.clone_from(&outline);
        }
    }
    for instance in &mut project.instances {
        if !placing.contains(&instance.id) {
            continue;
        }
        let (top, bottom) = heights_of(instance)?;
        let z_scale = if before_mm > 0.0 {
            (top - bottom) / before_mm
        } else {
            1.0
        };
        let z_bottom_mm = round_length_mm(top - after_mm * z_scale);
        check_heights(&name, top, z_bottom_mm)?;
        instance.z_bottom_mm = Some(z_bottom_mm);
    }
    Ok(())
}
