// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Contour heightmaps on the command line (contour heightmap addendum,
//! slice 41; capabilities 181 and 187, acceptance 215 and 219): `model
//! add` on one SVG or several, `model list`'s regions table, `model set`
//! with every contour flag, each saving the project the app's model
//! sheet and Properties make of the same choices; EPS and DXF refused by
//! name with the project untouched.

use super::*;

use dc_app::Command as AppCommand;
use dc_app::import::{ModelImport, Purpose as SheetPurpose};
use dc_job::model::{ContourEdit, ModelEdit, SourceFile, SourceStamp};
use dc_project::{GroupBy, InstanceId, ModelId, ModelShape, RestLevel};

/// A project `name` in `dir` with an 18 mm stock the pond's page, from
/// the coaster's.
fn pond_project(dir: &Path) -> PathBuf {
    let dcv = init_coaster(dir);
    let mut project = load_file(&dcv).project;
    project.stock.width_mm = 200.0;
    project.stock.height_mm = 140.0;
    project.stock.thickness_mm = Some(18.0);
    std::fs::write(&dcv, save(&project).expect("saves")).expect("written");
    dcv
}

/// The project a saving command starts from.
fn as_saved(dcv: &Path) -> Project {
    dc_cam::placed_tabs::place_requests(&load_file(dcv).project)
        .expect("tabs place")
        .0
}

fn source_of(path: &Path, recorded: &str) -> SourceFile {
    SourceFile {
        path: recorded.to_owned(),
        stamp: SourceStamp::of(&std::fs::read(path).expect("readable")),
    }
}

/// Acceptance 219: `model add`, `list` and `set` on the generated pond
/// give the project file the model sheet and Properties make.
#[test]
fn model_add_list_and_set_give_the_apps_project() {
    let dir = work_dir("contour_add_list_set");
    let svg = copy_fixture(&dir, "contour/pond-nested-mm.svg", "pond.svg");
    let dcv = pond_project(&dir);
    let before = as_saved(&dcv);
    let out = run(
        &dir,
        &[
            "model",
            "add",
            "coaster.dcv",
            "pond.svg",
            "--invert",
            "--depth",
            "7.5",
            "--margin",
            "3",
            "--rest",
            "bottom",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        stdout(&out).starts_with("Added model m1 `pond` to coaster.dcv: contour heightmap"),
        "{}",
        stdout(&out)
    );
    // The sheet, the same choices.
    let bytes = std::fs::read(&svg).expect("readable");
    let mut sheet = ModelImport::open_contour(
        vec![(
            "pond.svg".to_owned(),
            bytes,
            Some(source_of(&svg, "pond.svg")),
        )],
        SheetPurpose::Import,
    );
    sheet.set_inverted(true);
    sheet.set_depth_mm(Some(7.5));
    sheet
        .change_contour(&ContourEdit::Margin(3.0))
        .expect("a margin");
    sheet
        .change_contour(&ContourEdit::Rest(RestLevel::Bottom))
        .expect("a rest");
    let app = AppCommand::AddModels(sheet.placed(&before).expect("placed"))
        .apply(&before)
        .expect("the app adds it");
    assert_eq!(
        load_file(&dcv).project,
        app,
        "the CLI's project is the app's"
    );

    // `model list`: the regions, bottom first, and the Rest.
    let out = run(&dir, &["model", "list", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let listed = stdout(&out);
    assert!(
        listed.contains("Regions of m1 `pond` (by color, spaced evenly):"),
        "{listed}"
    );
    assert!(listed.contains("N     KEY"), "{listed}");
    assert!(listed.contains("rest"), "{listed}");
    assert_eq!(listed.matches(" yes ").count(), 6, "{listed}");

    // `model set`, each contour flag, against the app's SetModel.
    let (model, instance) = (
        ModelId::new("m1"),
        InstanceId::new(app.instances.last().unwrap().id.as_str()),
    );
    let ModelShape::Contour(contour) = &app.models[0].shape else {
        panic!("a contour heightmap");
    };
    let keys: Vec<String> = contour.rows.iter().map(|r| r.key.clone()).collect();
    let mut app = app;
    for (args, change) in [
        (
            vec!["--region", "3", "--below-top", "5.5"],
            ContourEdit::BelowTop {
                key: Some(keys[2].clone()),
                below_top_mm: 5.5,
            },
        ),
        (
            vec!["--region", "6", "--exclude"],
            ContourEdit::Include {
                key: keys[5].clone(),
                include: false,
            },
        ),
        (vec!["--space-evenly"], ContourEdit::SpaceEvenly),
        (vec!["--reverse"], ContourEdit::ReverseOrder),
        (vec!["--margin", "0"], ContourEdit::Margin(0.0)),
        (vec!["--rest", "top"], ContourEdit::Rest(RestLevel::Top)),
        (vec!["--group", "path"], ContourEdit::GroupBy(GroupBy::Path)),
        (
            vec!["--group", "color"],
            ContourEdit::GroupBy(GroupBy::Colour),
        ),
        (vec!["--group", "path"], ContourEdit::GroupBy(GroupBy::Path)),
        // The British spelling, which the flag took before, still reads.
        (
            vec!["--group", "colour"],
            ContourEdit::GroupBy(GroupBy::Colour),
        ),
    ] {
        let mut argv = vec!["model", "set", "coaster.dcv", "m1"];
        argv.extend(args.iter().copied());
        let out = run(&dir, &argv);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
        app = AppCommand::SetModel {
            id: model.clone(),
            edit: ModelEdit::Contour {
                instance: instance.clone(),
                change,
            },
        }
        .apply(&app)
        .expect("the app makes it");
        assert_eq!(load_file(&dcv).project, app, "{args:?}");
    }
    // A negative margin is refused by name, the file untouched.
    let untouched = std::fs::read(&dcv).expect("readable");
    let out = run(
        &dir,
        &["model", "set", "coaster.dcv", "m1", "--margin", "-1"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
    assert!(stderr(&out).contains("margin_mm"), "{}", stderr(&out));
    assert_eq!(std::fs::read(&dcv).expect("readable"), untouched);
}

/// Capability 173 and acceptance 210: one file a region, given in any
/// order, makes one model whose regions are the files in natural name
/// order, its source the first.
#[test]
fn several_svgs_make_one_model_in_natural_order() {
    let dir = work_dir("contour_several_files");
    let mut names = Vec::new();
    for k in [6, 1, 3, 2, 5, 4] {
        let name = format!("pond-stacked-L{k}.svg");
        copy_fixture(&dir, &format!("contour/{name}"), &name);
        names.push(name);
    }
    pond_project(&dir);
    let mut argv = vec!["model", "add", "coaster.dcv"];
    argv.extend(names.iter().map(String::as_str));
    argv.extend(["--depth", "7.5", "--name", "Pond"]);
    let out = run(&dir, &argv);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let project = load_file(&dir.join("coaster.dcv")).project;
    let model = project.models.last().expect("a model");
    let ModelShape::Contour(contour) = &model.shape else {
        panic!("a contour heightmap");
    };
    assert_eq!(contour.group_by, GroupBy::File);
    let keys: Vec<&str> = contour.rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(
        keys,
        (1..=6)
            .map(|k| format!("pond-stacked-L{k}.svg"))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        model.source.as_ref().map(|s| s.path.as_str()),
        Some("pond-stacked-L1.svg")
    );
    assert_eq!(contour.more_sources.len(), 5);
}

/// Capability 187 and acceptance 215: an EPS, a PostScript and a DXF
/// file given to `model add` are refused by name, nothing read past it,
/// the project untouched; a mesh or picture beside an SVG is refused.
#[test]
fn eps_and_dxf_given_as_a_model_are_refused_by_name() {
    let dir = work_dir("contour_eps_dxf_refused");
    let dcv = pond_project(&dir);
    let untouched = std::fs::read(&dcv).expect("readable");
    for name in ["lake.eps", "lake.ps", "lake.dxf"] {
        // Not even there: the name alone refuses it.
        let out = run(&dir, &["model", "add", "coaster.dcv", name]);
        assert_eq!(out.status.code(), Some(2), "{name}");
        let said = stderr(&out);
        assert!(said.contains(name) && said.contains("SVG"), "{said}");
        assert_eq!(std::fs::read(&dcv).expect("readable"), untouched);
    }
    copy_fixture(&dir, "contour/pond-nested-mm.svg", "pond.svg");
    let out = run(
        &dir,
        &["model", "add", "coaster.dcv", "pond.svg", "--units", "mm"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
    assert_eq!(std::fs::read(&dcv).expect("readable"), untouched);
}

/// Capability 179 and acceptance 216 on the command line: a layer file
/// of several changed on disk is `changed` in `model list`; `model
/// update` takes it, keeps the custom height and says what changed; a
/// file that gained a region says so.
#[test]
fn model_update_keeps_the_settings_and_says_what_changed() {
    let dir = work_dir("contour_update");
    let mut names = Vec::new();
    for k in 1..=6 {
        let name = format!("pond-stacked-L{k}.svg");
        copy_fixture(&dir, &format!("contour/{name}"), &name);
        names.push(name);
    }
    pond_project(&dir);
    let mut argv = vec!["model", "add", "coaster.dcv"];
    argv.extend(names.iter().map(String::as_str));
    argv.extend(["--depth", "7.5", "--name", "Pond"]);
    let out = run(&dir, &argv);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let out = run(
        &dir,
        &[
            "model",
            "set",
            "coaster.dcv",
            "Pond",
            "--region",
            "2",
            "--below-top",
            "5",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let before = load_file(&dir.join("coaster.dcv")).project;
    // The third layer moved half a millimetre.
    let third = dir.join("pond-stacked-L3.svg");
    let text = std::fs::read_to_string(&third).expect("readable");
    std::fs::write(
        &third,
        text.replacen("<path ", "<path transform=\"translate(0.5 0)\" ", 1),
    )
    .expect("written");
    let listed = stdout(&run(&dir, &["model", "list", "coaster.dcv"]));
    assert!(listed.contains("changed"), "{listed}");
    let out = run(&dir, &["model", "update", "coaster.dcv"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let said = stdout(&out);
    assert!(said.contains("regions changed: 1 of 6"), "{said}");
    let after = load_file(&dir.join("coaster.dcv")).project;
    let rows = |p: &Project| match &p.models.last().unwrap().shape {
        ModelShape::Contour(c) => (c.rows.clone(), c.custom),
        _ => panic!("a contour heightmap"),
    };
    assert_eq!(rows(&after), rows(&before));
    assert_eq!(after.instances, before.instances);
    let listed = stdout(&run(&dir, &["model", "list", "coaster.dcv"]));
    assert!(!listed.contains("changed"), "{listed}");
}
