// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The generated reliefs of the both-ways and carved-inlay addendum
//! (`docs/specs/phase-7/both-ways-and-carved-inlay.md`, "Time saved"
//! and "Acceptance tests"): the **dome**, `hemisphere(30.0, 48, 12)`
//! 60 mm across and 30 mm high, and the **lens**, the same hemisphere
//! scaled to 8 mm high; each with its top at the stock top, a Surface
//! Rough and a Parallel Surface Finish naming it. Generated shapes
//! only: no file of anyone's is read.

use std::f64::consts::PI;
use std::sync::Arc;

use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Polyline, Transform, Vertex};
use dc_project::test_support::{
    sample_project, sample_surface_finish, sample_surface_rough, tool_6_35_upcut, tool_ball_3_175,
    tool_tbn_fine, tool_v_bit_90,
};
use dc_project::{
    Boundary, DefinitionId, FeatureDefinition, FeatureInstance, InstanceId, MeshData, MeshModel,
    MeshUnits, Model, ModelId, ModelShape, Operation, OperationId, Project, SurfaceFinishOp,
    SurfaceRoughOp, Tool, ToolId, ToolKind, UpAxis,
};

/// The middle of the stock, where the relief stands, mm.
pub const MIDDLE: Point = Point::new(50.0, 50.0);

/// The dome's and the lens's radius in plan, mm.
pub const RADIUS_MM: f64 = 30.0;

/// The lens's height, mm.
pub const LENS_HEIGHT_MM: f64 = 8.0;

/// The lens's stock thickness, mm.
pub const LENS_STOCK_MM: f64 = 19.0;

/// A project of a 100 × 100 mm stock `thickness_mm` thick with the
/// hemisphere as model `m1`, instance `relief`, centred on [`MIDDLE`]
/// with its top at the stock top and `height_mm` high; tools `t1` a
/// 6.35 mm end mill, `t2` a 3.175 mm ball nose, `t3` a 30° V-bit and
/// `t4` the fine tapered ball nose; a Surface Rough (`rough`, `t1`) and
/// a Parallel Surface Finish (`finish`, `t2`) naming it, *To the
/// model's edge*.
#[must_use]
pub fn relief(thickness_mm: f64, height_mm: f64) -> Project {
    let mut project = sample_project();
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 100.0;
    project.stock.thickness_mm = Some(thickness_mm);
    project.operations.clear();
    project.instances.clear();
    project.definitions.clear();
    let renamed = |tool: Tool, id: &str| Tool {
        id: ToolId::new(id),
        ..tool
    };
    project.tools = vec![
        tool_6_35_upcut(),
        tool_ball_3_175(),
        Tool {
            id: ToolId::new("t3"),
            name: "30° V-bit".into(),
            cutter: ToolKind::VBit {
                included_angle_deg: 30.0,
            },
            ..tool_v_bit_90()
        },
        renamed(tool_tbn_fine(), "t4"),
    ];
    let dome = shapes::hemisphere(RADIUS_MM, 48, 12);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a file holds single precision"
    )]
    let positions: Vec<[f32; 3]> = dome
        .mesh()
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    project.models.push(Model {
        id: ModelId::new("m1"),
        name: "dome".into(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(&positions, dome.mesh().triangles())),
        }),
        seen_from: dc_project::Face::Top,
    });
    let outline = Polyline::new(
        (0..48)
            .map(|k| {
                let a = 2.0 * PI * f64::from(k) / 48.0;
                Vertex::line(RADIUS_MM * a.cos(), RADIUS_MM * a.sin())
            })
            .collect(),
        true,
    );
    place(
        &mut project,
        "relief",
        Some("m1"),
        vec![outline],
        Transform::translate(MIDDLE.x, MIDDLE.y),
        Some((thickness_mm - height_mm, thickness_mm)),
    );
    let relief = vec![InstanceId::new("relief")];
    project
        .operations
        .push(Operation::SurfaceRough(SurfaceRoughOp {
            id: OperationId::new("rough"),
            targets: relief.clone(),
            tool: ToolId::new("t1"),
            leave_radial_mm: 0.5,
            leave_axial_mm: 0.5,
            boundary: Boundary::ToModelEdge,
            ..sample_surface_rough()
        }));
    project
        .operations
        .push(Operation::SurfaceFinish(SurfaceFinishOp {
            id: OperationId::new("finish"),
            targets: relief,
            tool: ToolId::new("t2"),
            step_over_fraction: Some(0.1),
            boundary: Boundary::ToModelEdge,
            ..sample_surface_finish()
        }));
    project
}

/// The dome of "Time saved": 60 mm across, 30 mm high, standing on the
/// bottom of a 30 mm stock, so its top is at the stock top.
#[must_use]
pub fn dome() -> Project {
    relief(RADIUS_MM, RADIUS_MM)
}

/// The lens: the dome 8 mm high, its top at the top of a 100 × 100 ×
/// 19 mm stock.
#[must_use]
pub fn lens() -> Project {
    relief(LENS_STOCK_MM, LENS_HEIGHT_MM)
}

/// A five-point star `across_mm` across (its points on a circle of
/// half that), its inner corners at 0.4 of that radius, centred on
/// `at`, one point up; counter-clockwise.
#[must_use]
pub fn star(at: Point, across_mm: f64) -> Polyline {
    let outer = across_mm / 2.0;
    let inner = outer * 0.4;
    Polyline::new(
        (0..10)
            .map(|k| {
                let a = PI / 2.0 + PI * f64::from(k) / 5.0;
                let r = if k % 2 == 0 { outer } else { inner };
                Vertex::line(at.x + r * a.cos(), at.y + r * a.sin())
            })
            .collect(),
        true,
    )
}

/// Adds to `project` a definition `d-<instance>` with `profiles` and an
/// instance `instance` of it placed by `transform`, of `model` when one
/// is named, from `z.0` to `z.1`.
pub fn place(
    project: &mut Project,
    instance: &str,
    model: Option<&str>,
    profiles: Vec<Polyline>,
    transform: Transform,
    z: Option<(f64, f64)>,
) {
    let definition = FeatureDefinition {
        id: DefinitionId::new(format!("d-{instance}")),
        name: instance.to_owned(),
        shape: None,
        profiles,
        model: model.map(ModelId::new),
    };
    project.instances.push(FeatureInstance {
        id: InstanceId::new(instance),
        definition: definition.id.clone(),
        transform,
        name: instance.to_owned(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: z.map(|(_, top)| top),
        z_bottom_mm: z.map(|(bottom, _)| bottom),
    });
    project
        .definitions
        .insert(definition.id.clone(), definition);
}
