// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Models (phase 7, slices 6 and 13; functional spec, capabilities 128
//! to 132, 136 to 139 and 153, acceptance 162, 169 to 171 and 193, S27;
//! `docs/specs/phase-7/design.md`, "Slices → 6" and "Slices → 13"):
//! `model add`, `model list`, `model set`, `model update`, `model
//! relink`, and `init` on a model. The library halves are
//! `dc_job::model`'s tests; here the binary is run, its output is held
//! to the text below, and the project it saves is held to the one the
//! app's commands make of the same change.

use super::*;

use dc_app::Command as AppCommand;
use dc_import::model::{ModelFormat, read_heights, read_mesh};
use dc_job::model::{
    HeightmapChoice, MeshChoice, ModelEdit, Reread, SizeAxis, SizeLock, SourceFile, SourceStamp,
    Update, place_added, place_heightmap, place_mesh, relinked, update,
};
use dc_project::test_support::{sample_surface_finish, sample_surface_rough, tool_ball_3_175};
use dc_project::{InstanceId, MeshUnits, ModelId, ModelShape, OperationId, ToolId, UpAxis};

/// Copies `tests/fixtures/models/<name>` into `dir` as `as_name`.
fn copy_model(dir: &Path, name: &str, as_name: &str) -> PathBuf {
    copy_fixture(dir, &format!("models/{name}"), as_name)
}

/// What the project records of the file `path` under the name `recorded`.
fn source_of(path: &Path, recorded: &str) -> SourceFile {
    SourceFile {
        path: recorded.to_owned(),
        stamp: SourceStamp::of(&std::fs::read(path).expect("model readable")),
    }
}

/// The project a saving command starts from: the file's, with every
/// enabled Profile's tab request placed, as every saving command does.
fn as_saved(dcv: &Path) -> Project {
    dc_cam::placed_tabs::place_requests(&load_file(dcv).project)
        .expect("tabs place")
        .0
}

/// The maintainer's report on phase 7: `model add` on a project whose
/// stock has no thickness yet adds the model, as the window does, its
/// top at the stock top, which stands at the stock's bottom until the
/// thickness is set, and says so: a hand edit of the thickness does not
/// move a model, so it says how to put the model back at the top.
#[test]
fn add_before_the_thickness() {
    let dir = work_dir("model_add_before_the_thickness");
    copy_model(&dir, "cube.stl", "cube.stl");
    copy_model(&dir, "gradient.png", "gradient.png");
    let dcv = init_coaster(&dir);
    assert_eq!(load_file(&dcv).project.stock.thickness_mm, None);
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "cube.stl", "--units", "mm"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Added model m1 `cube` to coaster.dcv: mesh, 10.000 × 10.000 × 10.000 mm, top 0.000 mm \
         below the stock top, from cube.stl.\n\
         The stock has no thickness yet: the model's top is placed at the stock's bottom. After \
         setting stock.thickness_mm, run `dreamcarve model set coaster.dcv m1 --top 0` to put it \
         at the stock top.\n"
    );
    let out = run(
        &dir,
        &[
            "model",
            "add",
            "coaster.dcv",
            "gradient.png",
            "--width",
            "40",
            "--depth",
            "3",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let project = load_file(&dcv).project;
    let heights: Vec<_> = project
        .instances
        .iter()
        .filter(|i| project.definitions[&i.definition].model.is_some())
        .map(|i| (i.z_top_mm, i.z_bottom_mm))
        .collect();
    assert_eq!(heights, [(Some(0.0), Some(-10.0)), (Some(0.0), Some(-3.0))]);
    std::fs::remove_dir_all(&dir).ok();
}

/// Acceptance 162, 169 and 193, capability 153.
///
/// - An STL says nothing of its units: without `--units` it is refused
///   (exit 2) with a message that says why, and the project is not
///   touched.
/// - `model add` prints the model's id, kind, size, Top and source, and
///   saves the project the app's `AddModels` makes: the source is
///   recorded relative to the project, `cube.stl` beside it and
///   `models/gradient.png` below it.
/// - `model list` is a table of name, kind, size, Top and source.
/// - `model set` saves what the app's `SetModel` steps make: a height
///   alone, a Top, and a heightmap inverted and resized.
/// - A model that is not there, a heightmap's setting on a mesh, and no
///   setting at all are usage errors that write nothing.
#[test]
fn add_list_set() {
    let dir = work_dir("model_add_list_set");
    let cube = copy_model(&dir, "cube.stl", "cube.stl");
    std::fs::create_dir(dir.join("models")).expect("a folder below the project");
    let gradient = copy_model(&dir, "gradient.png", "models/gradient.png");

    let bare = init_coaster(&dir);
    let mut project = load_file(&bare).project;
    project.stock.thickness_mm = Some(12.0);
    std::fs::write(&bare, save(&project).expect("project saves")).expect("dcv written");
    let dcv = bare;
    let untouched = std::fs::read(&dcv).expect("dcv readable");

    // Units are never guessed.
    let out = run(&dir, &["model", "add", "coaster.dcv", "cube.stl"]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert_eq!(
        stderr(&out),
        "error: cube.stl does not say what its units are, and DreamCarve does not guess a size: \
         pass `--units` with `mm`, `cm`, `m`, `inch` or `ft`\n"
    );
    assert_eq!(std::fs::read(&dcv).expect("dcv readable"), untouched);

    // `model add`, a mesh.
    let before = as_saved(&dcv);
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "cube.stl", "--units", "mm"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Added model m1 `cube` to coaster.dcv: mesh, 10.000 × 10.000 × 10.000 mm, top 0.000 mm \
         below the stock top, from cube.stl.\n"
    );
    let file = read_mesh(&std::fs::read(&cube).expect("readable"), ModelFormat::Stl)
        .expect("the cube reads");
    let choice = MeshChoice {
        name: "cube".into(),
        units: Some(MeshUnits::Mm),
        up: UpAxis::Z,
        flipped: false,
    };
    let placed =
        place_mesh(&before, &file, &choice, Some(&source_of(&cube, "cube.stl"))).expect("placed");
    let cube_instance = placed.instances[0].id.clone();
    let app = AppCommand::AddModels(placed)
        .apply(&before)
        .expect("the app adds it");
    assert_eq!(
        load_file(&dcv).project,
        app,
        "the CLI's project is the app's"
    );
    let recorded = app.models[0].source.as_ref().expect("a source");
    assert_eq!(recorded.path, "cube.stl");
    assert_eq!(recorded.bytes, 684);
    assert!(!recorded.follow);

    // `model add`, a heightmap in a folder below the project.
    let before = as_saved(&dcv);
    let out = run(
        &dir,
        &[
            "model",
            "add",
            "coaster.dcv",
            "models/gradient.png",
            "--width",
            "40",
            "--depth",
            "3",
            "--name",
            "ramp",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Added model m2 `ramp` to coaster.dcv: heightmap, 40.000 × 10.000 × 3.000 mm, top 0.000 \
         mm below the stock top, from models/gradient.png.\n"
    );
    let heights = read_heights(
        &std::fs::read(&gradient).expect("readable"),
        ModelFormat::Png,
    )
    .expect("the gradient reads");
    let choice = HeightmapChoice {
        name: "ramp".into(),
        width_mm: 40.0,
        height_mm: None,
        top_mm: 0.0,
        depth_mm: 3.0,
        inverted: false,
        gamma: 1.0,
        smoothing_px: 0.0,
    };
    let placed = place_heightmap(
        &before,
        &heights,
        &choice,
        Some(&source_of(&gradient, "models/gradient.png")),
    )
    .expect("placed");
    let app = AppCommand::AddModels(placed)
        .apply(&before)
        .expect("the app adds it");
    assert_eq!(
        load_file(&dcv).project,
        app,
        "the CLI's project is the app's"
    );

    // `model list`.
    let out = run(&dir, &["model", "list", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "ID  NAME  KIND       SIZE_MM               TOP_MM  SOURCE               STATE\n\
         m1  cube  mesh       10.000x10.000x10.000  0.000   cube.stl             same\n\
         m2  ramp  heightmap  40.000x10.000x3.000   0.000   models/gradient.png  same\n"
    );

    // `model set`: a height alone, and a Top.
    let before = as_saved(&dcv);
    let out = run(
        &dir,
        &[
            "model",
            "set",
            "coaster.dcv",
            "cube",
            "--size-z",
            "5",
            "--unlock",
            "--top",
            "1",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Changed model m1 `cube` in coaster.dcv: mesh, 10.000 × 10.000 × 5.000 mm, top 1.000 mm \
         below the stock top.\n"
    );
    let m1 = ModelId::new("m1");
    let mut app = before;
    for edit in [
        ModelEdit::Size {
            instance: cube_instance.clone(),
            axis: SizeAxis::Z,
            size_mm: 5.0,
            lock: SizeLock::Unlocked,
        },
        ModelEdit::Top {
            instance: cube_instance.clone(),
            top_mm: 1.0,
        },
    ] {
        app = AppCommand::SetModel {
            id: m1.clone(),
            edit,
        }
        .apply(&app)
        .expect("the app changes it");
    }
    let saved = load_file(&dcv).project;
    assert_eq!(saved, app, "the CLI's project is the app's");
    let cube_placed = saved
        .instances
        .iter()
        .find(|i| i.id == cube_instance)
        .expect("the cube's instance");
    assert_eq!(
        (cube_placed.z_top_mm, cube_placed.z_bottom_mm),
        (Some(11.0), Some(6.0))
    );

    // `model set` on the heightmap, by its id: inverted, and wider.
    let before = as_saved(&dcv);
    let out = run(
        &dir,
        &[
            "model",
            "set",
            "coaster.dcv",
            "m2",
            "--invert",
            "true",
            "--width",
            "80",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Changed model m2 `ramp` in coaster.dcv: heightmap, 80.000 × 20.000 × 3.000 mm, top 0.000 \
         mm below the stock top.\n"
    );
    let m2 = ModelId::new("m2");
    let mut app = before;
    for edit in [
        ModelEdit::Footprint {
            width_mm: Some(80.0),
            height_mm: None,
        },
        ModelEdit::Invert,
    ] {
        app = AppCommand::SetModel {
            id: m2.clone(),
            edit,
        }
        .apply(&app)
        .expect("the app changes it");
    }
    let saved = load_file(&dcv).project;
    assert_eq!(saved, app, "the CLI's project is the app's");
    let ModelShape::Heightmap(ramp) = &saved.models[1].shape else {
        panic!("a heightmap");
    };
    assert!(!ramp.white_is_high, "inverted");

    // Usage errors write nothing.
    let untouched = std::fs::read(&dcv).expect("dcv readable");
    for (args, says) in [
        (
            &["model", "set", "coaster.dcv", "plaque", "--top", "1"][..],
            "no model named `plaque`",
        ),
        (
            &["model", "set", "coaster.dcv", "cube", "--gamma", "2"][..],
            "is not a heightmap",
        ),
        (
            &["model", "set", "coaster.dcv", "cube", "--size-x", "0"][..],
            "above 0",
        ),
        (
            &["model", "set", "coaster.dcv", "cube"][..],
            "nothing to change",
        ),
        (
            &[
                "model",
                "add",
                "coaster.dcv",
                "cube.stl",
                "--units",
                "mm",
                "--width",
                "5",
            ][..],
            "picture of heights only",
        ),
        (
            &[
                "model",
                "add",
                "coaster.dcv",
                "models/gradient.png",
                "--width",
                "40",
            ][..],
            "--depth",
        ),
        (
            &[
                "model",
                "add",
                "coaster.dcv",
                "coaster.svg",
                "--units",
                "mm",
            ][..],
            // An SVG is a contour heightmap to `model add` (contour
            // heightmap addendum, capability 180), sized by its page.
            "apply to a mesh only",
        ),
    ] {
        let out = run(&dir, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        assert!(stderr(&out).contains(says), "{args:?}: {}", stderr(&out));
        assert_eq!(
            std::fs::read(&dcv).expect("dcv readable"),
            untouched,
            "{args:?}"
        );
    }

    // The project is still one `check` reads, with no complaint about a
    // model.
    let out = run(&dir, &["check", "coaster.dcv"]);
    assert!(!stderr(&out).contains("model"), "{}", stderr(&out));
}

/// Capabilities 128 and 153: `init` on a model starts the project *New
/// from model…* starts. The stock is sized round the model as round a
/// drawing, 10 mm from every edge, and takes its thickness from the
/// model's height, so the model's top is the stock's top and its bottom
/// the stock's bottom; no tool and no operation. An STL needs `--units`.
/// A picture is a heightmap when `--depth` says its brightness is height
/// (the thickness is Top and Depth together), and a
/// 3MF of two build items is a group of two models.
#[test]
fn init_on_a_model_sizes_the_stock_and_takes_its_thickness() {
    let dir = work_dir("init_on_a_model_sizes_the_stock_and_takes_its_thickness");
    copy_model(&dir, "cube.stl", "cube.stl");
    copy_model(&dir, "gradient.png", "gradient.png");
    copy_model(&dir, "two-items-inch.3mf", "pair.3mf");

    let out = run(&dir, &["init", "cube.stl"]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(stderr(&out).contains("--units"), "{}", stderr(&out));
    assert!(!dir.join("cube.dcv").exists(), "nothing is written");

    let out = run(&dir, &["init", "cube.stl", "--units", "mm"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Wrote cube.dcv: stock 30.00 × 30.00 × 10.00 mm, post-processor grblhal, 1 model(s) from \
         cube.stl.\n\
         Added model m1 `cube` to cube.dcv: mesh, 10.000 × 10.000 × 10.000 mm, top 0.000 mm \
         below the stock top, from cube.stl.\n\
         Next: add a tool and the operations that cut the model, then run `dreamcarve check \
         cube.dcv`.\n"
    );
    let project = load_file(&dir.join("cube.dcv")).project;
    assert_eq!(project.name, "cube");
    assert_eq!(
        (
            project.stock.width_mm,
            project.stock.height_mm,
            project.stock.thickness_mm
        ),
        (30.0, 30.0, Some(10.0))
    );
    let [instance] = project.instances.as_slice() else {
        panic!("one instance, not {:?}", project.instances);
    };
    assert_eq!(instance.transform, Transform::translate(10.0, 10.0));
    assert_eq!(
        (instance.z_top_mm, instance.z_bottom_mm),
        (Some(10.0), Some(0.0))
    );
    assert_eq!(instance.id, InstanceId::new("i1"));
    let [model] = project.models.as_slice() else {
        panic!("one model, not {:?}", project.models);
    };
    assert_eq!(model.source.as_ref().expect("a source").path, "cube.stl");
    assert!(project.tools.is_empty() && project.operations.is_empty());
    assert!(project.bitmaps.is_empty());

    // Never over a project that is there.
    let out = run(&dir, &["init", "cube.stl", "--units", "mm"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("already exists"), "{}", stderr(&out));

    // A picture whose brightness is height.
    let out = run(
        &dir,
        &["init", "gradient.png", "--width", "50", "--depth", "4"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let project = load_file(&dir.join("gradient.dcv")).project;
    assert!(project.bitmaps.is_empty(), "a model, not a bitmap");
    assert!(matches!(project.models[0].shape, ModelShape::Heightmap(_)));
    assert_eq!(
        (
            project.stock.width_mm,
            project.stock.height_mm,
            project.stock.thickness_mm
        ),
        (70.0, 32.5, Some(4.0))
    );
    assert_eq!(
        (
            project.instances[0].z_top_mm,
            project.instances[0].z_bottom_mm
        ),
        (Some(4.0), Some(0.0))
    );

    // A 3MF states its units, and its two build items are two models.
    let out = run(&dir, &["init", "pair.3mf"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let project = load_file(&dir.join("pair.dcv")).project;
    assert_eq!(project.models.len(), 2);
    let [group] = project.groups.as_slice() else {
        panic!("one group, not {:?}", project.groups);
    };
    assert_eq!(group.name, "pair");
    assert!(
        project
            .instances
            .iter()
            .all(|i| i.group.as_ref() == Some(&group.id))
    );
    // 3 inches tall: the stock is as thick.
    assert_eq!(project.stock.thickness_mm, Some(76.2));
    let errors: Vec<_> = dc_project::validate(&project)
        .into_iter()
        .filter(dc_project::Problem::is_error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");

    // A model's flags on a drawing are refused.
    std::fs::copy(repo_fixture("coaster.svg"), dir.join("coaster.svg")).expect("svg copied");
    let out = run(&dir, &["init", "coaster.svg", "--up", "y"]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(stderr(&out).contains("models only"), "{}", stderr(&out));
}

/// A text STL of `boxes`, each `[x0, y0, z0, x1, y1, z1]`: twelve
/// triangles a box, wound counter-clockwise from outside, one after
/// another, so each box is a body in the order given.
fn boxes_stl(boxes: &[[f64; 6]]) -> String {
    const FACES: [[usize; 3]; 12] = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    let mut text = String::from("solid boxes\n");
    for &[x0, y0, z0, x1, y1, z1] in boxes {
        let corners = [
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
        ];
        for face in FACES {
            text.push_str("  facet normal 0 0 0\n    outer loop\n");
            for corner in face {
                let [x, y, z] = corners.get(corner).expect("one of eight corners");
                text.push_str(&format!("      vertex {x} {y} {z}\n"));
            }
            text.push_str("    endloop\n  endfacet\n");
        }
    }
    text.push_str("endsolid boxes\n");
    text
}

/// What the file `path`, recorded as `recorded`, changes in `project`
/// when it is read again: `dc_job::model::update` on its bytes, as the
/// app works it out.
fn reread(project: &Project, path: &Path, recorded: &str) -> Update {
    let bytes = std::fs::read(path).expect("model readable");
    let file = read_mesh(&bytes, ModelFormat::Stl).expect("the mesh reads");
    update(
        project,
        recorded,
        &Reread::Mesh(file),
        SourceStamp::of(&bytes),
    )
    .expect("the update is worked out")
}

/// The coaster with a stock `thickness_mm` thick.
fn thick_coaster(dir: &Path, thickness_mm: f64) -> PathBuf {
    let dcv = init_coaster(dir);
    let mut project = load_file(&dcv).project;
    project.stock.thickness_mm = Some(thickness_mm);
    std::fs::write(&dcv, save(&project).expect("project saves")).expect("dcv written");
    dcv
}

/// The STATE column of `model list`, a row for each model.
fn states(dir: &Path) -> Vec<String> {
    let out = run(dir, &["model", "list", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let text = stdout(&out);
    let header = text.lines().next().expect("a header");
    let column = header.find("STATE").expect("a STATE column");
    text.lines()
        .skip(1)
        .map(|line| line.get(column..).unwrap_or("").trim().to_owned())
        .collect()
}

/// The lines of `check` that warn of a changed source.
fn source_warnings(dir: &Path) -> Vec<String> {
    let out = run(dir, &["check", "coaster.dcv"]);
    stdout(&out)
        .lines()
        .filter(|line| line.contains("model_source_changed"))
        .map(str::to_owned)
        .collect()
}

/// Acceptance 169, 170 and 193, capabilities 137, 138 and 153: Sam's
/// script. A 30 × 20 × 4 tray is added from `tray.stl`, stood on its
/// long edge, squashed to half its height, moved and turned in plan, and
/// named by a Surface Rough and a Surface Finish.
///
/// - With the file as it was, `model list` says `same`, `check` does
///   not warn, and `model update` says there is nothing to update and
///   leaves the project file's bytes alone.
/// - The tray is made 8 mm deeper in the file: `model list` says
///   `changed` and `check` warns. `model update` says what changed and
///   saves the project the app's `UpdateModels` makes of the same file:
///   placement, turn, scale and both operations as they were, the
///   height following the file. After it nothing is changed any more.
/// - With the file deleted the model is `not found`, which is no
///   warning; `model update` leaves everything alone and says so, and
///   asked for that model by name it fails.
#[test]
fn update_equals_the_apps_update() {
    let dir = work_dir("model_update_equals_the_apps_update");
    let dcv = thick_coaster(&dir, 20.0);
    let tray = dir.join("tray.stl");
    std::fs::write(&tray, boxes_stl(&[[0.0, 0.0, 0.0, 30.0, 20.0, 4.0]])).expect("written");
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "tray.stl", "--units", "mm"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let out = run(
        &dir,
        &[
            "model",
            "set",
            "coaster.dcv",
            "tray",
            "--turn-x",
            "90",
            "--size-z",
            "10",
            "--unlock",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    // Moved and turned in plan, and cut by a rough and a finish.
    let mut project = load_file(&dcv).project;
    let placing = project.instances.last().expect("the tray").id.clone();
    project.instances.last_mut().expect("the tray").transform =
        Transform::rotate(0.5).then(Transform::translate(40.0, 25.0));
    let mut ball = tool_ball_3_175();
    ball.id = ToolId::new("t9");
    let mut rough = sample_surface_rough();
    rough.id = OperationId::new("o8");
    rough.targets = vec![placing.clone()];
    rough.tool = project.tools[0].id.clone();
    let mut finish = sample_surface_finish();
    finish.id = OperationId::new("o9");
    finish.targets = vec![placing.clone()];
    finish.tool = ball.id.clone();
    project.tools.push(ball);
    project.operations.push(Operation::SurfaceRough(rough));
    project.operations.push(Operation::SurfaceFinish(finish));
    std::fs::write(&dcv, save(&project).expect("project saves")).expect("dcv written");

    // The file as it was.
    let untouched = std::fs::read(&dcv).expect("dcv readable");
    assert_eq!(states(&dir), ["same"]);
    assert_eq!(source_warnings(&dir), [""; 0]);
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Nothing to update: no model's file has changed.\n"
    );
    assert_eq!(std::fs::read(&dcv).expect("dcv readable"), untouched);

    // The tray, 8 mm deeper.
    std::fs::write(&tray, boxes_stl(&[[0.0, 0.0, 0.0, 30.0, 28.0, 4.0]])).expect("written");
    assert_eq!(states(&dir), ["changed"]);
    assert_eq!(
        source_warnings(&dir),
        [
            "warning: model_source_changed: tray.stl has changed since `tray` was read from it. \
             The program is made from the model in the project, not from the file: run \
             `dreamcarve model update` to take the file's."
        ]
    );
    assert_eq!(
        std::fs::read(&dcv).expect("dcv readable"),
        untouched,
        "looking changes nothing"
    );

    let before = as_saved(&dcv);
    let found = reread(&before, &tray, "tray.stl");
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        format!(
            "Updated model m1 `tray` in coaster.dcv from tray.stl: {}.\n",
            found.changes[0].line()
        )
    );
    assert!(
        found.changes[0].line().starts_with("Z 10.000 → 14.000 mm"),
        "{}",
        found.changes[0].line()
    );
    let app = AppCommand::UpdateModels(found)
        .apply(&before)
        .expect("the app takes the file");
    let after = load_file(&dcv).project;
    assert_eq!(after, app, "the CLI's project is the app's");
    let placed = |project: &Project| {
        project
            .instances
            .iter()
            .find(|i| i.id == placing)
            .expect("the tray")
            .clone()
    };
    let (was, is) = (placed(&before), placed(&after));
    assert_eq!(is.transform, was.transform);
    assert_eq!(is.z_top_mm, was.z_top_mm);
    assert_approx_eq!(
        is.z_top_mm.expect("a top") - is.z_bottom_mm.expect("a bottom"),
        14.0,
        1e-9
    );
    assert_eq!(after.operations, before.operations);
    let (ModelShape::Mesh(old), ModelShape::Mesh(new)) =
        (&before.models[0].shape, &after.models[0].shape)
    else {
        panic!("meshes");
    };
    assert_eq!(new.turn_x_deg.to_bits(), old.turn_x_deg.to_bits());
    assert_ne!(new.data, old.data);

    assert_eq!(states(&dir), ["same"]);
    assert_eq!(source_warnings(&dir), [""; 0]);
    let updated = std::fs::read(&dcv).expect("dcv readable");
    let out = run(&dir, &["model", "update", "coaster.dcv", "tray"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Nothing to update: no model's file has changed.\n"
    );
    assert_eq!(std::fs::read(&dcv).expect("dcv readable"), updated);

    // The file is deleted.
    std::fs::remove_file(&tray).expect("removed");
    assert_eq!(states(&dir), ["not found"]);
    assert_eq!(source_warnings(&dir), [""; 0]);
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stderr(&out),
        "note: tray.stl was not found: model m1 `tray` is left as it is\n"
    );
    assert_eq!(
        stdout(&out),
        "Nothing to update: no model's file has changed.\n"
    );
    assert_eq!(std::fs::read(&dcv).expect("dcv readable"), updated);
    let out = run(&dir, &["model", "update", "coaster.dcv", "tray"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("tray.stl was not found"),
        "{}",
        stderr(&out)
    );
    let out = run(&dir, &["model", "update", "coaster.dcv", "lid"]);
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert_eq!(std::fs::read(&dcv).expect("dcv readable"), updated);
}

/// S27, capability 137: *an update is never silent in a program*. The
/// quick start's coaster with the cube added exports. The cube's file
/// is then written again as text, the same cube in other bytes:
///
/// - `check` prints the warning and counts it, and still exits 0;
/// - `export` prints it and writes the very program it wrote before:
///   the program is the project's model, not the file's;
/// - `model update` finds the same model in the file, brings the
///   fingerprint up to date and changes nothing else, and the warning
///   is gone.
///
/// A file that no longer reads as a model, and one that is now a
/// picture, fail the update and leave the project alone.
#[test]
fn check_warns_of_a_changed_source() {
    let dir = work_dir("model_check_warns_of_a_changed_source");
    let dcv = init_coaster(&dir);
    fill_in(&dcv, 1000.0, 300.0, 18_000);
    let cube = copy_model(&dir, "cube.stl", "cube.stl");
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "cube.stl", "--units", "mm"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let export = ["export", "coaster.dcv", "--date", "2026-12-01"];
    let out = run(&dir, &export);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        !stderr(&out).contains("model_source_changed"),
        "{}",
        stderr(&out)
    );
    let program = std::fs::read(dir.join("coaster.nc")).expect("the program");
    let out = run(&dir, &["check", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    let quiet = stdout(&out);
    let count_of = |text: &str| -> usize {
        let line = text.lines().last().expect("a count line");
        let warnings = line.split(", ").nth(1).expect("the warnings");
        warnings
            .split(' ')
            .next()
            .and_then(|n| n.parse().ok())
            .expect("a number")
    };

    copy_model(&dir, "cube-ascii.stl", "cube.stl");
    let warning = "warning: model_source_changed: cube.stl has changed since `cube` was read \
                   from it. The program is made from the model in the project, not from the \
                   file: run `dreamcarve model update` to take the file's.";
    let out = run(&dir, &["check", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "a warning, never an error");
    let loud = stdout(&out);
    assert!(loud.lines().any(|line| line == warning), "{loud}");
    assert_eq!(count_of(&loud), count_of(&quiet) + 1, "{loud}");
    std::fs::remove_file(dir.join("coaster.nc")).expect("removed");
    let out = run(&dir, &export);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stderr(&out).lines().any(|line| line == warning),
        "{}",
        stderr(&out)
    );
    assert_eq!(
        std::fs::read(dir.join("coaster.nc")).expect("the program"),
        program,
        "the program is the project's model"
    );

    // Not a model any more, then a picture: refused, nothing written.
    let untouched = std::fs::read(&dcv).expect("dcv readable");
    std::fs::write(&cube, "solid cube\n  facet normal 0 0 0\n").expect("written");
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("cube.stl"), "{}", stderr(&out));
    copy_model(&dir, "gradient.png", "cube.stl");
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("is now a picture"),
        "{}",
        stderr(&out)
    );
    assert_eq!(std::fs::read(&dcv).expect("dcv readable"), untouched);

    // The same cube in other bytes.
    copy_model(&dir, "cube-ascii.stl", "cube.stl");
    let before = as_saved(&dcv);
    let found = reread(&before, &cube, "cube.stl");
    assert!(found.changes.is_empty());
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Model m1 `cube` in coaster.dcv is the same in cube.stl.\n"
    );
    let after = load_file(&dcv).project;
    assert_eq!(
        after,
        AppCommand::UpdateModels(found)
            .apply(&before)
            .expect("the app takes the file")
    );
    assert_eq!(after.models[0].shape, before.models[0].shape);
    let out = run(&dir, &["check", "coaster.dcv"]);
    assert_eq!(stdout(&out), quiet);
}

/// Acceptance 171 and 193, capabilities 136, 138, 139 and 153, on an
/// STL of two boxes, which is two bodies in the order they are written.
///
/// - The second box grows: `model update` updates the second model and
///   says the first is the same.
/// - A third box appears: it is offered and not added; `--add-new` adds
///   it as the app's `AddModels` of `place_added` does.
/// - The second box goes: its model is listed, left as it is, and still
///   reported as changed.
/// - `model set --follow on` is the app's Update automatically switch.
/// - `model relink` points a model at another file and keeps what it
///   was made from, so a file that holds something else is `changed`;
///   `--none` forgets the file. Neither a file nor `--none`, a file
///   that is not there, and following no file are refused.
#[test]
fn update_with_several_bodies_and_relink() {
    let dir = work_dir("model_update_with_several_bodies_and_relink");
    let dcv = thick_coaster(&dir, 20.0);
    let pair = dir.join("pair.stl");
    let first = [0.0, 0.0, 0.0, 10.0, 10.0, 10.0];
    let second = [20.0, 0.0, 0.0, 25.0, 5.0, 4.0];
    std::fs::write(&pair, boxes_stl(&[first, second])).expect("written");
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "pair.stl", "--units", "mm"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(states(&dir), ["same", "same"]);

    // The second body changes.
    let grown = [20.0, 0.0, 0.0, 25.0, 5.0, 6.0];
    std::fs::write(&pair, boxes_stl(&[first, grown])).expect("written");
    assert_eq!(states(&dir), ["changed", "changed"]);
    let before = as_saved(&dcv);
    let found = reread(&before, &pair, "pair.stl");
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Model m1 `pair 1` in coaster.dcv is the same in pair.stl.\n\
         Updated model m2 `pair 2` in coaster.dcv from pair.stl: Z 4.000 → 6.000 mm.\n"
    );
    let after = load_file(&dcv).project;
    assert_eq!(
        after,
        AppCommand::UpdateModels(found)
            .apply(&before)
            .expect("the app takes the file")
    );
    assert_eq!(after.models[0].shape, before.models[0].shape);

    // A third body is offered, then added.
    let third = [0.0, 30.0, 0.0, 8.0, 38.0, 3.0];
    std::fs::write(&pair, boxes_stl(&[first, grown, third])).expect("written");
    let before = as_saved(&dcv);
    let found = reread(&before, &pair, "pair.stl");
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Model m1 `pair 1` in coaster.dcv is the same in pair.stl.\n\
         Model m2 `pair 2` in coaster.dcv is the same in pair.stl.\n\
         pair.stl has a new body (3): `--add-new` adds it as a model.\n"
    );
    let offered = AppCommand::UpdateModels(found.clone())
        .apply(&before)
        .expect("the app takes the file");
    assert_eq!(load_file(&dcv).project, offered);
    assert_eq!(offered.models.len(), 2, "nothing is added unasked");
    // The update is taken already; the new body is still the file's.
    let before = as_saved(&dcv);
    let found = reread(&before, &pair, "pair.stl");
    let out = run(&dir, &["model", "update", "coaster.dcv", "--add-new"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Added model m3 `pair 3` to coaster.dcv: mesh, 8.000 × 8.000 × 3.000 mm, top 0.000 mm \
         below the stock top, from pair.stl.\n"
    );
    let placed = place_added(&before, &found).expect("the new body is placed");
    let mut written = load_file(&dcv).project;
    assert_eq!(
        written,
        AppCommand::AddModels(placed)
            .apply(&before)
            .expect("the app adds it")
    );
    assert_eq!(written.models.len(), 3);
    assert_eq!(states(&dir), ["same", "same", "same"]);

    // The second body goes: the third is now the second in the file.
    std::fs::write(&pair, boxes_stl(&[first, third])).expect("written");
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Model m1 `pair 1` in coaster.dcv is the same in pair.stl.\n\
         Updated model m2 `pair 2` in coaster.dcv from pair.stl: Z 6.000 → 3.000 mm · outline \
         changed.\n\
         Body 3 of pair.stl is gone: model m3 `pair 3` is left as it is.\n"
    );
    assert_eq!(states(&dir), ["same", "same", "changed"]);
    let settled = std::fs::read(&dcv).expect("dcv readable");
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Body 3 of pair.stl is gone: model m3 `pair 3` is left as it is.\n\
         Nothing to update: no model's file has changed.\n"
    );
    assert_eq!(std::fs::read(&dcv).expect("dcv readable"), settled);

    // Update automatically.
    let before = as_saved(&dcv);
    let out = run(
        &dir,
        &["model", "set", "coaster.dcv", "m1", "--follow", "on"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let follow = |on| AppCommand::SetModel {
        id: ModelId::new("m1"),
        edit: ModelEdit::Follow(on),
    };
    written = load_file(&dcv).project;
    assert_eq!(written, follow(true).apply(&before).expect("switched on"));
    assert!(written.models[0].source.as_ref().expect("a source").follow);

    // Relink: the same body elsewhere, then another.
    std::fs::create_dir(dir.join("v2")).expect("a folder");
    let moved = dir.join("v2").join("one.stl");
    std::fs::write(&moved, boxes_stl(&[[0.0, 0.0, 0.0, 10.0, 10.0, 12.0]])).expect("written");
    let before = as_saved(&dcv);
    let out = run(
        &dir,
        &["model", "relink", "coaster.dcv", "pair 1", "v2/one.stl"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Model m1 `pair 1` in coaster.dcv is linked to v2/one.stl. The file is not what the \
         model was made from: `dreamcarve model update` takes it.\n"
    );
    let source = relinked(
        &before.models[0],
        "v2/one.stl".into(),
        SourceStamp::of(&std::fs::read(&moved).expect("readable")),
    );
    assert!(source.follow, "the switch stays");
    let relink = AppCommand::RelinkModel {
        id: ModelId::new("m1"),
        source: Some(source),
    };
    assert_eq!(
        load_file(&dcv).project,
        relink.apply(&before).expect("the app relinks")
    );
    assert_eq!(states(&dir), ["changed", "same", "changed"]);
    let out = run(&dir, &["model", "update", "coaster.dcv", "m1"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Updated model m1 `pair 1` in coaster.dcv from v2/one.stl: Z 10.000 → 12.000 mm.\n"
    );
    assert_eq!(states(&dir), ["same", "same", "changed"]);

    let untouched = std::fs::read(&dcv).expect("dcv readable");
    for (args, code) in [
        (vec!["model", "relink", "coaster.dcv", "m1"], 2),
        (
            vec!["model", "relink", "coaster.dcv", "m1", "v2/none.stl"],
            1,
        ),
        (
            vec!["model", "relink", "coaster.dcv", "lid", "v2/one.stl"],
            2,
        ),
    ] {
        let out = run(&dir, &args);
        assert_eq!(out.status.code(), Some(code), "{args:?}: {}", stderr(&out));
        assert_eq!(std::fs::read(&dcv).expect("dcv readable"), untouched);
    }
    let before = as_saved(&dcv);
    let out = run(&dir, &["model", "relink", "coaster.dcv", "m3", "--none"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Model m3 `pair 3` in coaster.dcv is no longer linked to a file.\n"
    );
    let unlink = AppCommand::RelinkModel {
        id: ModelId::new("m3"),
        source: None,
    };
    assert_eq!(
        load_file(&dcv).project,
        unlink.apply(&before).expect("the app unlinks")
    );
    assert_eq!(states(&dir), ["same", "same", "-"]);
    let out = run(
        &dir,
        &["model", "set", "coaster.dcv", "m3", "--follow", "on"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(stderr(&out).contains("no source file"), "{}", stderr(&out));
}

/// The security rule of "Algorithms → Links" (capabilities 136 and
/// 137): what a project records is not trusted. A project whose model
/// records a network path, as one from a stranger may, and one that
/// records a path out of its folder:
///
/// - `model list` says the path is not followed, and nothing reads it;
/// - `check` and `export` print no warning for it: it is not a changed
///   source;
/// - `model update` leaves the model alone and says how to update it;
///   asked for that model by name it fails;
/// - `model update <project> <model> --from <file>` is the user naming
///   a file, and updates the model from it as the app's `UpdateModels`
///   does, the recorded path staying what it was;
/// - `--from` without a model is refused.
#[test]
fn a_network_path_is_not_followed_and_update_from_reads_a_named_file() {
    let dir = work_dir("model_a_network_path_is_not_followed");
    let dcv = thick_coaster(&dir, 20.0);
    let cube = copy_model(&dir, "cube.stl", "cube.stl");
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "cube.stl", "--units", "mm"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    // The file changes, and would be reported if it were looked at.
    std::fs::write(&cube, boxes_stl(&[[0.0, 0.0, 0.0, 10.0, 10.0, 14.0]])).expect("written");
    assert_eq!(states(&dir), ["changed"]);

    for (recorded, state, what) in [
        (
            "//fileserver/share/cube.stl",
            "network path, not followed",
            "a network path",
        ),
        (r"\\.\COM1", "device path, not followed", "a device path"),
        (
            "../coaster/cube.stl",
            "outside the project's folder, not followed",
            "outside the project's folder",
        ),
    ] {
        let mut project = load_file(&dcv).project;
        project.models[0].source.as_mut().expect("a source").path = recorded.to_owned();
        std::fs::write(&dcv, save(&project).expect("project saves")).expect("dcv written");
        let untouched = std::fs::read(&dcv).expect("dcv readable");

        assert_eq!(states(&dir), [state]);
        assert_eq!(source_warnings(&dir), [""; 0]);
        let out = run(&dir, &["model", "update", "coaster.dcv"]);
        assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
        assert_eq!(
            stderr(&out),
            format!(
                "note: {recorded} is {what} and is not read unasked: model m1 `cube` is left \
                 as it is; `dreamcarve model update coaster.dcv m1 --from <file>` updates it \
                 from a file you name\n"
            )
        );
        assert_eq!(
            stdout(&out),
            "Nothing to update: no model's file has changed.\n"
        );
        let out = run(&dir, &["model", "update", "coaster.dcv", "cube"]);
        assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
        assert!(stderr(&out).contains("--from"), "{}", stderr(&out));
        assert_eq!(std::fs::read(&dcv).expect("dcv readable"), untouched);
    }

    // `--from` needs the model it is for.
    let untouched = std::fs::read(&dcv).expect("dcv readable");
    let out = run(
        &dir,
        &["model", "update", "coaster.dcv", "--from", "cube.stl"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert_eq!(std::fs::read(&dcv).expect("dcv readable"), untouched);

    // The user names the file.
    let before = as_saved(&dcv);
    let recorded = "../coaster/cube.stl";
    let found = reread(&before, &cube, recorded);
    let out = run(
        &dir,
        &[
            "model",
            "update",
            "coaster.dcv",
            "cube",
            "--from",
            "cube.stl",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        "Updated model m1 `cube` in coaster.dcv from cube.stl: Z 10.000 → 14.000 mm.\n"
    );
    let after = load_file(&dcv).project;
    assert_eq!(
        after,
        AppCommand::UpdateModels(found)
            .apply(&before)
            .expect("the app takes the file")
    );
    assert_eq!(
        after.models[0].source.as_ref().expect("a source").path,
        recorded,
        "the recorded path stays"
    );
    assert_eq!(states(&dir), ["outside the project's folder, not followed"]);
}

/// Capability 129 (the maintainer's decision of 2026-12-06): an STL's
/// numbers may be millimetres, centimetres, metres, inches or feet,
/// and each is multiplied by exactly 1, 10, 1000, 25.4 or 304.8. The
/// cube a quarter of a unit a side, made a project by `init --units`,
/// is that many millimetres a side, in a stock that thick, its model recorded in
/// that unit; the project is shown in inches for inches and feet and in
/// millimetres for the rest. `model add` and `model set` take the same
/// five. A drawing is in millimetres or inches: the other three are
/// refused for one, and nothing is written.
#[test]
fn a_mesh_is_in_one_of_five_units() {
    let dir = work_dir("a_mesh_is_in_one_of_five_units");
    // A cube a quarter of a unit a side, as a text STL: small enough to
    // stand on a stock in metres too.
    std::fs::write(dir.join("cube.stl"), cube_stl(0.25)).expect("the cube written");
    for (units, stored, factor, shown) in [
        ("mm", MeshUnits::Mm, 1.0, dc_project::Units::Mm),
        ("cm", MeshUnits::Cm, 10.0, dc_project::Units::Mm),
        ("m", MeshUnits::M, 1000.0, dc_project::Units::Mm),
        ("inch", MeshUnits::Inch, 25.4, dc_project::Units::Inch),
        ("ft", MeshUnits::Ft, 304.8, dc_project::Units::Inch),
    ] {
        let name = format!("cube-{units}.dcv");
        let out = run(&dir, &["init", "cube.stl", "--units", units, "-o", &name]);
        assert_eq!(out.status.code(), Some(0), "{units}: {}", stderr(&out));
        let side = format!("{0:.3} × {0:.3} × {0:.3} mm", 0.25 * factor);
        assert!(stdout(&out).contains(&side), "{units}: {}", stdout(&out));
        let project = load_file(&dir.join(&name)).project;
        assert_eq!(project.display_units, shown, "{units}");
        let thickness_mm = project.stock.thickness_mm.expect("a thickness");
        assert!(
            (thickness_mm - 0.25 * factor).abs() < 1e-9 * factor,
            "{units}: the stock is {thickness_mm} mm thick"
        );
        let dc_project::ModelShape::Mesh(mesh) = &project.models[0].shape else {
            panic!("a mesh");
        };
        assert_eq!(mesh.units, stored, "{units}");
        let size = project.models[0]
            .local_mesh()
            .expect("it reads")
            .expect("a mesh")
            .bounds();
        for side_mm in [
            size.max.x - size.min.x,
            size.max.y - size.min.y,
            size.max.z - size.min.z,
        ] {
            assert!(
                (side_mm - 0.25 * factor).abs() < 1e-9 * factor,
                "{units}: a side of {side_mm} mm"
            );
        }
    }

    // `model add` and `model set` take the same five.
    let dcv = init_coaster(&dir);
    let mut project = load_file(&dcv).project;
    project.stock.thickness_mm = Some(12.0);
    std::fs::write(&dcv, save(&project).expect("project saves")).expect("dcv written");
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "cube.stl", "--units", "cm"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("mesh, 2.500 × 2.500 × 2.500 mm"),
        "{}",
        stdout(&out)
    );
    let out = run(
        &dir,
        &["model", "set", "coaster.dcv", "cube", "--units", "inch"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let project = load_file(&dcv).project;
    let dc_project::ModelShape::Mesh(mesh) = &project.models[0].shape else {
        panic!("a mesh");
    };
    assert_eq!(mesh.units, MeshUnits::Inch);
    let height_mm = project.models[0].natural_height_mm().expect("a height");
    assert!((height_mm - 6.35).abs() < 1e-9, "{height_mm}");

    // A drawing is in millimetres or inches.
    for units in ["cm", "m", "ft"] {
        let out = run(
            &dir,
            &["init", "coaster.svg", "--units", units, "-o", "refused.dcv"],
        );
        assert_eq!(out.status.code(), Some(2), "{units}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("is for a mesh (.stl, .obj) only"),
            "{units}: {}",
            stderr(&out)
        );
        assert!(!dir.join("refused.dcv").exists(), "{units}");
    }
}

/// A cube of `side` units with a corner at the origin, as a text STL.
fn cube_stl(side: f64) -> String {
    let corner = |k: usize| {
        [
            if k & 1 == 0 { 0.0 } else { side },
            if k & 2 == 0 { 0.0 } else { side },
            if k & 4 == 0 { 0.0 } else { side },
        ]
    };
    // Each face as two triangles, wound outwards.
    let faces: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut text = String::from("solid cube\n");
    for [a, b, c, d] in faces {
        for triangle in [[a, b, c], [a, c, d]] {
            text.push_str("facet normal 0 0 0\nouter loop\n");
            for k in triangle {
                let [x, y, z] = corner(k);
                text.push_str(&format!("vertex {x} {y} {z}\n"));
            }
            text.push_str("endloop\nendfacet\n");
        }
    }
    text.push_str("endsolid cube\n");
    text
}

/// The maintainer's decision of 2026-12-09: a heightmap is placed by
/// `--top`, `--depth` and `--invert`. On an 18 mm stock `--depth 5`
/// alone (Top 0) puts it from 13 to 18 mm; `model set --top` keeps the
/// Depth, `--depth` keeps the Top, and `--invert true|false` says which
/// end is white without moving it. `--white-at` and `--black-at` are
/// refused, naming the flags that replaced them, and write nothing.
#[test]
fn top_depth_and_invert_from_the_command_line() {
    let dir = work_dir("model_top_depth_and_invert");
    copy_model(&dir, "gradient.png", "gradient.png");
    let dcv = thick_coaster(&dir, 18.0);
    let z = |dcv: &Path| {
        let project = load_file(dcv).project;
        let placed = project.instances.last().expect("an instance").clone();
        let ModelShape::Heightmap(heightmap) = &project.models[0].shape else {
            panic!("a heightmap");
        };
        (
            placed.z_top_mm.unwrap(),
            placed.z_bottom_mm.unwrap(),
            heightmap.white_is_high,
        )
    };
    let ok = |args: &[&str]| {
        let out = run(&dir, args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
    };
    ok(&[
        "model",
        "add",
        "coaster.dcv",
        "gradient.png",
        "--width",
        "40",
        "--depth",
        "5",
    ]);
    assert_eq!(z(&dcv), (18.0, 13.0, true));
    ok(&["model", "set", "coaster.dcv", "m1", "--top", "2"]);
    assert_eq!(z(&dcv), (16.0, 11.0, true));
    ok(&["model", "set", "coaster.dcv", "m1", "--depth", "3"]);
    assert_eq!(z(&dcv), (16.0, 13.0, true));
    ok(&["model", "set", "coaster.dcv", "m1", "--invert", "true"]);
    assert_eq!(z(&dcv), (16.0, 13.0, false));
    ok(&["model", "set", "coaster.dcv", "m1", "--invert", "true"]);
    assert_eq!(z(&dcv), (16.0, 13.0, false), "asked again, no change");

    let untouched = std::fs::read(&dcv).expect("dcv readable");
    for args in [
        &["model", "set", "coaster.dcv", "m1", "--white-at", "0"][..],
        &["model", "set", "coaster.dcv", "m1", "--black-at", "4"][..],
        &["model", "set", "coaster.dcv", "m1", "--depth", "0"][..],
        &[
            "model",
            "add",
            "coaster.dcv",
            "gradient.png",
            "--width",
            "40",
            "--white-at",
            "0",
            "--black-at",
            "5",
        ][..],
        &[
            "model",
            "add",
            "coaster.dcv",
            "gradient.png",
            "--width",
            "40",
            "--depth",
            "-1",
        ][..],
    ] {
        let out = run(&dir, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        let said = stderr(&out);
        if args.contains(&"--white-at") || args.contains(&"--black-at") {
            assert!(
                said.contains("replaced by --top, --depth and --invert"),
                "{said}"
            );
        } else {
            assert!(said.contains("depth_mm"), "{args:?}: {said}");
        }
        assert_eq!(std::fs::read(&dcv).expect("dcv readable"), untouched);
    }
    // `init` refuses the old flags the same way.
    let out = run(
        &dir,
        &[
            "init",
            "gradient.png",
            "--width",
            "50",
            "--white-at",
            "0",
            "--black-at",
            "4",
        ],
    );
    assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
    assert!(stderr(&out).contains("replaced by --top, --depth and --invert"));
    assert!(!dir.join("gradient.dcv").exists());
    std::fs::remove_dir_all(&dir).ok();
}
