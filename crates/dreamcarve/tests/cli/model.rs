// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Models (phase 7, slice 6; functional spec, capabilities 128 to 132,
//! 136 and 153, acceptance 162, 169 and 193;
//! `docs/specs/phase-7/design.md`, "Slices → 6"): `model add`, `model
//! list`, `model set`, and `init` on a model. The library halves are
//! `dc_job::model`'s tests; here the binary is run, its output is held
//! to the text below, and the project it saves is held to the one the
//! app's commands make of the same change.

use super::*;

use dc_app::Command as AppCommand;
use dc_import::model::{ModelFormat, read_heights, read_mesh};
use dc_job::model::{
    HeightmapChoice, MeshChoice, ModelEdit, SizeAxis, SizeLock, SourceFile, SourceStamp,
    place_heightmap, place_mesh,
};
use dc_project::{InstanceId, MeshUnits, ModelId, ModelShape, UpAxis};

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

/// Acceptance 162, 169 and 193, capability 153.
///
/// - An STL says nothing of its units: without `--units` it is refused
///   (exit 2) with a message that says why, and the project is not
///   touched. A stock with no thickness has no top to stand a model at.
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

    // No thickness, no stock top.
    let bare = init_coaster(&dir);
    let untouched = std::fs::read(&bare).expect("dcv readable");
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "cube.stl", "--units", "mm"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("thickness"), "{}", stderr(&out));
    assert_eq!(std::fs::read(&bare).expect("dcv readable"), untouched);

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
         pass `--units mm` or `--units inch`\n"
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
            "--white-at",
            "0",
            "--black-at",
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
        white_at_mm: 0.0,
        black_at_mm: 3.0,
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
        "ID  NAME  KIND       SIZE_MM               TOP_MM  SOURCE\n\
         m1  cube  mesh       10.000x10.000x10.000  0.000   cube.stl\n\
         m2  ramp  heightmap  40.000x10.000x3.000   0.000   models/gradient.png\n"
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
            "--white-at",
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
            "not a model",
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
/// A picture is a heightmap when `--white-at` and `--black-at` say its
/// brightness is height (the thickness is the deeper of the two), and a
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
