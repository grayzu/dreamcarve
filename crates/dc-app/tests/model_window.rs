// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Slice 7 of phase 7 (`docs/specs/phase-7/design.md`, "Slices → 7" and
//! "Test plan → The window"; functional spec, capabilities 128 to 134
//! and 154, acceptance 162 to 167 and 194): what the window shows of a
//! model, without a window. The model sheet's state
//! (`dc_app::import::ModelImport`), a model in the Scene, its outline
//! picked, snapped to and measured, its Properties and the command each
//! field makes, the shape commands refused on it, and the simulation of
//! a project that has a model and no operation.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::import::{FileKind, ModelField, ModelImport, Purpose};
use dc_app::models::{self, ModelField as Field};
use dc_app::sim::{self, Blocked, SimState};
use dc_app::snap::Pointer;
use dc_app::test_support::Harness;
use dc_app::tool::{Adjust, Event, shape_size};
use dc_app::viewport::camera::Camera;
use dc_app::viewport::pick::{self, Hit, PICK_TOLERANCE_PX};
use dc_app::{App, Command, CommandError, Selection, Strings, Tool};
use dc_geometry::{Point, Rect, assert_approx_eq};
use dc_import::ImageFormat;
use dc_import::model::ModelFormat;
use dc_job::EstimateConfig;
use dc_job::model::{ModelEdit, placement};
use dc_project::test_support::relief_project;
use dc_project::{InstanceId, MeshUnits, ModelShape, Project, Stock, Units, UpAxis};

use common::{fixture, read};

/// What two lengths may differ by and be one, mm.
const TOL_MM: f64 = 1e-9;

fn id(s: &str) -> InstanceId {
    InstanceId::new(s)
}

/// A new project with a stock 100 × 80 mm and 20 mm thick.
fn stocked() -> Harness {
    let mut project = App::new_project().expect("a new project");
    project.stock = Stock {
        width_mm: 100.0,
        height_mm: 80.0,
        thickness_mm: Some(20.0),
        sides: dc_project::Sides::One,
    };
    Harness::from_project(project)
}

/// `dc_project`'s relief project, opened: a 6 mm stock with the mesh
/// `m1`, a 20 × 10 × 4 block placed by `i2` at (10, 50) from 2 to 6 mm,
/// and the heightmap `m2`, placed by `i3` at (60, 50) from 3 to 6 mm.
fn relief() -> Harness {
    let text = dc_project::save(&relief_project()).expect("the relief saves");
    Harness::open(text.as_bytes()).expect("the relief opens")
}

/// A binary STL of the block from the origin to (`x`, `y`, `z`): twelve
/// triangles wound counter-clockwise from outside, each with its own
/// corners, as an STL writes them.
fn block_stl(x: f32, y: f32, z: f32) -> Vec<u8> {
    let corner = |k: usize| {
        [
            if k & 1 == 0 { 0.0 } else { x },
            if k & 2 == 0 { 0.0 } else { y },
            if k & 4 == 0 { 0.0 } else { z },
        ]
    };
    // Each face as two triangles, seen from outside.
    let faces: [[usize; 3]; 12] = [
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    let mut bytes = vec![0_u8; 80];
    bytes.extend_from_slice(&12_u32.to_le_bytes());
    for face in faces {
        bytes.extend_from_slice(&[0_u8; 12]);
        for k in face {
            for value in corner(k) {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0_u8; 2]);
    }
    bytes
}

fn sheet(name: &str, bytes: &[u8]) -> ModelImport {
    let format = FileKind::as_model(name).expect("a model's name");
    ModelImport::open(format, name, bytes, None, Purpose::Import)
}

fn fixture_sheet(name: &str) -> ModelImport {
    let file = name.rsplit('/').next().unwrap();
    sheet(file, &read(&fixture(name)))
}

/// Capabilities 128 and 129, acceptance 162 and 194: an STL does not say
/// what its numbers are, so the sheet's button is off, with the reason
/// at Units, until the user chooses; DreamCarve does not guess a size.
/// The facts line reads the file's own numbers until then. Chosen, the
/// button adds one model, as one undo step that an undo takes away.
#[test]
fn the_sheet_waits_for_units() {
    let strings = Strings::english();
    let mut harness = stocked();
    let mut sheet = fixture_sheet("models/cube.stl");
    assert!(sheet.is_mesh() && sheet.is_read());
    assert!(sheet.units_required());
    assert_eq!(sheet.file_units(), None);
    assert_eq!(sheet.count(), 1);
    assert_eq!(
        sheet.facts(&strings, Units::Mm),
        "STL · 12 triangles · 1 body · 10 × 10 × 10, no units"
    );
    let blocked = sheet
        .blocked(&strings, harness.app.project())
        .expect("no units, no model");
    assert_eq!(blocked.field, Some(ModelField::Units));
    assert!(!blocked.waiting, "Units is marked, not hinted");
    assert!(
        blocked.reason.contains("does not say") && blocked.reason.contains("guess"),
        "{}",
        blocked.reason
    );
    // Pressed anyway, nothing is added.
    let refused = harness.app.import_model(&sheet).unwrap_err();
    assert!(matches!(refused, CommandError::NotImportable { .. }));
    assert!(harness.app.project().models.is_empty());

    sheet.set_units(Some(MeshUnits::Inch));
    assert_eq!(sheet.blocked(&strings, harness.app.project()), None);
    assert_eq!(
        sheet.facts(&strings, Units::Mm),
        "STL · 12 triangles · 1 body · 254 × 254 × 254 mm"
    );
    let label = harness.app.import_model(&sheet).expect("added");
    assert_eq!(label, "Add model “cube”");
    let project = harness.app.project();
    assert_eq!(project.models.len(), 1);
    let placed = project.instances.last().unwrap().id.clone();
    assert_eq!(
        harness.app.selection(),
        &Selection::Instances(vec![placed.clone()]),
        "the new model is selected"
    );
    let size = placement(project, &placed).unwrap().size_mm;
    assert_approx_eq!(size[2], 254.0, 1e-6);
    // One undo removes the model, its definition and its instance.
    assert!(harness.app.undo().is_some());
    assert!(harness.app.project().models.is_empty());
    assert!(
        harness
            .app
            .project()
            .instances
            .iter()
            .all(|i| i.id != placed)
    );
}

/// The maintainer's report on phase 7: a model is added before the
/// stock's thickness is set (or while it is 0), as a drawing is, and
/// the thickness set afterwards. The sheet's button is on, a mesh and a
/// heightmap are added with their tops at the stock top, and setting the
/// thickness lifts them with it, as one undo step; a Top set by hand
/// before the thickness is kept. Generation waits on the stock's own
/// problem meanwhile, and runs once the thickness is set.
#[test]
fn a_model_is_added_before_the_stock_has_a_thickness() {
    let strings = Strings::english();
    for thickness_mm in [None, Some(0.0)] {
        let mut project = App::new_project().expect("a new project");
        project.stock.thickness_mm = thickness_mm;
        let mut harness = Harness::from_project(project);
        let mut cube = fixture_sheet("models/cube.stl");
        cube.set_units(Some(MeshUnits::Mm));
        assert_eq!(cube.blocked(&strings, harness.app.project()), None);
        harness.app.import_model(&cube).expect("the cube is added");
        let cube_at = harness.app.project().instances.last().unwrap().id.clone();
        let mut ramp = fixture_sheet("models/gradient.png");
        ramp.set_width_mm(Some(80.0));
        ramp.set_depth_mm(Some(3.0));
        assert_eq!(ramp.blocked(&strings, harness.app.project()), None);
        harness
            .app
            .import_model(&ramp)
            .expect("the heightmap is added");
        let ramp_at = harness.app.project().instances.last().unwrap().id.clone();
        let read = placement(harness.app.project(), &cube_at).unwrap();
        assert_approx_eq!(read.top_mm.expect("a Top"), 0.0, TOL_MM);
        // Nothing generates without a thickness: the stock says why.
        harness.generate();
        assert!(
            harness
                .warnings()
                .iter()
                .any(|f| f.tier == dc_job::Tier::Error
                    && f.field.as_deref() == Some("stock.thickness_mm")),
            "{:?}",
            harness.warnings()
        );

        // The cube lowered by hand, 1 mm under the stock top.
        let cube_model = harness.app.project().models[0].id.clone();
        harness
            .run(Command::SetModel {
                id: cube_model,
                edit: ModelEdit::Top {
                    instance: cube_at.clone(),
                    top_mm: 1.0,
                },
            })
            .expect("a Top with no thickness");
        let before = harness.app.project().clone();

        let mut stock = before.stock.clone();
        stock.thickness_mm = Some(15.0);
        harness
            .run(Command::SetStock(stock))
            .expect("the thickness is set");
        let project = harness.app.project();
        let z = |id: &InstanceId| {
            let i = project.instances.iter().find(|i| &i.id == id).unwrap();
            (i.z_top_mm.unwrap(), i.z_bottom_mm.unwrap())
        };
        assert_eq!(z(&cube_at), (14.0, 4.0), "the hand-set Top is kept");
        assert_eq!(
            z(&ramp_at),
            (15.0, 12.0),
            "the heightmap's top is the stock top"
        );
        assert_approx_eq!(
            placement(project, &cube_at).unwrap().top_mm.unwrap(),
            1.0,
            TOL_MM
        );
        let after = project.clone();
        assert!(
            dc_project::validate(&after).iter().all(|p| !p.is_error()),
            "{:?}",
            dc_project::validate(&after)
        );

        // One step, undone and redone.
        harness.app.undo();
        assert_eq!(harness.app.project(), &before);
        harness.app.redo();
        assert_eq!(harness.app.project(), &after);
    }
}

/// Capability 130, acceptance 161 and 163: a 3MF states its unit, so
/// nothing is asked, and its two build items are two models in a group
/// named after the file; the button says how many it adds.
#[test]
fn a_3mf_states_its_units_and_adds_a_model_a_body() {
    let strings = Strings::english();
    let mut harness = stocked();
    let sheet = fixture_sheet("models/two-items-inch.3mf");
    assert!(!sheet.units_required());
    assert_eq!(
        sheet.file_units(),
        Some(MeshUnits::Mm),
        "converted on reading"
    );
    assert_eq!(sheet.count(), 2);
    assert_eq!(sheet.blocked(&strings, harness.app.project()), None);
    assert_eq!(
        strings.fmt(
            dc_app::StrKey::AppModelAdd,
            &[("count", &sheet.count().to_string())]
        ),
        "Add 2 models"
    );
    assert_eq!(harness.app.import_model(&sheet).unwrap(), "Add 2 models");
    let project = harness.app.project();
    assert_eq!(project.models.len(), 2);
    assert_eq!(project.groups.len(), 1);
    assert_eq!(project.groups[0].name, "two-items-inch");
    assert_eq!(harness.app.selection().instances().len(), 2);

    // A file that declares extensions and requires none reads, and says
    // what it left out.
    let noted = fixture_sheet("models/extensions-declared.3mf");
    let notes = noted.notes(&strings);
    assert!(
        notes.iter().any(|note| note.text.contains("extension")),
        "{notes:?}"
    );
    // One that requires an extension DreamCarve does not read is refused
    // (3MF core 3.4; the maintainer's decision of 2026-12-02), naming it.
    let required = fixture_sheet("models/extension.3mf");
    let refused = required.blocked(&strings, project).expect("refused");
    assert_eq!(refused.field, Some(ModelField::File));
    assert!(
        refused.reason.contains("production extension") && refused.reason.contains("`p`"),
        "{}",
        refused.reason
    );
    assert_eq!(required.count(), 0);
    // A file that is no mesh is refused whole, in the reader's words.
    let broken = sheet_of_bytes("broken.stl", b"solid nothing\nfacet normal 0 0 0\n");
    let refused = broken.blocked(&strings, project).expect("refused");
    assert_eq!(refused.field, Some(ModelField::File));
    assert!(!refused.reason.is_empty());
    assert_eq!(broken.count(), 0);
    assert!(broken.preview().is_none());
    assert!(broken.preview_mesh().is_none());
}

fn sheet_of_bytes(name: &str, bytes: &[u8]) -> ModelImport {
    sheet(name, bytes)
}

/// Capability 129, acceptance 162: the preview follows Up and the flip.
/// A 10 × 20 × 30 block standing on each of its faces has the size each
/// should; a block has no overhang, and a closed skin.
#[test]
fn the_preview_follows_up_and_flip() {
    let strings = Strings::english();
    let mut sheet = sheet("block.stl", &block_stl(10.0, 20.0, 30.0));
    sheet.set_units(Some(MeshUnits::Mm));
    assert!(
        sheet.notes(&strings).is_empty(),
        "{:?}",
        sheet.notes(&strings)
    );
    let mut keys = Vec::new();
    for (up, want) in [
        (UpAxis::Z, [10.0, 20.0, 30.0]),
        (UpAxis::Y, [10.0, 30.0, 20.0]),
        (UpAxis::X, [30.0, 20.0, 10.0]),
    ] {
        for flipped in [false, true] {
            sheet.set_up(up);
            sheet.set_flipped(flipped);
            let preview = sheet.preview().expect("it stands");
            for (got, want) in preview.size.iter().zip(want) {
                assert_approx_eq!(*got, want, 1e-4);
            }
            // The picture is the block from above: its footprint's
            // proportions, every pixel at the top.
            let (w, h) = (preview.relief.width_px, preview.relief.height_px);
            assert_eq!(w.max(h), dc_app::import::MODEL_PREVIEW_PX);
            assert!(preview.relief.bytes.iter().all(|height| *height == 255));
            // Its own triangles, as it stands: what the preview draws
            // in 3D (capability 133), underside and all.
            let solid = sheet.preview_mesh().expect("its triangles");
            assert_eq!(solid.triangles().len(), 12);
            let bounds = solid.bounds();
            assert_approx_eq!(bounds.max.x - bounds.min.x, want[0], 1e-4);
            assert_approx_eq!(bounds.max.y - bounds.min.y, want[1], 1e-4);
            assert_approx_eq!(bounds.min.z, 0.0, 1e-9);
            assert_approx_eq!(bounds.max.z, want[2], 1e-4);
            keys.push(sheet.preview_key());
        }
    }
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 6, "each way of standing is its own picture");
    // In inches the preview is 25.4 times the size, and the facts line
    // reads in the project's units.
    sheet.set_up(UpAxis::Z);
    sheet.set_flipped(false);
    sheet.set_units(Some(MeshUnits::Inch));
    assert_approx_eq!(sheet.preview().unwrap().size[2], 762.0, 1e-3);
    assert_eq!(
        sheet.facts(&strings, Units::Inch),
        "STL · 12 triangles · 1 body · 10 × 20 × 30 in"
    );

    // An open mesh says so: the block with a triangle missing.
    let mut holed = block_stl(10.0, 20.0, 30.0);
    holed.truncate(holed.len() - 50);
    holed[80..84].copy_from_slice(&11_u32.to_le_bytes());
    let open = self::sheet("holed.stl", &holed);
    assert!(
        open.notes(&strings)
            .iter()
            .any(|note| note.text.contains("holes")),
        "{:?}",
        open.notes(&strings)
    );
}

/// Capability 132, acceptance 165: a heightmap's sheet asks for a width
/// and a Depth, and guesses neither; Top starts at 0, the stock top
/// (the maintainer's decision of 2026-12-09). The height follows the
/// picture's proportions until the link is opened; Invert makes white
/// the low end without moving the model; a Depth of 0 is refused at
/// Depth. Added, the model's top is where Top says.
#[test]
fn a_heightmap_sheet_asks_for_width_and_depths() {
    let strings = Strings::english();
    let mut harness = stocked();
    let project = harness.app.project().clone();
    let mut sheet = fixture_sheet("models/gradient.png");
    assert!(!sheet.is_mesh());
    assert!(
        sheet.preview_mesh().is_none(),
        "a heightmap is drawn as its surface"
    );
    assert!(!sheet.units_required());
    assert_eq!(sheet.size_px(), Some((64, 16)));
    assert_eq!(sheet.facts(&strings, Units::Mm), "PNG · 64 × 16 px");
    let waiting = sheet.blocked(&strings, &project).expect("no width yet");
    assert_eq!(waiting.field, Some(ModelField::Width));
    assert!(waiting.waiting);
    // A preview shows before a size is typed: the picture's shape.
    let unsized_view = sheet.preview().expect("the picture");
    assert_eq!(unsized_view.view.shade.width_px, 64);

    sheet.set_width_mm(Some(80.0));
    assert_eq!(sheet.height_mm(), Some(20.0), "the picture's proportions");
    assert_eq!(sheet.top_mm(), Some(0.0), "the stock top");
    assert!(!sheet.inverted());
    let waiting = sheet.blocked(&strings, &project).expect("no Depth yet");
    assert_eq!(waiting.field, Some(ModelField::Depth));
    assert!(waiting.waiting);
    assert!(
        waiting.reason.contains("Type the Depth"),
        "{}",
        waiting.reason
    );
    for flat in [0.0, -3.0] {
        sheet.set_depth_mm(Some(flat));
        let refused = sheet.blocked(&strings, &project).expect("no height");
        assert_eq!(refused.field, Some(ModelField::Depth));
        assert!(!refused.waiting);
    }
    sheet.set_top_mm(None);
    let waiting = sheet.blocked(&strings, &project).expect("no Top");
    assert_eq!(waiting.field, Some(ModelField::Top));
    sheet.set_top_mm(Some(0.0));
    sheet.set_depth_mm(Some(12.0));
    assert_eq!(sheet.blocked(&strings, &project), None);

    // Typing the height with the link closed sets the width.
    sheet.set_height_mm(Some(10.0));
    assert_eq!(sheet.width_mm(), Some(40.0));
    // Opened, each is its own.
    sheet.set_proportions_free(true);
    assert_eq!(sheet.height_mm(), Some(10.0));
    sheet.set_height_mm(Some(25.0));
    assert_eq!(
        (sheet.width_mm(), sheet.height_mm()),
        (Some(40.0), Some(25.0))
    );
    sheet.set_proportions_free(false);
    assert_eq!(sheet.height_mm(), Some(10.0));

    // Invert turns the preview's relief over, and leaves its depth: the
    // gradient is black at the left.
    let before = sheet.preview().unwrap();
    assert!(
        before.relief.bytes[0] < before.relief.bytes[63],
        "white is high"
    );
    assert_approx_eq!(before.size[2], 12.0, TOL_MM);
    let key = sheet.preview_key();
    sheet.set_inverted(true);
    assert_eq!((sheet.top_mm(), sheet.depth_mm()), (Some(0.0), Some(12.0)));
    assert_ne!(sheet.preview_key(), key);
    let after = sheet.preview().unwrap();
    assert!(
        after.relief.bytes[0] > after.relief.bytes[63],
        "black is high"
    );
    assert_eq!(
        before.view.shade, after.view.shade,
        "the picture is its own"
    );
    assert_approx_eq!(after.size[2], 12.0, TOL_MM);
    sheet.set_inverted(false);

    // Out of range, the curve and the smoothing are refused at their
    // fields.
    sheet.set_smoothing_px(80.0);
    assert_eq!(
        sheet.blocked(&strings, &project).unwrap().field,
        Some(ModelField::Smoothing)
    );
    sheet.set_smoothing_px(2.0);
    sheet.set_gamma(0.0);
    assert_eq!(
        sheet.blocked(&strings, &project).unwrap().field,
        Some(ModelField::Curve)
    );
    sheet.set_gamma(1.0);

    assert_eq!(
        harness.app.import_model(&sheet).unwrap(),
        "Add model “gradient”"
    );
    let project = harness.app.project();
    let placed = project.instances.last().unwrap();
    assert_approx_eq!(placed.z_top_mm.unwrap(), 20.0, TOL_MM);
    assert_approx_eq!(placed.z_bottom_mm.unwrap(), 8.0, TOL_MM);
    let ModelShape::Heightmap(heightmap) = &project.models[0].shape else {
        panic!("a heightmap");
    };
    assert!(heightmap.white_is_high);
    assert_approx_eq!(heightmap.smoothing_px, 2.0, TOL_MM);

    // A 32-bit TIFF says what its black and its white stand for, and
    // how many cells held no data.
    let depths = fixture_sheet("models/depths.tif");
    let (low, high) = depths.value_range().expect("a 32-bit TIFF's values");
    assert_approx_eq!(low, -14.2, 1e-6);
    assert_approx_eq!(high, 0.0, 1e-6);
    let facts = depths.facts(&strings, Units::Mm);
    assert!(facts.ends_with("values −14.2 to 0"), "{facts}");
    assert!(!depths.notes(&strings).is_empty(), "its no-data cells");
}

/// Capability 128: *New from model…* sizes the stock round the model
/// and takes the thickness from its height, with no tool and no
/// operation; a mesh in inches makes a project shown in inches.
#[test]
fn a_new_project_is_sized_round_the_model() {
    let mut harness = stocked();
    let mut sheet = ModelImport::open(
        ModelFormat::Stl,
        "block.stl",
        &block_stl(1.0, 2.0, 0.5),
        None,
        Purpose::New,
    );
    let strings = Strings::english();
    assert!(sheet.blocked(&strings, harness.app.project()).is_some());
    sheet.set_units(Some(MeshUnits::Inch));
    assert_eq!(sheet.blocked(&strings, harness.app.project()), None);
    harness.app.new_from_model(&sheet).expect("a new project");
    let project = harness.app.project();
    assert_eq!(project.name, "block");
    assert_eq!(project.display_units, Units::Inch);
    assert_approx_eq!(project.stock.thickness_mm.unwrap(), 12.7, 1e-6);
    assert!(project.stock.width_mm > 25.4 && project.stock.height_mm > 50.8);
    assert_eq!(project.models.len(), 1);
    assert!(project.tools.is_empty() && project.operations.is_empty());
    assert!(!harness.app.can_undo(), "a new project has no history");
}

/// How a file dropped on the window is read: a picture is still a
/// picture, for the Add picture sheet, as it was before there were
/// models; a mesh and a TIFF are a model; and a picture is a model only
/// when the user says so.
#[test]
fn a_dropped_picture_is_still_a_picture() {
    assert_eq!(
        FileKind::of("photo.png"),
        Some(FileKind::Picture(ImageFormat::Png))
    );
    assert_eq!(
        FileKind::of("photo.JPG"),
        Some(FileKind::Picture(ImageFormat::Jpeg))
    );
    assert_eq!(
        FileKind::of("leaf.stl"),
        Some(FileKind::Model(ModelFormat::Stl))
    );
    assert_eq!(
        FileKind::of("leaf.OBJ"),
        Some(FileKind::Model(ModelFormat::Obj))
    );
    assert_eq!(
        FileKind::of("tray.3mf"),
        Some(FileKind::Model(ModelFormat::ThreeMf))
    );
    assert_eq!(
        FileKind::of("lake.tiff"),
        Some(FileKind::Model(ModelFormat::Tiff))
    );
    assert_eq!(FileKind::of("notes.txt"), None);
    // Chosen from Add model, a picture is a picture of heights.
    assert_eq!(FileKind::as_model("photo.png"), Some(ModelFormat::Png));
    assert_eq!(FileKind::as_model("leaf.stl"), Some(ModelFormat::Stl));
    // Chosen from Add model, an SVG is a layered map (contour heightmap
    // addendum, capability 180); dropped, it is a drawing, as before.
    assert_eq!(FileKind::as_model("plaque.svg"), Some(ModelFormat::Svg));
    assert_eq!(
        FileKind::of("plaque.svg"),
        Some(FileKind::Drawing(dc_app::import::DrawingFormat::Svg))
    );
}

/// Capability 133, acceptance 167: a model is in the Scene with the
/// model it places and how it is placed, and its outline is a shape
/// like any other: picked by a click on it, snapped to at its corners,
/// and measured.
#[test]
fn a_models_outline_is_picked_snapped_to_and_measured() {
    let mut harness = relief();
    let scene = harness.app.scene();
    assert_eq!(scene.models().len(), 2);
    let block = scene.model(&id("i2")).expect("the block");
    assert!(block.visible && !block.locked);
    assert_eq!(block.key, block.model.key());
    assert_approx_eq!(block.local.natural_height_mm, 4.0, 1e-6);
    assert_approx_eq!(block.placement.size_mm[0], 20.0, 1e-6);
    assert_eq!(block.placement.top_mm, Some(0.0));
    assert_eq!(block.placement.bottom_mm, Some(4.0));
    assert!(
        scene.model(&id("i1")).is_none(),
        "a drawn shape is no model"
    );

    // The outline is the block's footprint, placed: (10, 50) to (30, 60).
    let shape = scene.shape(&id("i2")).expect("its outline");
    assert_eq!(
        shape.bounds,
        Some(Rect {
            min: Point::new(10.0, 50.0),
            max: Point::new(30.0, 60.0),
        })
    );
    let mut camera = Camera::default();
    camera.fit(shape.bounds.unwrap());
    let on_edge = camera.to_screen(Point::new(20.0, 50.0));
    assert_eq!(
        pick::pick(scene, &camera, on_edge, PICK_TOLERANCE_PX, 0),
        Hit::Instance(id("i2"))
    );

    // Measured as a shape: its outline's length and the area it covers.
    let size = shape_size(harness.app.project(), &id("i2")).expect("a size");
    assert_approx_eq!(size.length_mm, 60.0, 1e-6);
    assert_approx_eq!(size.area_mm2.unwrap(), 200.0, 1e-6);
    // The tape snaps to its corners.
    harness.app.arm(Tool::Measure);
    for (x, y) in [(10.2, 50.1), (29.9, 49.8)] {
        let at = Pointer::at(Point::new(x, y));
        harness.app.tool_event(Event::Move(at));
        harness.app.tool_event(Event::Press(at));
        harness.app.tool_event(Event::Release(at));
    }
    let read = harness.app.measurement().expect("a tape");
    assert_eq!(
        (read.from_mm, read.to_mm),
        (Point::new(10.0, 50.0), Point::new(30.0, 50.0))
    );

    // Hidden, the outline is gone from the drawing and the model stays
    // for Properties.
    harness
        .run(Command::SetInstanceFlags {
            ids: vec![id("i2")],
            visible: Some(false),
            locked: None,
        })
        .unwrap();
    let scene = harness.app.scene();
    assert!(scene.shape(&id("i2")).is_none());
    assert!(!scene.model(&id("i2")).expect("still a model").visible);
}

fn typed(harness: &mut Harness, instance: &str, field: Field, text: &str, free: bool) -> String {
    let section = models::section(&harness.app, &id(instance)).expect("a model");
    let command = models::typed(&harness.app, &section, field, text, free).expect("a command");
    harness.run(command).expect("it runs")
}

fn row_text(harness: &Harness, instance: &str, field: Field) -> String {
    let section = models::section(&harness.app, &id(instance)).expect("a model");
    let mesh = section.mesh.iter().flat_map(|mesh| mesh.turn.iter());
    let heightmap = section
        .heightmap
        .iter()
        .flat_map(|heightmap| [&heightmap.depth, &heightmap.curve, &heightmap.smoothing]);
    section
        .sizes
        .iter()
        .chain([&section.top])
        .chain(mesh)
        .chain(heightmap)
        .find(|row| row.field == field)
        .unwrap_or_else(|| panic!("{field:?}"))
        .text
        .clone()
}

/// Capability 131, acceptance 164 and 194: Properties of a mesh show its
/// Size along X, Y and Z, its Top with Bottom read back, and its Turn.
/// With the lock closed a typed size scales all three; open, Z is set
/// alone. Top moves the model in Z. A quarter turn about X stands the
/// block on its side, four return it, and Reset puts the turn back.
/// Each is one undo step.
#[test]
fn properties_show_size_top_and_turn() {
    let mut harness = relief();
    let section = models::section(&harness.app, &id("i2")).expect("a model");
    assert_eq!(section.title, "Model");
    let texts: Vec<(&str, &str)> = section
        .sizes
        .iter()
        .map(|row| (row.label.as_str(), row.text.as_str()))
        .collect();
    assert_eq!(texts, [("Size X", "20"), ("Size Y", "10"), ("Size Z", "4")]);
    assert!(
        section.even,
        "placed at its own size, the lock starts closed"
    );
    assert_eq!(
        (section.top.label.as_str(), section.top.text.as_str()),
        ("Top", "0")
    );
    assert_eq!(section.bottom, "Bottom 4.00 mm below the stock top");
    let mesh = section.mesh.as_ref().expect("a mesh");
    assert_eq!(
        (
            mesh.turn[0].text.as_str(),
            mesh.turn[1].text.as_str(),
            mesh.turned
        ),
        ("0", "0", false)
    );
    assert_eq!(
        (mesh.units, mesh.up, mesh.flipped),
        (MeshUnits::Mm, UpAxis::Z, false)
    );
    assert!(section.heightmap.is_none());
    assert!(
        models::section(&harness.app, &id("i1")).is_none(),
        "a shape"
    );

    // Locked together: X 30 is half as large again all round.
    assert_eq!(
        typed(&mut harness, "i2", Field::SizeX, "30", false),
        "Resize “Block”"
    );
    assert_eq!(row_text(&harness, "i2", Field::SizeY), "15");
    assert_eq!(row_text(&harness, "i2", Field::SizeZ), "6");
    assert!(harness.app.undo().is_some());
    assert_eq!(row_text(&harness, "i2", Field::SizeX), "20");
    // Unlocked: Z alone, which is how a relief is made shallower.
    typed(&mut harness, "i2", Field::SizeZ, "2", true);
    assert_eq!(row_text(&harness, "i2", Field::SizeX), "20");
    assert_eq!(row_text(&harness, "i2", Field::SizeZ), "2");
    let after = models::section(&harness.app, &id("i2")).unwrap();
    assert!(!after.even, "no longer scaled as a whole");
    assert_eq!(after.top.text, "0", "the top stays where it is");
    assert!(harness.app.undo().is_some());

    // Top 1.5 puts the highest point 1.5 mm under the stock top.
    assert_eq!(
        typed(&mut harness, "i2", Field::Top, "1.5", false),
        "Set top of “Block”"
    );
    let section = models::section(&harness.app, &id("i2")).unwrap();
    assert_eq!(section.top.text, "1.5");
    assert_eq!(section.bottom, "Bottom 5.50 mm below the stock top");
    assert!(harness.app.undo().is_some());

    // A quarter turn about X: the block's 10 mm stands up.
    let section = models::section(&harness.app, &id("i2")).unwrap();
    let turn = models::turn_by(&harness.app, &section, Field::TurnX, 90.0).unwrap();
    assert_eq!(harness.run(turn).unwrap(), "Turn “Block”");
    assert_eq!(row_text(&harness, "i2", Field::TurnX), "90");
    let turned = models::section(&harness.app, &id("i2")).unwrap();
    assert!(turned.mesh.as_ref().unwrap().turned);
    let size = harness.app.scene().model(&id("i2")).unwrap().local;
    assert_approx_eq!(size.plan.height_mm(), 4.0, 1e-6);
    // Three more are a whole turn: where it began.
    for _ in 0..3 {
        let section = models::section(&harness.app, &id("i2")).unwrap();
        let turn = models::turn_by(&harness.app, &section, Field::TurnX, 90.0).unwrap();
        harness.run(turn).unwrap();
    }
    assert_eq!(row_text(&harness, "i2", Field::TurnX), "0");
    // Typed, with a degree sign; then Reset.
    typed(&mut harness, "i2", Field::TurnY, "45°", false);
    assert_eq!(row_text(&harness, "i2", Field::TurnY), "45");
    let section = models::section(&harness.app, &id("i2")).unwrap();
    let reset = models::set(
        &section,
        ModelEdit::Turn {
            x_deg: 0.0,
            y_deg: 0.0,
        },
    );
    harness.run(reset).unwrap();
    assert_eq!(row_text(&harness, "i2", Field::TurnY), "0");

    // What is not a number is refused, and nothing changes.
    let section = models::section(&harness.app, &id("i2")).unwrap();
    assert!(matches!(
        models::typed(&harness.app, &section, Field::TurnX, "sideways", false),
        Err(CommandError::NotAQuantity { .. })
    ));
    // A size of nothing is the command's to refuse.
    let nothing = models::typed(&harness.app, &section, Field::SizeX, "0", false).unwrap();
    assert!(harness.run(nothing).is_err());

    // Locked, its placing is read-only and its turn is not.
    harness
        .run(Command::SetInstanceFlags {
            ids: vec![id("i2")],
            visible: None,
            locked: Some(true),
        })
        .unwrap();
    let locked = models::section(&harness.app, &id("i2")).unwrap();
    assert!(locked.locked);
    assert!(locked.sizes.iter().all(|row| !row.enabled) && !locked.top.enabled);
    assert!(locked.mesh.unwrap().turn.iter().all(|row| row.enabled));
}

/// Capability 132: a heightmap's Properties are its width and height,
/// its Top, Depth and Invert, its curve and its smoothing; no turn.
/// A model raised above the stock is allowed, and warned of at Top; one
/// that reaches below it, at Bottom (capability 131, S23).
#[test]
fn a_heightmaps_properties_and_the_stock_warnings() {
    let mut harness = relief();
    let section = models::section(&harness.app, &id("i3")).expect("a model");
    assert_eq!(section.title, "Heightmap");
    assert!(section.mesh.is_none());
    let labels: Vec<&str> = section.sizes.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(labels, ["Width", "Height"]);
    assert_eq!(row_text(&harness, "i3", Field::Width), "20");
    assert_eq!(row_text(&harness, "i3", Field::Top), "0");
    assert_eq!(row_text(&harness, "i3", Field::Depth), "3");
    assert_eq!(row_text(&harness, "i3", Field::Curve), "1");
    assert_eq!(row_text(&harness, "i3", Field::Smoothing), "0");
    assert!(section.top.problems.is_empty() && section.bottom_problems.is_empty());

    // The width with the link closed takes the height with it; opened,
    // it does not.
    assert_eq!(
        typed(&mut harness, "i3", Field::Width, "30", false),
        "Resize “Terrain”"
    );
    assert_eq!(row_text(&harness, "i3", Field::Height), "30");
    typed(&mut harness, "i3", Field::Height, "10", true);
    assert_eq!(row_text(&harness, "i3", Field::Width), "30");
    assert_eq!(row_text(&harness, "i3", Field::Height), "10");

    assert_eq!(
        typed(&mut harness, "i3", Field::Depth, "5", false),
        "Set depth of “Terrain”"
    );
    assert_eq!(row_text(&harness, "i3", Field::Depth), "5");
    assert_eq!(row_text(&harness, "i3", Field::Top), "0");
    let section = models::section(&harness.app, &id("i3")).unwrap();
    let invert = models::set(&section, ModelEdit::Invert);
    assert_eq!(harness.run(invert).unwrap(), "Invert “Terrain”");
    assert_eq!(row_text(&harness, "i3", Field::Depth), "5");
    let section = models::section(&harness.app, &id("i3")).unwrap();
    assert!(section.heightmap.unwrap().inverted);
    assert_eq!(
        typed(&mut harness, "i3", Field::Curve, "2", false),
        "Set curve of “Terrain”"
    );
    assert_eq!(
        typed(&mut harness, "i3", Field::Smoothing, "1.5 px", false),
        "Set smoothing of “Terrain”"
    );
    assert_eq!(row_text(&harness, "i3", Field::Smoothing), "1.5");
    // Past its limit the smoothing is refused.
    let section = models::section(&harness.app, &id("i3")).unwrap();
    let too_much = models::typed(&harness.app, &section, Field::Smoothing, "80", false).unwrap();
    assert!(harness.run(too_much).is_err());

    // Above the stock: allowed, and Top says so.
    typed(&mut harness, "i2", Field::Top, "-2", false);
    let above = models::section(&harness.app, &id("i2")).unwrap();
    assert_eq!(above.top.problems.len(), 1, "{:?}", above.top.problems);
    assert!(above.top.problems.text().contains("above the stock top"));
    assert!(above.bottom_problems.is_empty());
    // Below it: Bottom says so.
    typed(&mut harness, "i2", Field::Top, "4", false);
    let below = models::section(&harness.app, &id("i2")).unwrap();
    assert!(below.top.problems.is_empty());
    assert!(
        below
            .bottom_problems
            .text()
            .contains("below the stock bottom")
    );
}

/// Capability 154, acceptance 194: a model cannot be node-edited,
/// joined, offset, filleted or used in a boolean. Each of those tools
/// says why and is not armed on one, and the commands under them refuse
/// with validation's own words, whatever asks.
#[test]
fn shape_commands_refuse_a_model_with_the_reason() {
    let mut harness = relief();
    let strings = Strings::english();
    let project = harness.app.project().clone();
    let reason = dc_app::edit::model_refusal(&project, &strings, &[id("i1"), id("i2")])
        .expect("a model is among them");
    assert!(
        reason.contains("“Block 1”") && reason.contains("is a model"),
        "{reason}"
    );
    assert_eq!(
        dc_app::edit::model_refusal(&project, &strings, &[id("i1")]),
        None
    );

    harness.app.select(Selection::Instances(vec![id("i2")]));
    for tool in [
        Tool::Nodes,
        Tool::Adjust(Adjust::Offset),
        Tool::Adjust(Adjust::Join),
        Tool::Adjust(Adjust::FilletCorners),
    ] {
        assert_eq!(
            harness.app.arm_refusal(tool).as_deref(),
            Some(reason.as_str()),
            "{tool:?}"
        );
    }
    assert_eq!(harness.app.arm_refusal(Tool::Measure), None);
    assert_eq!(harness.app.arm_refusal(Tool::Select), None);
    // Armed all the same (a key), the node tool has nothing to edit and
    // says why.
    harness.app.arm(Tool::Nodes);
    assert_eq!(harness.app.node_editing(), None);
    assert!(
        harness
            .app
            .tool_bar()
            .unwrap()
            .prompt
            .contains("is a model"),
        "{}",
        harness.app.tool_bar().unwrap().prompt
    );
    harness.app.arm(Tool::Select);

    // The commands themselves: a boolean, an offset, a new outline.
    harness
        .app
        .select(Selection::Instances(vec![id("i1"), id("i2")]));
    let boolean = dc_app::edit::boolean(
        &project,
        &strings,
        &[id("i1"), id("i2")],
        dc_app::edit::Boolean::Weld,
        false,
    );
    let refused = match boolean {
        Ok(command) => harness.run(command).unwrap_err(),
        Err(error) => error,
    };
    assert!(refused.to_string().contains("is a model"), "{refused}");
    let offset = dc_app::edit::offset(
        &project,
        &strings,
        &[id("i2")],
        &dc_app::edit::Offset {
            distance_mm: 1.0,
            side: dc_app::edit::OffsetSide::Outward,
            keep_original: true,
        },
    )
    .expect("an offset is made of an outline");
    let refused = harness.run(offset.command).unwrap_err();
    assert!(
        matches!(refused, CommandError::ModelShape(_))
            && refused.to_string().contains("cannot be offset"),
        "{refused}"
    );
    let outline = harness.run(Command::SetOutline {
        instance: id("i2"),
        shape: None,
        profiles: Vec::new(),
        what: dc_app::command::Edit::Reshape,
    });
    assert!(matches!(outline, Err(CommandError::ModelShape(_))));
    let converted = harness.run(Command::ConvertToPath(vec![id("i2")]));
    assert!(matches!(converted, Err(CommandError::ModelShape(_))));
    assert_eq!(harness.app.project(), &project, "nothing changed");
}

/// Capability 133 and the Alex scenario: a project with a model and no
/// operation is simulated all the same, its design built alone, and
/// what the design keeps is the model. Without a model there is still
/// nothing to simulate.
#[test]
fn a_model_is_simulated_before_any_operation() {
    let mut project: Project = relief_project();
    project.operations.clear();
    let mut harness = Harness::from_project(project);
    harness.generate();
    assert!(harness.app.shows_a_model());
    assert_eq!(harness.app.sim_blocked(), None);
    let (job, runs) = harness.app.next_sim_job().expect("a job is due");
    assert!(runs.is_empty(), "no operation, no run");
    let result = sim::execute(
        harness.app.project(),
        &runs,
        &job,
        &EstimateConfig::default(),
        &mut |_| true,
    );
    assert!(harness.app.accept_sim(result));
    assert_eq!(harness.app.sim_state(), SimState::Current);
    let built = harness.app.sim_built().expect("a simulation").clone();
    assert!(built.plan.runs.is_empty());
    let grid = *built.design.grid();
    assert_eq!(built.design.kept().len(), grid.len());
    // The block stands from 2 to 6 mm over (10, 50) to (30, 60).
    let (i, j) = grid.cell_at(Point::new(20.0, 55.0)).unwrap();
    assert_approx_eq!(built.design.kept_mm(i, j).unwrap(), 6.0, 1e-6);
    // With no finish to follow it, the terrain's continued surface
    // keeps nothing beside it.
    let (i, j) = grid.cell_at(Point::new(5.0, 5.0)).unwrap();
    assert_eq!(built.design.kept_mm(i, j), None);
    assert_eq!(
        sim::summary(
            harness.app.strings(),
            &harness.app.sim_state(),
            None,
            Some(&built)
        ),
        "No operation is enabled: this is the model, as it stands in the stock."
    );
    // The Model layer is a preference, off until it is chosen.
    assert!(!harness.app.prefs().sim.layers.model);

    // Every model hidden: nothing to show, nothing to simulate.
    harness
        .run(Command::SetInstanceFlags {
            ids: vec![id("i2"), id("i3")],
            visible: Some(false),
            locked: None,
        })
        .unwrap();
    assert!(!harness.app.shows_a_model());
    assert_eq!(harness.app.sim_blocked(), Some(Blocked::NoOperations));
}

/// Capability 129 (the maintainer's decision of 2026-12-06): the sheet's
/// facts line gives the size the chosen unit comes to, in the project's
/// units, for each of the five; and when that is under 1 mm or over
/// 3 m on the longest side the sheet says so, as a hint that stops
/// nothing. A spoon modelled in metres, 0.321 × 0.075 × 0.026 units:
/// as millimetres it is a third of a millimetre long and hinted; as
/// metres it is 321 × 75 × 26 mm and nothing is said. With no unit
/// chosen nothing is hinted: there is no size yet.
#[test]
fn the_sheet_shows_the_size_each_unit_comes_to_and_hints_at_a_wrong_one() {
    let strings = Strings::english();
    let harness = stocked();
    let mut spoon = sheet("spoon.stl", &block_stl(0.321, 0.075, 0.026));
    assert_eq!(spoon.size_hint(&strings, Units::Mm), None, "no unit yet");
    for (units, size, hint) in [
        (
            MeshUnits::Mm,
            "0.32 × 0.08 × 0.03 mm",
            Some(
                "In these units the longest side of the model is 0.32 mm, under 1 mm. Check the units.",
            ),
        ),
        (MeshUnits::Cm, "3.21 × 0.75 × 0.26 mm", None),
        (MeshUnits::M, "321 × 75 × 26 mm", None),
        (MeshUnits::Inch, "8.15 × 1.91 × 0.66 mm", None),
        (MeshUnits::Ft, "97.84 × 22.86 × 7.92 mm", None),
    ] {
        spoon.set_units(Some(units));
        assert_eq!(
            spoon.facts(&strings, Units::Mm),
            format!("STL · 12 triangles · 1 body · {size}"),
            "{units:?}"
        );
        assert_eq!(
            spoon.size_hint(&strings, Units::Mm).as_deref(),
            hint,
            "{units:?}"
        );
        // A hint is not a refusal: the sheet's button is as it was.
        assert_eq!(
            spoon.blocked(&strings, harness.app.project()),
            None,
            "{units:?}"
        );
    }
    // Too large the other way: over 3 m, which is longer than a full
    // sheet of plywood and half of what a project can hold at all
    // (6 m). 4 units in metres is 4 m: hinted, and still added. (The
    // bound was 10 m, which no model that can be added reaches.)
    let mut large = sheet("door.stl", &block_stl(4.0, 1.0, 0.5));
    large.set_units(Some(MeshUnits::Mm));
    assert_eq!(large.size_hint(&strings, Units::Mm), None);
    large.set_units(Some(MeshUnits::M));
    assert_eq!(
        large.size_hint(&strings, Units::Mm).as_deref(),
        Some("In these units the longest side of the model is 4000 mm, over 3 m. Check the units.")
    );
    assert_eq!(
        large.blocked(&strings, harness.app.project()),
        None,
        "a hint is not a refusal"
    );
    // 3 m itself is not over it.
    let mut sheet_long = sheet("beam.stl", &block_stl(3.0, 1.0, 0.5));
    sheet_long.set_units(Some(MeshUnits::M));
    assert_eq!(sheet_long.size_hint(&strings, Units::Mm), None);
    // Past what a project holds, where the model is refused when it is
    // added, the sheet still hints.
    let mut hall = sheet("hall.stl", &block_stl(20.0, 4.0, 3.0));
    hall.set_units(Some(MeshUnits::M));
    assert_eq!(
        hall.size_hint(&strings, Units::Mm).as_deref(),
        Some(
            "In these units the longest side of the model is 20000 mm, over 3 m. Check the units."
        )
    );
    // The preview and its key follow the unit.
    let mut keys: Vec<u64> = MeshUnits::ALL
        .iter()
        .map(|units| {
            large.set_units(Some(*units));
            large.preview_key()
        })
        .collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 5);
}

/// The maintainer's decision of 2026-12-09: a heightmap is placed by
/// Top, Depth and Invert. Their case: on an 18 mm stock, Top 0 and
/// Depth 5 put the model from 13 to 18 mm, with no warning. Top moves
/// it keeping its Depth; Depth keeps its Top and moves the bottom;
/// Invert moves neither; each is one undo step. A Depth of 0 or less is
/// refused; the same in inches and with no thickness.
#[test]
fn top_depth_and_invert_place_a_heightmap() {
    let mut project = relief_project();
    project.stock.thickness_mm = Some(18.0);
    let text = dc_project::save(&project).expect("saves");
    let mut harness = Harness::open(text.as_bytes()).expect("opens");
    let z = |harness: &Harness| {
        let i3 = harness.app.project().instances.iter();
        let i3 = i3.clone().find(|i| i.id == id("i3")).unwrap();
        (i3.z_top_mm.unwrap(), i3.z_bottom_mm.unwrap())
    };
    let section = models::section(&harness.app, &id("i3")).unwrap();
    let labels: Vec<&str> = [&section.top, &section.heightmap.as_ref().unwrap().depth]
        .iter()
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(labels, ["Top", "Depth"]);
    assert!(!section.heightmap.unwrap().inverted);

    assert_eq!(
        typed(&mut harness, "i3", Field::Top, "0", false),
        "Set top of “Terrain”"
    );
    assert_eq!(
        typed(&mut harness, "i3", Field::Depth, "5", false),
        "Set depth of “Terrain”"
    );
    assert_eq!(z(&harness), (18.0, 13.0));
    assert_eq!(row_text(&harness, "i3", Field::Top), "0");
    assert_eq!(row_text(&harness, "i3", Field::Depth), "5");
    let section = models::section(&harness.app, &id("i3")).unwrap();
    assert!(
        section.top.problems.is_empty(),
        "{:?}",
        section.top.problems
    );
    assert!(section.bottom_problems.is_empty());
    harness.generate();
    assert!(
        harness.warnings().iter().all(|f| !f
            .field
            .as_deref()
            .is_some_and(|f| f.contains("instances[i3]"))),
        "{:?}",
        harness.warnings()
    );

    // Top keeps the Depth; Depth keeps the Top.
    typed(&mut harness, "i3", Field::Top, "2", false);
    assert_eq!(z(&harness), (16.0, 11.0));
    assert_eq!(row_text(&harness, "i3", Field::Depth), "5");
    typed(&mut harness, "i3", Field::Depth, "3", false);
    assert_eq!(z(&harness), (16.0, 13.0));
    assert_eq!(row_text(&harness, "i3", Field::Top), "2");
    // Invert moves nothing.
    let section = models::section(&harness.app, &id("i3")).unwrap();
    assert_eq!(
        harness
            .run(models::set(&section, ModelEdit::Invert))
            .unwrap(),
        "Invert “Terrain”"
    );
    assert_eq!(z(&harness), (16.0, 13.0));
    let section = models::section(&harness.app, &id("i3")).unwrap();
    assert!(section.heightmap.unwrap().inverted);
    // One undo step each.
    assert_eq!(harness.app.undo().as_deref(), Some("Invert “Terrain”"));
    assert_eq!(
        harness.app.undo().as_deref(),
        Some("Set depth of “Terrain”")
    );
    assert_eq!(z(&harness), (16.0, 11.0));
    assert_eq!(
        harness.app.redo().as_deref(),
        Some("Set depth of “Terrain”")
    );
    assert_eq!(z(&harness), (16.0, 13.0));

    // No height is refused, and nothing changes.
    for flat in ["0", "-2"] {
        let section = models::section(&harness.app, &id("i3")).unwrap();
        let command = models::typed(&harness.app, &section, Field::Depth, flat, false).unwrap();
        let refusal = harness.run(command).unwrap_err().to_string();
        assert!(refusal.contains("a length above 0"), "{refusal}");
        assert_eq!(z(&harness), (16.0, 13.0));
    }
    // A mesh has no Depth.
    let mesh = models::section(&harness.app, &id("i2")).unwrap();
    assert!(matches!(
        models::typed(&harness.app, &mesh, Field::Depth, "2", false),
        Err(CommandError::NothingToDo)
    ));

    // In inches.
    let mut project = harness.app.project().clone();
    project.display_units = Units::Inch;
    let mut harness = Harness::from_project(project);
    typed(&mut harness, "i3", Field::Depth, "0.25", false);
    assert_eq!(z(&harness), (16.0, 9.65));
    assert_eq!(row_text(&harness, "i3", Field::Depth), "0.25");
    typed(&mut harness, "i3", Field::Top, "0", false);
    assert_eq!(z(&harness), (18.0, 11.65));

    // With no thickness the stock top is at its bottom.
    let mut project = relief_project();
    project.stock.thickness_mm = None;
    let mut harness = Harness::from_project(project);
    typed(&mut harness, "i3", Field::Top, "0", false);
    typed(&mut harness, "i3", Field::Depth, "5", false);
    assert_eq!(z(&harness), (0.0, -5.0));
    assert_eq!(row_text(&harness, "i3", Field::Top), "0");
    assert_eq!(row_text(&harness, "i3", Field::Depth), "5");

    // On the sheet: Top 0 and Depth 5 on the 18 mm stock.
    let strings = Strings::english();
    let mut stock = relief_project();
    stock.stock.thickness_mm = Some(18.0);
    let mut harness = Harness::from_project(stock);
    let mut sheet = fixture_sheet("models/gradient.png");
    sheet.set_width_mm(Some(80.0));
    sheet.set_depth_mm(Some(5.0));
    assert_eq!(sheet.blocked(&strings, harness.app.project()), None);
    harness.app.import_model(&sheet).expect("added");
    let placed = harness.app.project().instances.last().unwrap();
    assert_eq!(
        (placed.z_top_mm, placed.z_bottom_mm),
        (Some(18.0), Some(13.0))
    );
}
