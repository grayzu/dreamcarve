// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What format 33 added to validation (`docs/specs/phase-7/design.md`,
//! "Data model → dc-project (format 33)", "Validation"; phase 7
//! functional spec, capability 148): a model's problems and a surface
//! operation's, one test a [`Problem`], each from the relief project,
//! which has none.

use super::super::*;
use super::only_located;
use crate::model::{FeatureDefinition, FeatureInstance, Operation};
use crate::model_data::{MeshData, PictureData};
use crate::shape::{Corner, Shape};
use crate::test_support::{box_buffers, gray_png_base64, png_base64, relief_project};
use dc_geometry::{MAX_TRIANGLES, Polyline, Transform, Vertex};
use std::sync::Arc;

fn rough_mut(p: &mut Project) -> &mut SurfaceRoughOp {
    p.operations
        .iter_mut()
        .find_map(|op| match op {
            Operation::SurfaceRough(op) => Some(op),
            _ => None,
        })
        .expect("the relief has a Surface Rough")
}

fn finish_mut(p: &mut Project) -> &mut SurfaceFinishOp {
    p.operations
        .iter_mut()
        .find_map(|op| match op {
            Operation::SurfaceFinish(op) => Some(op),
            _ => None,
        })
        .expect("the relief has a Surface Finish")
}

fn instance_mut<'a>(p: &'a mut Project, id: &str) -> &'a mut FeatureInstance {
    p.instances
        .iter_mut()
        .find(|i| i.id.as_str() == id)
        .expect("the relief has the instance")
}

fn definition_mut<'a>(p: &'a mut Project, id: &str) -> &'a mut FeatureDefinition {
    p.definitions
        .get_mut(&DefinitionId::new(id))
        .expect("the relief has the definition")
}

fn mesh_data_mut(p: &mut Project) -> &mut Arc<MeshData> {
    match &mut p.models[0].shape {
        ModelShape::Mesh(mesh) => &mut mesh.data,
        ModelShape::Heightmap(_) | ModelShape::Contour(_) => {
            panic!("the relief's first model is its mesh")
        }
    }
}

fn picture_mut(p: &mut Project) -> &mut Arc<PictureData> {
    match &mut p.models[1].shape {
        ModelShape::Heightmap(heightmap) => &mut heightmap.picture,
        ModelShape::Mesh(_) | ModelShape::Contour(_) => {
            panic!("the relief's second model is its heightmap")
        }
    }
}

/// The relief with an open line `i4` (`d4`) beside its models, which an
/// Engrave would cut and nothing does.
fn relief_with_a_line() -> Project {
    let mut p = relief_project();
    let line = FeatureDefinition {
        id: DefinitionId::new("d4"),
        name: "Line".into(),
        shape: None,
        profiles: vec![Polyline::new(
            vec![Vertex::new(0.0, 0.0, 0.0), Vertex::new(30.0, 0.0, 0.0)],
            false,
        )],
        model: None,
    };
    p.instances.push(FeatureInstance {
        id: InstanceId::new("i4"),
        definition: line.id.clone(),
        transform: Transform::translate(10.0, 90.0),
        name: "Line 1".into(),
        ..p.instances[0].clone()
    });
    p.definitions.insert(line.id.clone(), line);
    p
}

fn errors(problems: &[Problem]) -> Vec<&Problem> {
    problems.iter().filter(|p| p.is_error()).collect()
}

/// The relief project, with a mesh, a heightmap, a Surface Rough and a
/// Surface Finish, has nothing for validation to say: the tests below
/// each change one thing.
#[test]
fn the_relief_is_valid() {
    assert_eq!(validate(&relief_project()), vec![]);
}

#[test]
fn duplicate_model_id_is_an_error() {
    let mut p = relief_project();
    let again = p.models[1].clone();
    p.models.push(again);
    let problems = validate(&p);
    assert_eq!(
        problems,
        vec![Problem::DuplicateModelId {
            id: ModelId::new("m2")
        }]
    );
    assert_eq!(problems[0].code(), "duplicate_model_id");
    assert!(problems[0].is_error());
}

#[test]
fn model_unknown_is_an_error_at_the_definition() {
    let mut p = relief_project();
    definition_mut(&mut p, "d2").model = Some(ModelId::new("nope"));
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(problems[0].code(), "model_unknown");
    assert_eq!(problems[0].field().unwrap(), "definitions[d2].model");
    assert_eq!(
        message,
        "shape `Block` (`d2`) places model `nope`, which does not exist"
    );
}

/// A mesh whose buffers are not a mesh, a mesh over the limit of
/// triangles and a picture over the bitmap side limit are each
/// `model_unreadable`, at the geometry, with the reason.
#[test]
fn model_unreadable_is_an_error_at_the_geometry() {
    // An index past the positions.
    let mut p = relief_project();
    let (positions, _) = box_buffers(20.0, 10.0, 4.0);
    *mesh_data_mut(&mut p) = Arc::new(MeshData::from_buffers(&positions, &[[0, 1, 8]]));
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(problems[0].code(), "model_unreadable");
    assert_eq!(problems[0].field().unwrap(), "models[m1].shape.data");
    assert_eq!(
        message,
        "model `Block` (`m1`) cannot be read: triangle 0 of the mesh names position 8, and the mesh has 8; reduce the mesh in the program that made it and add it again"
    );

    // Text that is not base64.
    let mut p = relief_project();
    *mesh_data_mut(&mut p) = Arc::new(MeshData::new("????".into(), "AAAAAAAAAAAAAAAA".into()));
    let problems = validate(&p);
    only_located(&p, &problems, Severity::Error);
    assert!(
        matches!(
            &problems[0],
            Problem::ModelUnreadable {
                reason: ModelError::Base64 {
                    field: "vertices_base64",
                    ..
                },
                ..
            }
        ),
        "{problems:?}"
    );

    // One triangle more than `MAX_TRIANGLES`, known from the length of
    // the text before any of it is decoded.
    let mut p = relief_project();
    let over = "A".repeat((MAX_TRIANGLES + 1) * 16);
    let vertices = mesh_data_mut(&mut p).vertices_base64().to_owned();
    *mesh_data_mut(&mut p) = Arc::new(MeshData::new(vertices, over));
    let problems = validate(&p);
    assert_eq!(
        problems,
        vec![Problem::ModelUnreadable {
            model: ModelId::new("m1"),
            name: "Block".into(),
            field: "data",
            reason: ModelError::Mesh(GeometryError::MeshTooLarge {
                triangles: MAX_TRIANGLES + 1,
                limit: MAX_TRIANGLES,
            }),
        }]
    );
    assert!(problems[0].to_string().contains("2000001 triangles"));

    // A picture a side over the bitmap limit, known from its header.
    let mut p = relief_project();
    let wide = gray_png_base64(MAX_BITMAP_SIDE_PX + 1, 1, &vec![0; 8193]);
    *picture_mut(&mut p) = Arc::new(PictureData::new(wide));
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(problems[0].field().unwrap(), "models[m2].shape.picture");
    assert_eq!(
        message,
        "model `Terrain` (`m2`) cannot be read: it is 8193 × 1 px, and a side is at most 8192 px"
    );
}

/// An instance of a model needs both heights, the top above the bottom;
/// a shape's instance needs neither.
#[test]
fn model_without_heights_is_an_error_at_the_missing_height() {
    for (z_top_mm, z_bottom_mm, field, says) in [
        (None, Some(2.0), "z_top_mm", "has no z_top_mm"),
        (Some(6.0), None, "z_bottom_mm", "has no z_bottom_mm"),
        (None, None, "z_top_mm", "has neither"),
        (Some(2.0), Some(2.0), "z_top_mm", "not above"),
        (Some(1.0), Some(2.0), "z_top_mm", "not above"),
    ] {
        let mut p = relief_project();
        let instance = instance_mut(&mut p, "i2");
        instance.z_top_mm = z_top_mm;
        instance.z_bottom_mm = z_bottom_mm;
        let problems = validate(&p);
        let message = only_located(&p, &problems, Severity::Error);
        assert_eq!(problems[0].code(), "model_without_heights");
        assert_eq!(
            problems[0].field().unwrap(),
            format!("instances[i2].{field}")
        );
        assert!(message.contains(says), "{message}");
    }
    let mut p = relief_project();
    let shape = instance_mut(&mut p, "i1");
    shape.z_top_mm = None;
    shape.z_bottom_mm = None;
    assert_eq!(validate(&p), vec![]);
}

#[test]
fn heightmap_not_grayscale_is_an_error_at_the_picture() {
    let mut p = relief_project();
    let rgb = png_base64(1, 1, png::ColorType::Rgb, png::BitDepth::Eight, &[1, 2, 3]);
    *picture_mut(&mut p) = Arc::new(PictureData::new(rgb));
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(problems[0].code(), "heightmap_not_grayscale");
    assert_eq!(problems[0].field().unwrap(), "models[m2].shape.picture");
    assert_eq!(
        message,
        "the picture of model `Terrain` (`m2`) is 8-bit RGB, not 8- or 16-bit grayscale; add the picture again so that DreamCarve converts it"
    );
    // Eight bits of gray are a heightmap's too.
    let mut p = relief_project();
    *picture_mut(&mut p) = Arc::new(PictureData::new(gray_png_base64(2, 2, &[0, 1, 2, 3])));
    assert_eq!(validate(&p), vec![]);
}

#[test]
fn surface_target_not_model_is_an_error_at_the_targets() {
    let mut p = relief_project();
    rough_mut(&mut p).targets.push(InstanceId::new("i1"));
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(problems[0].code(), "surface_target_not_model");
    assert_eq!(problems[0].field().unwrap(), "operations[o2].targets");
    assert_eq!(
        message,
        "operation `Rough` (`o2`) targets `Rectangle 1` (`i1`), which is not a model; a surface operation cuts models, so take it out of the targets or name it in the boundary"
    );
}

#[test]
fn surface_no_targets_is_an_error_at_the_targets() {
    let mut p = relief_project();
    finish_mut(&mut p).targets.clear();
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(problems[0].code(), "surface_no_targets");
    assert_eq!(problems[0].field().unwrap(), "operations[o3].targets");
    assert_eq!(
        message,
        "operation `Finish` (`o3`) names no model to cut; add a model to its targets"
    );
}

/// A scallop height is above 0 and below the radius of the tool's ball,
/// 1.5875 mm here.
#[test]
fn surface_scallop_out_of_range_is_an_error_at_the_scallop_height() {
    for (scallop_height_mm, says) in [
        (0.0, "a scallop height is above 0"),
        (-0.1, "a scallop height is above 0"),
        (1.5875, "below the radius of the tool's ball, 1.5875 mm"),
        (3.0, "below the radius of the tool's ball, 1.5875 mm"),
    ] {
        let mut p = relief_project();
        finish_mut(&mut p).scallop_height_mm = Some(scallop_height_mm);
        let problems = validate(&p);
        let message = only_located(&p, &problems, Severity::Error);
        assert_eq!(problems[0].code(), "surface_scallop_out_of_range");
        assert_eq!(
            problems[0].field().unwrap(),
            "operations[o3].scallop_height_mm"
        );
        assert!(message.ends_with(says), "{scallop_height_mm}: {message}");
    }
    let mut p = relief_project();
    finish_mut(&mut p).scallop_height_mm = Some(0.02);
    assert_eq!(validate(&p), vec![]);
}

/// A slope range is within 0 to 90 degrees, the least no greater than
/// the greatest; either end may be unset.
#[test]
fn surface_slope_invalid_is_an_error_at_the_end_at_fault() {
    for (slope_min_deg, slope_max_deg, field) in [
        (Some(60.0), Some(30.0), "slope_min_deg"),
        (Some(-5.0), None, "slope_min_deg"),
        (None, Some(120.0), "slope_max_deg"),
        (Some(10.0), Some(90.5), "slope_max_deg"),
    ] {
        let mut p = relief_project();
        let finish = finish_mut(&mut p);
        finish.slope_min_deg = slope_min_deg;
        finish.slope_max_deg = slope_max_deg;
        let problems = validate(&p);
        only_located(&p, &problems, Severity::Error);
        assert_eq!(problems[0].code(), "surface_slope_invalid");
        assert_eq!(
            problems[0].field().unwrap(),
            format!("operations[o3].{field}")
        );
    }
    for (slope_min_deg, slope_max_deg) in [
        (Some(0.0), Some(90.0)),
        (Some(30.0), Some(60.0)),
        (Some(45.0), Some(45.0)),
        (None, Some(30.0)),
        (Some(30.0), None),
    ] {
        let mut p = relief_project();
        let finish = finish_mut(&mut p);
        finish.slope_min_deg = slope_min_deg;
        finish.slope_max_deg = slope_max_deg;
        assert_eq!(validate(&p), vec![], "{slope_min_deg:?} {slope_max_deg:?}");
    }
}

/// The block is 4 mm tall as placed and the terrain 3: leaving 3.5 mm is
/// more than the terrain, and leaving 5 mm more than either, reported
/// once, at the first.
#[test]
fn surface_leave_exceeds_model_is_an_error_at_the_leave() {
    let mut p = relief_project();
    finish_mut(&mut p).leave_mm = 3.5;
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(problems[0].code(), "surface_leave_exceeds_model");
    assert_eq!(problems[0].field().unwrap(), "operations[o3].leave_mm");
    assert_eq!(
        message,
        "operation `Finish` (`o3`) leaves 3.5 mm (leave_mm) on `Terrain 1` (`i3`), which is 3 mm tall; leave less than the model's height"
    );

    let mut p = relief_project();
    rough_mut(&mut p).leave_axial_mm = 5.0;
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(
        problems[0].field().unwrap(),
        "operations[o2].leave_axial_mm"
    );
    assert!(
        message.contains("`Block 1` (`i2`), which is 4 mm tall"),
        "{message}"
    );

    // As tall as the model is not taller.
    let mut p = relief_project();
    finish_mut(&mut p).leave_mm = 3.0;
    assert_eq!(validate(&p), vec![]);
}

/// A boundary names closed shapes. One with an open path is an error,
/// whichever list names it; one that does not exist is a dangling
/// instance; a closed one is fine, and is not a target.
#[test]
fn boundary_shape_open_is_an_error_at_the_boundary() {
    for keep_out in [false, true] {
        let mut p = relief_with_a_line();
        let line = vec![InstanceId::new("i4")];
        let closed = vec![InstanceId::new("i1")];
        finish_mut(&mut p).boundary = if keep_out {
            Boundary::Shapes {
                within: closed,
                keep_out: line,
            }
        } else {
            Boundary::Shapes {
                within: line,
                keep_out: Vec::new(),
            }
        };
        let problems = validate(&p);
        // The line is cut by nothing, which is its own warning.
        let found = errors(&problems);
        assert_eq!(found.len(), 1, "{problems:?}");
        assert_eq!(found[0].code(), "boundary_shape_open");
        assert_eq!(found[0].field().unwrap(), "operations[o3].boundary");
        let lists = if keep_out {
            "keeps out of"
        } else {
            "cuts within"
        };
        assert_eq!(
            found[0].to_string(),
            format!(
                "operation `Finish` (`o3`) {lists} `Line 1` (`i4`), which has an open path; a boundary shape is closed, so close it or take it out of the boundary"
            )
        );
        let text = crate::save(&p).unwrap();
        let map = crate::SourceMap::parse(&text).unwrap();
        assert!(map.locate("operations[o3].boundary").is_some());
    }

    let mut p = relief_project();
    rough_mut(&mut p).boundary = Boundary::Shapes {
        within: vec![InstanceId::new("i1")],
        keep_out: Vec::new(),
    };
    assert_eq!(validate(&p), vec![]);

    rough_mut(&mut p).boundary = Boundary::Shapes {
        within: vec![InstanceId::new("i1")],
        keep_out: vec![InstanceId::new("nope")],
    };
    assert_eq!(
        validate(&p),
        vec![Problem::DanglingInstance {
            operation: OperationId::new("o2"),
            instance: InstanceId::new("nope"),
        }]
    );
}

/// A model's definition holds no `shape`: its outline is made from the
/// model, and a shape's sizes would say otherwise. The app's boolean,
/// offset and node-edit commands refuse a model with the same problem.
#[test]
fn model_in_shape_command_is_an_error_at_the_shape() {
    let mut p = relief_project();
    let shape = Shape::Rectangle {
        width_mm: 20.0,
        height_mm: 10.0,
        corner: Corner::Square,
    };
    let tolerance_mm = p.flatten_tolerance_mm;
    let block = definition_mut(&mut p, "d2");
    block.profiles = shape.outline(tolerance_mm).unwrap().unwrap();
    block.shape = Some(shape);
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Error);
    assert_eq!(problems[0].code(), "model_in_shape_command");
    assert_eq!(problems[0].field().unwrap(), "definitions[d2].shape");
    assert_eq!(
        message,
        "`Block` (`d2`) is a model, and its outline is made from the model: it cannot hold a shape's sizes; set `shape` to null"
    );
}

#[test]
fn model_above_stock_is_a_warning_at_the_top() {
    let mut p = relief_project();
    let instance = instance_mut(&mut p, "i2");
    instance.z_top_mm = Some(8.0);
    instance.z_bottom_mm = Some(4.0);
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Warning);
    assert_eq!(problems[0].code(), "model_above_stock");
    assert_eq!(problems[0].field().unwrap(), "instances[i2].z_top_mm");
    assert_eq!(
        message,
        "`Block 1` (`i2`) has its top at 8 mm, above the stock top at 6 mm; what is above the stock is not cut. Lower the model or make it shallower"
    );
}

/// Capability 137: a path that is never opened unasked is a warning at
/// the path, saying what it is: a network path, a device path, and a
/// relative path that leaves the project's folder. A path below the
/// folder and an absolute one on the computer's own disks are followed,
/// and are nothing to validation.
#[test]
fn model_source_not_followed_is_a_warning_at_the_path() {
    for (path, what) in [
        (r"\\host\share\block.stl", "a network path"),
        ("//host/share/block.stl", "a network path"),
        (r"\\.\COM1", "a device path"),
        ("../block.stl", "a path that leaves the project's folder"),
        ("models/NUL.stl", "a path that leaves the project's folder"),
    ] {
        let mut p = relief_project();
        p.models[0].source.as_mut().unwrap().path = path.into();
        let problems = validate(&p);
        let message = only_located(&p, &problems, Severity::Warning);
        assert_eq!(problems[0].code(), "model_source_not_followed", "{path}");
        assert_eq!(problems[0].field().unwrap(), "models[m1].source.path");
        assert_eq!(
            message,
            format!(
                "`Block` (`m1`) records its file as `{path}`, {what}: it is never opened unless you name the file, so a change to it is not noticed. Relink the model to a file on this computer, or update it from a file you name"
            )
        );
    }
    for path in [
        "models/block.stl",
        "/home/jo/block.stl",
        r"C:\work\block.stl",
    ] {
        let mut p = relief_project();
        p.models[0].source.as_mut().unwrap().path = path.into();
        assert_eq!(validate(&p), Vec::new(), "{path}");
    }
}

#[test]
fn model_below_stock_is_a_warning_at_the_bottom() {
    let mut p = relief_project();
    let instance = instance_mut(&mut p, "i2");
    instance.z_top_mm = Some(2.0);
    instance.z_bottom_mm = Some(-2.0);
    let problems = validate(&p);
    let message = only_located(&p, &problems, Severity::Warning);
    assert_eq!(problems[0].code(), "model_below_stock");
    assert_eq!(problems[0].field().unwrap(), "instances[i2].z_bottom_mm");
    assert_eq!(
        message,
        "`Block 1` (`i2`) has its bottom at -2 mm, below the stock bottom at 0; what is below the stock is not cut. Raise the model or make it shallower"
    );
}

/// The settings of a model and of a surface operation are held to their
/// ranges like any other, each at its own field; a disabled operation's
/// sanity checks wait until it is enabled; and a Surface Rough with no
/// step-down of its own needs its tool's.
#[test]
fn a_models_and_a_surface_operations_settings_are_checked() {
    let field_of = |p: &Project| {
        let problems = validate(p);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].is_error(), "{problems:?}");
        problems[0].field().unwrap()
    };
    let mut p = relief_project();
    if let ModelShape::Heightmap(heightmap) = &mut p.models[1].shape {
        heightmap.gamma = 0.0;
    }
    assert_eq!(field_of(&p), "models[m2].shape.gamma");
    let mut p = relief_project();
    if let ModelShape::Heightmap(heightmap) = &mut p.models[1].shape {
        heightmap.smoothing_px = -1.0;
    }
    assert_eq!(field_of(&p), "models[m2].shape.smoothing_px");
    let mut p = relief_project();
    if let ModelShape::Heightmap(heightmap) = &mut p.models[1].shape {
        heightmap.width_mm = 0.0;
    }
    assert_eq!(field_of(&p), "models[m2].shape.width_mm");
    let mut p = relief_project();
    if let ModelShape::Mesh(mesh) = &mut p.models[0].shape {
        mesh.turn_y_deg = f64::INFINITY;
    }
    assert_eq!(field_of(&p), "models[m1].shape.turn_y_deg");
    assert!(matches!(
        crate::save(&p),
        Err(crate::SaveError::NonFinite { .. })
    ));

    let mut p = relief_project();
    rough_mut(&mut p).leave_radial_mm = -0.5;
    assert_eq!(field_of(&p), "operations[o2].leave_radial_mm");
    let mut p = relief_project();
    rough_mut(&mut p).clearance = ClearanceStrategy::Raster { angle_deg: 180.0 };
    assert_eq!(field_of(&p), "operations[o2].clearance.raster.angle_deg");
    let mut p = relief_project();
    finish_mut(&mut p).step_over_fraction = Some(1.5);
    assert_eq!(field_of(&p), "operations[o3].step_over_fraction");
    let mut p = relief_project();
    finish_mut(&mut p).safe_z_mm = 0.0;
    assert_eq!(field_of(&p), "operations[o3].safe_z_mm");

    // No depth is asked of either: they cut to their models.
    let p = relief_project();
    assert!(
        p.operations[1].depth().and_then(Depth::mm).is_none()
            && p.operations[2].depth().and_then(Depth::mm).is_none()
    );
    assert!(p.operations[1].through_cut_allowance_mm().abs() < f64::EPSILON);
    assert_eq!(p.operations[1].kind(), "surface_rough");
    assert_eq!(p.operations[2].kind(), "surface_finish");
    assert_eq!(p.operations[2].targets().len(), 2);

    // Disabled, an operation with no model is only disabled.
    let mut p = relief_project();
    let finish = finish_mut(&mut p);
    finish.enabled = false;
    finish.targets.clear();
    let problems = validate(&p);
    assert!(errors(&problems).is_empty(), "{problems:?}");

    // The rough steps down by its tool's step-down.
    let mut p = relief_project();
    p.tools[0].step_down_mm = None;
    p.operations.remove(0);
    let problems = validate(&p);
    assert_eq!(
        problems,
        vec![Problem::ToolValueUnset {
            tool: ToolId::new("t1"),
            name: "6.35 mm upcut".into(),
            field: "step_down_mm",
        }]
    );
    // A Parallel finish steps down nowhere; a Waterline does.
    let mut p = relief_project();
    p.tools[1].step_down_mm = None;
    assert_eq!(validate(&p), vec![]);
    finish_mut(&mut p).strategy = FinishStrategy::Waterline;
    assert_eq!(validate(&p).len(), 1);
}

/// Construction geometry is never cut, and a boundary that names it is
/// refused as an Inlay's is.
#[test]
fn a_boundary_of_construction_geometry_is_refused() {
    let mut p = relief_project();
    instance_mut(&mut p, "i1").construction = true;
    p.operations.remove(0);
    finish_mut(&mut p).boundary = Boundary::Shapes {
        within: vec![InstanceId::new("i1")],
        keep_out: Vec::new(),
    };
    let problems = validate(&p);
    let found = errors(&problems);
    assert_eq!(found.len(), 1, "{problems:?}");
    assert_eq!(found[0].code(), "construction_targeted");
    assert_eq!(found[0].field().unwrap(), "operations[o3].boundary");
}

/// A `.dcv` is untrusted input, and a smoothing's work grows with its
/// radius: `smoothing_px` is held to 0 to [`crate::MAX_SMOOTHING_PX`]
/// (phase 7 functional spec, capability 132), an error at the field
/// otherwise. One that is not a number is `non_finite`, as any is.
#[test]
fn heightmap_smoothing_range_is_an_error_at_the_smoothing() {
    let with = |smoothing_px: f64| {
        let mut p = relief_project();
        if let ModelShape::Heightmap(heightmap) = &mut p.models[1].shape {
            heightmap.smoothing_px = smoothing_px;
        }
        p
    };
    for smoothing_px in [-0.5, 50.5, 1.0e9] {
        let p = with(smoothing_px);
        let problems = validate(&p);
        let message = only_located(&p, &problems, Severity::Error);
        assert_eq!(problems[0].code(), "heightmap_smoothing_range");
        assert_eq!(
            problems[0].field().unwrap(),
            "models[m2].shape.smoothing_px"
        );
        assert!(
            message.ends_with("a smoothing is a radius from 0 to 50 pixels"),
            "{message}"
        );
    }
    for smoothing_px in [0.0, 2.5, crate::MAX_SMOOTHING_PX] {
        assert_eq!(validate(&with(smoothing_px)), vec![], "{smoothing_px}");
    }
    for smoothing_px in [f64::NAN, f64::INFINITY] {
        assert_eq!(
            validate(&with(smoothing_px)),
            vec![Problem::NonFinite {
                field: "models[m2].shape.smoothing_px".into()
            }]
        );
    }
}

/// A curve's `gamma` is held to [`crate::MIN_GAMMA`] to
/// [`crate::MAX_GAMMA`], an error at the field otherwise; one that is
/// not a number is `non_finite`.
#[test]
fn heightmap_gamma_range_is_an_error_at_the_gamma() {
    let with = |gamma: f64| {
        let mut p = relief_project();
        if let ModelShape::Heightmap(heightmap) = &mut p.models[1].shape {
            heightmap.gamma = gamma;
        }
        p
    };
    for gamma in [0.0, -1.0, 0.05, 10.5] {
        let p = with(gamma);
        let problems = validate(&p);
        let message = only_located(&p, &problems, Severity::Error);
        assert_eq!(problems[0].code(), "heightmap_gamma_range");
        assert_eq!(problems[0].field().unwrap(), "models[m2].shape.gamma");
        assert!(
            message.ends_with("a curve's gamma is from 0.1 to 10, and 1 is linear"),
            "{message}"
        );
    }
    for gamma in [crate::MIN_GAMMA, 1.0, 2.2, crate::MAX_GAMMA] {
        assert_eq!(validate(&with(gamma)), vec![], "{gamma}");
    }
    assert_eq!(
        validate(&with(f64::NAN)),
        vec![Problem::NonFinite {
            field: "models[m2].shape.gamma".into()
        }]
    );
}
