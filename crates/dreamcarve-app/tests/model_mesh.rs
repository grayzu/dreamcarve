// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A model drawn as its own triangles (phase 7 functional spec,
//! capability 133; `docs/specs/phase-7/design.md`, "Seeing a model";
//! ADR-0003's amendment of 2026-12-06): rendered frames of the Simulate
//! step and of the model sheet's preview, on the machine's wgpu adapter.
//! Skipped, with the reason printed, where there is none.
//!
//! The shape is a mushroom ([`common::mushroom`]): seen from above it
//! is a disc, and drawn from its heights it was a drum, with a wall
//! from the cap's rim down to the bed. Its own triangles have air under
//! the cap beside the stem, and an underside that a view from below
//! sees.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use std::path::{Path, PathBuf};

use common::{
    QueuedDialogs, command_key, gouged_plaque, harness, mushrooms, options, scratch, settle,
    settle_picture, stl_of, wgpu_harness,
};
use dc_geometry::Point3;
use dreamcarve_app::{Shell, theme};
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

type H = Harness<'static, Shell>;

/// How much redder than blue a pixel is: the model's pale, warm colour
/// is, lit or in shade; the stock's grey-blue, the bed and the card are
/// not.
fn warmth(pixel: [u8; 4]) -> i16 {
    i16::from(pixel[0]) - i16::from(pixel[2])
}

/// Whether a pixel is the model's colour under some light.
fn is_model(pixel: [u8; 4], palette: &theme::Palette) -> bool {
    let model = palette.sim_model.to_array();
    let want = i16::from(model[0]) - i16::from(model[2]);
    // Lit, the colour is 0.4 to 1 times itself, and so is its warmth.
    warmth(pixel) > want / 3 && pixel[0] > 60
}

/// The pixel the Simulate step draws the point `p` at.
fn sample(h: &mut H, p: Point3) -> [u8; 4] {
    let pane = h.state().layout().viewport;
    let camera = h.state().sim_camera().expect("a camera");
    let (x, y) = camera.to_screen(p).expect("in front of the eye");
    let image = h.render().expect("a frame renders");
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a pixel inside the window"
    )]
    let at = (
        (f64::from(pane.min.x) + x * f64::from(pane.width()) / camera.viewport_px.0) as u32,
        (f64::from(pane.min.y) + y * f64::from(pane.height()) / camera.viewport_px.1) as u32,
    );
    image.get_pixel(at.0, at.1).0
}

/// A drag of the primary button from the middle of `rect` by `by`.
fn drag_by(h: &mut H, rect: egui::Rect, by: egui::Vec2) {
    let from = rect.center();
    common::drag(h, from, from + by, egui::PointerButton::Primary);
    // The pointer off the picture, so nothing hovers.
    h.event(egui::Event::PointerGone);
    h.run();
}

/// The Simulate step of the project at `path`, simulated.
fn simulated(test: &str, dir: &Path, path: PathBuf) -> Option<H> {
    let dialogs = QueuedDialogs::default();
    let mut h = wgpu_harness(
        test,
        options(&dir.join("config"), Some(path), &dialogs),
        1280.0,
        800.0,
    )?;
    settle(&mut h);
    command_key(&h, egui::Key::Num5);
    h.run();
    settle(&mut h);
    Some(h)
}

/// Capability 133, and what the maintainer saw on 2026-12-06 (a spoon
/// with a flat bottom): a model is drawn as its own triangles. With no
/// operation the Simulate step shows the two mushrooms in the stock's
/// outline. From the Front there is air under a cap beside its stem,
/// where the model drawn from its heights had a wall down to the bed;
/// a drag takes the eye under the bed, where the cap's underside is
/// seen, lit and in the model's colour, and the mirrored copy's is lit
/// the same, not inside out; and from the Top each is its silhouette, a
/// disc.
#[test]
fn a_model_is_drawn_with_its_underside() {
    let dir = scratch("model-mesh-underside");
    let project = mushrooms(&dir);
    let Some(mut h) = simulated("a_model_is_drawn_with_its_underside", &dir, project) else {
        std::fs::remove_dir_all(&dir).ok();
        return;
    };
    let palette = theme::Palette::of(h.ctx.theme());
    assert!(
        !h.state().app().prefs().sim.layers.model,
        "with no operation the models show, the layer on or off"
    );

    // From the Front, level with the stock's middle.
    h.key_press(egui::Key::Num1);
    h.run();
    let stem = sample(&mut h, Point3::new(40.0, 55.0, 6.0));
    assert!(is_model(stem, palette), "the stem: {stem:?}");
    let rim = sample(&mut h, Point3::new(40.0, 45.0, 13.5));
    assert!(is_model(rim, palette), "the cap's rim: {rim:?}");
    for x in [30.0, 50.0] {
        let air = sample(&mut h, Point3::new(x, 60.0, 6.0));
        assert!(
            !is_model(air, palette),
            "under the cap beside the stem, at X {x}, there is air: {air:?}"
        );
    }

    // Under the bed: a drag up lowers the eye.
    let pane = h.state().layout().viewport;
    drag_by(&mut h, pane, egui::vec2(0.0, -80.0));
    let camera = h.state().sim_camera().expect("a camera");
    assert!(
        camera.pitch_rad < -0.5 && camera.eye().z < 0.0,
        "the eye is under the bed: {camera:?}"
    );
    let underside = sample(&mut h, Point3::new(50.0, 60.0, 12.0));
    assert!(
        is_model(underside, palette),
        "the cap's underside, seen from below: {underside:?}"
    );
    let foot = sample(&mut h, Point3::new(40.0, 60.0, 0.0));
    assert!(is_model(foot, palette), "the stem's foot: {foot:?}");
    // The mirror image's underside looks the same way, so it is lit
    // the same: a face turned inside out would take the light from
    // above.
    let mirrored = sample(&mut h, Point3::new(110.0, 60.0, 12.0));
    assert!(
        is_model(mirrored, palette),
        "the mirror image: {mirrored:?}"
    );
    for k in 0..3 {
        assert!(
            underside[k].abs_diff(mirrored[k]) <= 6,
            "lit alike: {underside:?} and {mirrored:?}"
        );
    }

    // From the Top: the cap's disc, 15 mm in radius.
    h.key_press(egui::Key::Num7);
    h.run();
    let camera = h.state().sim_camera().expect("a camera");
    assert_eq!(camera.view(), Some(dc_app::sim::View3::Top));
    for (x, y) in [
        (40.0, 60.0),
        (53.0, 60.0),
        (40.0, 47.0),
        (120.0, 60.0),
        (107.0, 60.0),
    ] {
        let cap = sample(&mut h, Point3::new(x, y, 15.0));
        assert!(
            is_model(cap, palette),
            "inside the disc at {x}, {y}: {cap:?}"
        );
    }
    for (x, y) in [(58.0, 60.0), (40.0, 78.0), (80.0, 60.0), (102.0, 60.0)] {
        let beside = sample(&mut h, Point3::new(x, y, 0.0));
        assert!(
            !is_model(beside, palette),
            "outside the disc at {x}, {y}: {beside:?}"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}

/// The models are drawn with the stock, against one depth buffer. The
/// plaque's block, lowered to stand 3 mm under the stock's top: with
/// the Model layer on and the stock opaque, the stock hides the block
/// where it was not cut, and the block stands through where a Pocket
/// cut below its top; at a Stock opacity of 20 % the block shows
/// through the stock that covers it. The eye is held above the bed
/// again when the layer goes off.
#[test]
fn an_opaque_stock_hides_a_model_inside_it() {
    let dir = scratch("model-mesh-depth");
    let path = gouged_plaque(&dir);
    let bytes = std::fs::read(&path).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    let thickness = project.stock.thickness_mm.expect("a thickness");
    let block_top = thickness - 3.0;
    project.instances.last_mut().expect("the block").z_top_mm = Some(block_top);
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    let Some(mut h) = simulated("an_opaque_stock_hides_a_model_inside_it", &dir, path) else {
        std::fs::remove_dir_all(&dir).ok();
        return;
    };
    let palette = theme::Palette::of(h.ctx.theme());
    h.key_press(egui::Key::Num7);
    h.run();
    let built = h.state().app().sim_built().expect("a simulation").clone();
    let grid = *built.finished.grid();
    // The block is X 62 to 85, Y 14 to 50. Over it, a place the stock
    // was not cut, and one cut at least a millimetre below its top.
    let over_block = |wanted: &dyn Fn(f64) -> bool| -> Point3 {
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let centre = grid.centre(i, j);
                let inside = (64.0..83.0).contains(&centre.x) && (16.0..48.0).contains(&centre.y);
                // The same for a few cells round it: clear of walls.
                let around = (-3_i64..=3).all(|d| {
                    let at = |k: u32| u32::try_from(i64::from(k) + d).ok();
                    at(i)
                        .zip(at(j))
                        .and_then(|(i, j)| built.finished.z_mm(i, j))
                        .is_some_and(wanted)
                });
                if inside && around {
                    let z = built.finished.z_mm(i, j).unwrap();
                    return Point3::new(centre.x, centre.y, z);
                }
            }
        }
        panic!("no such place over the block");
    };
    let covered = over_block(&|z| (z - thickness).abs() < 1e-9);
    let cut = over_block(&|z| z < block_top - 1.0);

    let stock_only = sample(&mut h, covered);
    assert!(!is_model(stock_only, palette), "the stock: {stock_only:?}");
    h.state_mut().app_mut().prefs_mut().sim.layers.model = true;
    h.run();
    let hidden = sample(&mut h, covered);
    assert!(
        (0..3).all(|k| hidden[k].abs_diff(stock_only[k]) <= 4),
        "an opaque stock hides the block under it: {hidden:?}, and {stock_only:?} without the layer"
    );
    let through = sample(&mut h, Point3::new(cut.x, cut.y, block_top));
    assert!(
        is_model(through, palette),
        "the block stands through where the cut went below it: {through:?}"
    );

    // A veil: the block is seen through the stock over it.
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sim
        .stock_opacity_percent = 20;
    h.run();
    let veiled = sample(&mut h, covered);
    assert!(
        is_model(veiled, palette) && warmth(veiled) > warmth(hidden) + 8,
        "the block shows through a veil: {veiled:?}, hidden {hidden:?}"
    );
    h.state_mut()
        .app_mut()
        .prefs_mut()
        .sim
        .stock_opacity_percent = 100;
    h.run();

    // Under the bed while the layer shows the models, and held above
    // it again without them.
    h.key_press(egui::Key::Num1);
    h.run();
    let pane = h.state().layout().viewport;
    drag_by(&mut h, pane, egui::vec2(0.0, -60.0));
    let camera = h.state().sim_camera().expect("a camera");
    assert!(camera.pitch_rad < -0.3, "under the bed: {camera:?}");
    // The stock has an underside: the bed's far side is not seen
    // through it, nor the card.
    let centre = Point3::new(85.0, 60.0, 0.0);
    let bottom = sample(&mut h, centre);
    let stock = palette.sim_stock.to_array();
    let background = palette.viewport_bg.to_array();
    assert!(
        (0..3).any(|k| bottom[k].abs_diff(background[k]) > 12),
        "the stock's underside is drawn: {bottom:?}"
    );
    assert!(
        warmth(bottom) < 0 && stock[2] > stock[0],
        "in the stock's colour: {bottom:?}"
    );
    h.state_mut().app_mut().prefs_mut().sim.layers.model = false;
    h.run();
    let camera = h.state().sim_camera().expect("a camera");
    assert!(
        camera.pitch_rad.abs() < 1e-9,
        "level with the bed again: {camera:?}"
    );
    drag_by(&mut h, pane, egui::vec2(0.0, -60.0));
    let camera = h.state().sim_camera().expect("a camera");
    assert!(
        camera.pitch_rad.abs() < 1e-9,
        "no drag goes under the bed without a model: {camera:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// A file dropped on the window.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// Capability 129 and 133: the model sheet's preview draws a mesh as
/// its own triangles and a drag turns it over. From the side there is
/// air under the mushroom's cap; from below its underside is seen, in
/// the model's colour; and flipped over, the preview is the flipped
/// model, still seen from where the eye was.
#[test]
fn the_sheets_preview_turns_a_mesh_over() {
    let dir = scratch("model-mesh-sheet");
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = wgpu_harness(
        "the_sheets_preview_turns_a_mesh_over",
        options(&dir.join("config"), None, &dialogs),
        1280.0,
        900.0,
    ) else {
        std::fs::remove_dir_all(&dir).ok();
        return;
    };
    let mut stock = h.state().app().project().stock.clone();
    stock.thickness_mm = Some(20.0);
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::SetStock(stock))
        .expect("a thickness");
    h.run();
    let file = dir.join("mushroom.stl");
    std::fs::write(&file, stl_of(&common::mushroom())).unwrap();
    h.input_mut()
        .dropped_files
        .push(std::sync::Arc::new(Dropped(file)));
    settle_picture(&mut h);
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::RadioButton, "Millimetres")
        .click();
    h.run();
    let palette = theme::Palette::of(h.ctx.theme());
    let preview = |h: &H| {
        h.get_by_role(Role::Dialog)
            .get_by_role_and_label(Role::Image, "Preview")
            .rect()
    };
    // The preview's own space: the mushroom's longest side, its 30 mm
    // across, is 100 mm there.
    let scale = 100.0 / 30.0;
    let at = |h: &mut H, x: f64, y: f64, z: f64| -> [u8; 4] {
        let rect = preview(h);
        let camera = h
            .state()
            .model_sheet_camera()
            .expect("the preview's camera");
        let (px, py) = camera
            .to_screen(Point3::new(x * scale, y * scale, z * scale))
            .expect("in front of the eye");
        let image = h.render().expect("a frame renders");
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a pixel inside the window"
        )]
        let pixel = (
            (f64::from(rect.min.x) + px * f64::from(rect.width()) / camera.viewport_px.0) as u32,
            (f64::from(rect.min.y) + py * f64::from(rect.height()) / camera.viewport_px.1) as u32,
        );
        image.get_pixel(pixel.0, pixel.1).0
    };
    let rect = preview(&h);
    // A small drag up, and the eye is a little under the level: the
    // cap's flat underside is seen, and the air beside the stem.
    drag_by(&mut h, rect, egui::vec2(0.0, -70.0));
    let camera = h
        .state()
        .model_sheet_camera()
        .expect("the preview's camera");
    assert!(
        camera.pitch_rad < -0.1,
        "a drag up takes the eye under the model: {camera:?}"
    );
    let stem = at(&mut h, 0.0, 0.0, 6.0);
    assert!(is_model(stem, palette), "the stem: {stem:?}");
    let underside = at(&mut h, 10.0, 0.0, 12.0);
    assert!(
        is_model(underside, palette),
        "the cap's underside: {underside:?}"
    );
    // Level with the bed, from the side: air under the cap.
    let back = (camera.pitch_rad / dc_app::sim::ORBIT_RAD_PER_PX).abs();
    #[allow(clippy::cast_possible_truncation, reason = "a drag in points")]
    drag_by(&mut h, rect, egui::vec2(0.0, back as f32));
    let camera = h
        .state()
        .model_sheet_camera()
        .expect("the preview's camera");
    assert!(camera.pitch_rad.abs() < 0.05, "level again: {camera:?}");
    // Across the eye's line of sight from the axis, half way out under
    // the cap.
    let (right, _, _) = camera.basis();
    let air = at(&mut h, right.x * 10.0, right.y * 10.0, 6.0);
    assert!(
        !is_model(air, palette),
        "under the cap beside the stem there is air: {air:?}"
    );

    // Straight below, and no further.
    drag_by(&mut h, rect, egui::vec2(0.0, -400.0));
    let camera = h
        .state()
        .model_sheet_camera()
        .expect("the preview's camera");
    assert!(
        (camera.pitch_rad + std::f64::consts::FRAC_PI_2).abs() < 1e-9,
        "straight below: {camera:?}"
    );
    let foot = at(&mut h, 0.0, 0.0, 0.0);
    assert!(is_model(foot, palette), "the stem's foot: {foot:?}");
    let underside = at(&mut h, 10.0, 0.0, 12.0);
    assert!(is_model(underside, palette), "the underside: {underside:?}");

    // Flipped over, the crown is what the eye under it sees: the axis
    // is model-coloured, and the eye is where it was.
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::Switch, "Flip over")
        .click();
    h.run();
    let flipped = h
        .state()
        .model_sheet_camera()
        .expect("the preview's camera");
    assert!((flipped.pitch_rad - camera.pitch_rad).abs() < 1e-9);
    let crown = at(&mut h, 0.0, 0.0, 0.0);
    assert!(is_model(crown, palette), "the crown, from below: {crown:?}");
    std::fs::remove_dir_all(&dir).ok();
}

/// Without a GPU the sheet still shows the model: its picture from
/// above, as before, and no camera.
#[test]
fn without_a_gpu_the_preview_is_the_picture_from_above() {
    let dir = scratch("model-mesh-sheet-cpu");
    let dialogs = QueuedDialogs::default();
    let mut h = harness(options(&dir.join("config"), None, &dialogs), 1280.0, 900.0);
    let file = dir.join("mushroom.stl");
    std::fs::write(&file, stl_of(&common::mushroom())).unwrap();
    h.input_mut()
        .dropped_files
        .push(std::sync::Arc::new(Dropped(file)));
    settle_picture(&mut h);
    let sheet = h.get_by_role(Role::Dialog);
    assert!(
        sheet
            .query_by_role_and_label(Role::Image, "Preview")
            .is_some()
    );
    assert!(
        h.state()
            .model_sheet()
            .is_some_and(dc_app::import::ModelImport::is_mesh)
    );
    assert!(h.state().model_sheet_camera().is_none());
    std::fs::remove_dir_all(&dir).ok();
}
