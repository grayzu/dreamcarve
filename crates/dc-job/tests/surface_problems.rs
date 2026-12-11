// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Phase 7, slice 12 (`docs/specs/phase-7/design.md`, "Test plan → The
//! safety pass (slice 12)"; functional spec, capability 148, acceptance
//! 187): each error and warning of the surface operations is raised by
//! the smallest project that should raise it, through the whole
//! pipeline ([`dc_job::build()`]), and by no fixture that should not.
//!
//! Every case starts from the one valid project,
//! [`dc_project::test_support::relief_project`] (a 20 × 10 × 4 mm block
//! and a 20 × 20 mm heightmap on 100 × 100 × 6 mm stock, a Surface Rough
//! `o2` with the 6.35 mm end mill and a Surface Finish `o3` with the
//! 3.175 mm ball nose), which raises nothing, and changes the one thing
//! the case is about.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_project::Depth;
use std::sync::Arc;

use dc_geometry::mesh::shapes;
use dc_geometry::{Point, Point3, Polyline, Transform, TriMesh, Vertex};
use dc_job::{Built, FINISH_OUTSIDE_ROUGH_CODE, ProgramSplit};
use dc_project::test_support::{box_buffers, relief_project, tool_tbn_fine};
use dc_project::{
    Boundary, DefinitionId, FeatureDefinition, FeatureInstance, InstanceId, MeshData, MeshModel,
    MeshUnits, Model, ModelId, ModelShape, Operation, PocketOp, Project, SurfaceFinishOp,
    SurfaceRoughOp, ToolId, ToolKind, UpAxis,
};

use common::{DATE, load_dcv, repo_root};

/// What a case expects of the pipeline.
enum Raised {
    /// An error whose message holds this.
    Error(&'static str),
    /// A warning with this code.
    Warning(&'static str),
}

fn built(project: &Project) -> Built {
    dc_job::build(project, ProgramSplit::ProjectDefault, DATE)
}

fn rough(project: &mut Project) -> &mut SurfaceRoughOp {
    project
        .operations
        .iter_mut()
        .find_map(|op| match op {
            Operation::SurfaceRough(rough) => Some(rough),
            _ => None,
        })
        .expect("the relief has a rough")
}

fn finish(project: &mut Project) -> &mut SurfaceFinishOp {
    project
        .operations
        .iter_mut()
        .find_map(|op| match op {
            Operation::SurfaceFinish(finish) => Some(finish),
            _ => None,
        })
        .expect("the relief has a finish")
}

/// Adds shape `id` with `profiles` at (`x`, `y`), a model's when `model`
/// names one, from `heights.1` up to `heights.0`.
fn place(
    project: &mut Project,
    id: &str,
    model: Option<&str>,
    profiles: Vec<Polyline>,
    (x, y): (f64, f64),
    heights: Option<(f64, f64)>,
) {
    let definition = FeatureDefinition {
        id: DefinitionId::new(format!("d-{id}")),
        name: id.to_owned(),
        shape: None,
        profiles,
        model: model.map(ModelId::new),
    };
    project.instances.push(FeatureInstance {
        id: InstanceId::new(id),
        definition: definition.id.clone(),
        transform: Transform::translate(x, y),
        name: id.to_owned(),
        visible: true,
        locked: false,
        construction: false,
        group: None,
        z_top_mm: heights.map(|h| h.0),
        z_bottom_mm: heights.map(|h| h.1),
    });
    project
        .definitions
        .insert(definition.id.clone(), definition);
}

fn rect(width_mm: f64, height_mm: f64) -> Polyline {
    Polyline::rect(Point::new(0.0, 0.0), width_mm, height_mm)
}

/// A mesh model `id` from file buffers.
fn model_of(id: &str, positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Model {
    Model {
        id: ModelId::new(id),
        name: id.to_owned(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up: UpAxis::Z,
            flipped: false,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::new(MeshData::from_buffers(positions, triangles)),
        }),
        seen_from: dc_project::Face::Top,
    }
}

/// [`model_of`] an exact mesh.
fn mesh_model(id: &str, mesh: &TriMesh) -> Model {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a file holds single precision"
    )]
    let positions: Vec<[f32; 3]> = mesh
        .positions()
        .iter()
        .map(|p| [p.x as f32, p.y as f32, p.z as f32])
        .collect();
    model_of(id, &positions, mesh.triangles())
}

/// A Pocket `id` of `targets`, `depth_mm` deep, with the end mill.
fn pocket(id: &str, targets: &[&str], depth_mm: f64) -> Operation {
    Operation::Pocket(PocketOp {
        id: dc_project::OperationId::new(id),
        name: id.to_owned(),
        targets: targets.iter().map(|t| InstanceId::new(*t)).collect(),
        depth: Some(Depth::Mm(depth_mm)),
        ..dc_project::test_support::sample_pocket()
    })
}

/// Functional 148's errors and warnings that the code can raise today,
/// each with the smallest change to the relief that raises it.
fn cases() -> Vec<(&'static str, Raised, Project)> {
    let mut cases = Vec::new();
    let mut case = |name, raised, change: &dyn Fn(&mut Project)| {
        let mut project = relief_project();
        change(&mut project);
        cases.push((name, raised, project));
    };

    // ── Errors, which stop export. ──
    case(
        "no model named",
        Raised::Error("names no model to cut"),
        &|p| {
            finish(p).targets.clear();
        },
    );
    case(
        "a target that is not a model",
        Raised::Error("which is not a model"),
        &|p| rough(p).targets = vec![InstanceId::new("i1")],
    );
    case(
        "a boundary shape that is not closed",
        Raised::Error("which has an open path"),
        &|p| {
            let open = Polyline::new(vec![Vertex::line(0.0, 0.0), Vertex::line(30.0, 0.0)], false);
            place(p, "open", None, vec![open], (5.0, 45.0), None);
            finish(p).boundary = Boundary::Shapes {
                within: vec![InstanceId::new("open")],
                keep_out: Vec::new(),
            };
        },
    );
    case(
        "a boundary that leaves nowhere to cut",
        Raised::Error("has nowhere to cut"),
        &|p| {
            // 2 mm square: narrower than the 3.175 mm ball.
            place(p, "speck", None, vec![rect(2.0, 2.0)], (15.0, 54.0), None);
            finish(p).boundary = Boundary::Shapes {
                within: vec![InstanceId::new("speck")],
                keep_out: Vec::new(),
            };
        },
    );
    for (name, field) in [
        ("a tool without a feed", "feed_mm_min"),
        ("a tool without a plunge rate", "plunge_mm_min"),
        ("a tool without a spindle speed", "rpm"),
    ] {
        let mut project = relief_project();
        let ball = project
            .tools
            .iter_mut()
            .find(|t| t.id == ToolId::new("t2"))
            .unwrap();
        match field {
            "feed_mm_min" => ball.feed_mm_min = None,
            "plunge_mm_min" => ball.plunge_mm_min = None,
            _ => ball.rpm = None,
        }
        cases.push((name, Raised::Error(field), project));
    }
    let mut case = |name, raised, change: &dyn Fn(&mut Project)| {
        let mut project = relief_project();
        change(&mut project);
        cases.push((name, raised, project));
    };
    case(
        "a scallop height of zero",
        Raised::Error("a scallop height is above 0"),
        &|p| finish(p).scallop_height_mm = Some(0.0),
    );
    case(
        "a scallop height not smaller than the ball's radius",
        Raised::Error("a scallop height is above 0 and below"),
        &|p| finish(p).scallop_height_mm = Some(1.5875),
    );
    case(
        "a slope range outside 0 to 90 degrees",
        Raised::Error("a slope is from 0 (flat) to 90 degrees"),
        &|p| finish(p).slope_max_deg = Some(100.0),
    );
    case(
        "a slope range that is upside down",
        Raised::Error("the least no greater than the greatest"),
        &|p| {
            finish(p).slope_min_deg = Some(60.0);
            finish(p).slope_max_deg = Some(30.0);
        },
    );
    case(
        "a stock to leave taller than the model",
        Raised::Error("leave less than the model's height"),
        &|p| rough(p).leave_axial_mm = 10.0,
    );
    case(
        "a mesh too detailed to cut at some level",
        Raised::Error("corners"),
        &|p| {
            // A tube with 52 000 teeth 0.1 mm deep round it: more than
            // thinning may remove, and more than a level may hold.
            let count = 52_000_u32;
            let mut positions = Vec::new();
            for z in [0.0, 4.0] {
                for k in 0..count {
                    let a = f64::from(k) * std::f64::consts::TAU / f64::from(count);
                    let r = if k % 2 == 1 { 14.9 } else { 15.0 };
                    positions.push(Point3::new(r * a.cos(), r * a.sin(), z));
                }
            }
            let mut triangles = Vec::new();
            for k in 0..count {
                let next = (k + 1) % count;
                triangles.push([k, next, count + next]);
                triangles.push([k, count + next, count + k]);
            }
            for k in 1..count - 1 {
                triangles.push([0, k + 1, k]);
                triangles.push([count, count + k, count + k + 1]);
            }
            let mesh = TriMesh::new(positions, triangles).unwrap();
            p.models.push(mesh_model("tube", &mesh));
            let outline = Polyline::new(
                (0..64)
                    .map(|k| {
                        let a = f64::from(k) * std::f64::consts::TAU / 64.0;
                        Vertex::line(15.02 * a.cos(), 15.02 * a.sin())
                    })
                    .collect(),
                true,
            );
            place(
                p,
                "tube",
                Some("tube"),
                vec![outline],
                (50.0, 25.0),
                Some((6.0, 2.0)),
            );
            rough(p).targets = vec![InstanceId::new("tube")];
            finish(p).enabled = false;
        },
    );
    case(
        "a finish whose passes are too close for the area it cuts",
        Raised::Error("over the limit of"),
        &|p| {
            let finish = finish(p);
            finish.boundary = Boundary::WholeStock;
            finish.step_over_fraction = Some(1e-4);
        },
    );

    // ── Warnings, which do not. ──
    case(
        "no level its tool fits at",
        // (An error until 2026-12-06: an operation with nothing to cut
        // is no reason to stop the others' export.)
        Raised::Warning("surface_no_room"),
        &|p| {
            // Held to the block's own outline, where there is nothing
            // but the block, which stands to the stock top.
            place(p, "own", None, vec![rect(20.0, 10.0)], (10.0, 50.0), None);
            let rough = rough(p);
            rough.targets = vec![InstanceId::new("i2")];
            rough.boundary = Boundary::Shapes {
                within: vec![InstanceId::new("own")],
                keep_out: Vec::new(),
            };
            finish(p).enabled = false;
        },
    );
    case(
        "a model with holes in its skin",
        Raised::Warning("surface_open_mesh"),
        &|p| {
            // The block without one triangle of its front.
            let (positions, mut triangles) = box_buffers(20.0, 10.0, 4.0);
            triangles.remove(4);
            p.models[0] = Model {
                source: None,
                ..model_of("m1", &positions, &triangles)
            };
        },
    );
    case(
        "a model sampled more coarsely than the tool asks",
        Raised::Warning("surface_sampling_reduced"),
        &|p| {
            // The whole of a 1200 × 900 mm stock at the end mill's cell
            // is over four million cells.
            p.stock.width_mm = 1200.0;
            p.stock.height_mm = 900.0;
            p.operations
                .retain(|op| !matches!(op, Operation::Profile(_)));
            rough(p).enabled = false;
            let finish = finish(p);
            finish.tool = ToolId::new("t1");
            finish.step_over_fraction = Some(1.0);
            finish.boundary = Boundary::WholeStock;
        },
    );
    case(
        "a flat of the model too small for the tool",
        Raised::Warning("surface_floor_collapsed"),
        &|p| {
            // A 40 × 30 block with a slot 3 mm wide across its top,
            // held to its own outline.
            let mesh = TriMesh::concat(&[
                shapes::block(Point3::new(0.0, 0.0, 0.0), Point3::new(40.0, 13.5, 6.0)),
                shapes::block(Point3::new(0.0, 13.5, 0.0), Point3::new(40.0, 16.5, 3.5)),
                shapes::block(Point3::new(0.0, 16.5, 0.0), Point3::new(40.0, 30.0, 6.0)),
            ])
            .unwrap();
            p.stock.thickness_mm = Some(8.0);
            p.operations
                .retain(|op| !matches!(op, Operation::Profile(_)));
            p.models.push(mesh_model("slot", &mesh));
            place(
                p,
                "slot",
                Some("slot"),
                vec![rect(40.0, 30.0)],
                (40.0, 5.0),
                Some((6.0, 0.0)),
            );
            place(p, "within", None, vec![rect(40.0, 30.0)], (40.0, 5.0), None);
            let rough = rough(p);
            rough.targets = vec![InstanceId::new("slot")];
            rough.leave_axial_mm = 0.0;
            rough.leave_radial_mm = 0.0;
            rough.boundary = Boundary::Shapes {
                within: vec![InstanceId::new("within")],
                keep_out: Vec::new(),
            };
            finish(p).enabled = false;
        },
    );
    case(
        "a floor that leaves nothing to cut",
        Raised::Warning("surface_no_depth"),
        &|p| {
            // The block's top lowered to 4 mm, in a Pocket 1 mm deep:
            // its floor, at 5 mm, is above the block.
            let block = p.instances.iter_mut().find(|i| i.id.as_str() == "i2");
            block.unwrap().z_top_mm = Some(4.0);
            place(p, "recess", None, vec![rect(40.0, 30.0)], (0.0, 40.0), None);
            p.operations.insert(0, pocket("p1", &["recess"], 1.0));
            finish(p).targets = vec![InstanceId::new("i2")];
            rough(p).enabled = false;
        },
    );
    case(
        "a model that reaches below the stock bottom",
        Raised::Warning("surface_below_stock"),
        &|p| {
            let block = p.instances.iter_mut().find(|i| i.id.as_str() == "i2");
            block.unwrap().z_bottom_mm = Some(-1.0);
        },
    );
    case(
        "a model deeper than the tool's cutting length",
        Raised::Warning("surface_beyond_flute"),
        &|p| {
            let mut tapered = tool_tbn_fine();
            tapered.cutter = ToolKind::TaperedBallNose {
                tip_diameter_mm: Some(2.286),
                taper_angle_deg: Some(6.7),
                flute_length_mm: Some(2.0),
            };
            let id = tapered.id.clone();
            p.tools.push(tapered);
            finish(p).tool = id;
            finish(p).step_over_fraction = Some(0.25);
        },
    );
    case(
        "a scallop height that does not set the spacing",
        Raised::Warning("surface_scallop_not_used"),
        &|p| {
            let finish = finish(p);
            finish.tool = ToolId::new("t1");
            finish.scallop_height_mm = Some(0.1);
        },
    );
    case(
        "a cleanup after roughing its tool cannot cut",
        // The relief's finish is by the ball nose, whose floor pass would
        // leave scallops: the floors take an end mill.
        Raised::Error("cleans up after roughing (floors) with tool"),
        &|p| {
            finish(p).cleanup = Some(dc_project::Cleanup {
                walls: true,
                floors: true,
            });
        },
    );
    case(
        "no surface falls in the slope range",
        Raised::Warning("surface_slope_empty"),
        // Nothing a ball can stand on is steeper than 89.5°.
        &|p| finish(p).slope_min_deg = Some(89.5),
    );
    case(
        "a constant scallop spacing finer than the surface can be sampled",
        Raised::Error("finer than its surface can be sampled"),
        // 0.2 % of the 3.175 mm ball: 0.006 mm apart, under the finest
        // cell, 0.02 mm.
        &|p| {
            let finish = finish(p);
            finish.strategy = dc_project::FinishStrategy::ConstantScallop;
            finish.step_over_fraction = Some(0.002);
        },
    );
    case(
        "a finish that reaches past its rough",
        Raised::Warning(FINISH_OUTSIDE_ROUGH_CODE),
        &|p| finish(p).boundary = Boundary::WholeStock,
    );
    case(
        "a finish with no rough before it",
        Raised::Warning(FINISH_OUTSIDE_ROUGH_CODE),
        &|p| rough(p).enabled = false,
    );
    cases
}

/// The items of functional 148 that no small project raises, and the
/// test that holds each instead.
const NO_SMALL_PROJECT: [(&str, &str); 3] = [
    (
        "a slope range that picks out too many separate patches",
        "over 50 000 patches of a surface need some hundred thousand cells of it: \
         dc-cam's `surface::slope::tests::a_mask_of_too_many_pieces_is_refused`",
    ),
    (
        "a Waterline's added rings were spaced wider",
        "surface_refinement_coarsened binds when following the rings would read over 40 \
         million heights, and the coarser rings then take that many, minutes of work: \
         dc-cam's `surface::waterline::tests::added_rings_are_held_to_their_limits`, \
         with the limit lowered",
    ),
    (
        "a Waterline's added rings stopped early",
        "surface_refinement_truncated binds at 20 000 added rings, and a project with that \
         many is coarsened first: dc-cam's \
         `surface::waterline::tests::added_rings_are_held_to_their_limits`, with the limit \
         lowered",
    ),
];

/// The findings of `built` that are a surface operation's: the warnings
/// coded `surface_…`, and the errors that name a surface operation's
/// rule.
fn surface_findings(built: &Built) -> Vec<String> {
    let warnings = built
        .findings
        .warnings
        .iter()
        .filter(|w| w.code.as_deref().is_some_and(|c| c.starts_with("surface_")))
        .map(|w| format!("{}: {}", w.code.as_deref().unwrap_or(""), w.message));
    let errors = built
        .findings
        .errors
        .iter()
        .filter(|e| {
            [
                "urface",
                "scallop",
                "slope",
                "model",
                "nowhere to cut",
                "no level to cut",
                "over the limit",
                "boundary",
            ]
            .iter()
            .any(|word| e.message.contains(word))
        })
        .map(|e| e.message.clone());
    warnings.chain(errors).collect()
}

/// Acceptance 187.
#[test]
fn each_surface_problem_has_its_smallest_project() {
    // The project every case starts from raises nothing.
    assert_eq!(
        surface_findings(&built(&relief_project())),
        Vec::<String>::new()
    );
    for (name, raised, project) in cases() {
        let built = built(&project);
        let found = match raised {
            Raised::Error(text) => built
                .findings
                .errors
                .iter()
                .any(|e| e.message.contains(text)),
            Raised::Warning(code) => built
                .findings
                .warnings
                .iter()
                .any(|w| w.code.as_deref() == Some(code)),
        };
        assert!(
            found,
            "{name}: not raised; errors {:?}, warnings {:?}",
            built.findings.errors, built.findings.warnings
        );
        // A warning does not stop the operations generating.
        if matches!(raised, Raised::Warning(_)) {
            assert!(
                built.generated.is_some(),
                "{name}: {:?}",
                built.findings.errors
            );
        }
    }
    // Every item of functional 148 is raised by a case or held by a
    // test of its own: the last that waited, a constant scallop's
    // spacing finer than its surface is sampled, is a case since slice
    // 17.
    assert_eq!(NO_SMALL_PROJECT.len(), 3, "held by a test of their own");

    // The phase's fixtures raise none.
    let root = repo_root();
    for path in [
        "tests/fixtures/relief.dcv",
        "tests/fixtures/wedge-pocket.dcv",
        "crates/dc-project/tests/fixtures/dcv/v33/relief.dcv",
        "crates/dc-project/tests/fixtures/dcv/v33/sample.dcv",
        "crates/dc-project/tests/fixtures/dcv/v33/drawing.dcv",
    ] {
        let project = load_dcv(&root.join(path));
        assert_eq!(
            surface_findings(&built(&project)),
            Vec::<String>::new(),
            "{path}"
        );
    }
}
