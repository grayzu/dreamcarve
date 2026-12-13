// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! What the window tests share (`docs/specs/phase-4/design.md`, "Test
//! harness"): a scratch config directory per test, the committed fixtures,
//! a shell in egui's kittest harness, file dialogs that answer from a
//! queue, and the window's close button.

#![allow(dead_code, reason = "each test binary uses the helpers it needs")]

use dc_project::Depth;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dreamcarve_app::{Dialogs, Options, Shell};
use dreamcarve_shell::Paths;
use eframe::egui;
use egui_kittest::Harness;

/// The repository root.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `tests/fixtures/<name>`.
pub fn fixture(name: &str) -> PathBuf {
    repo_root().join("tests/fixtures").join(name)
}

/// A fresh, empty directory for test `name`.
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dc-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch directory");
    dir
}

/// Fixture `name` copied into `dir`, as a user's file would be.
pub fn copy_fixture(name: &str, dir: &Path) -> PathBuf {
    let to = dir.join(name);
    std::fs::copy(fixture(name), &to).expect("fixture copied");
    to
}

/// File dialogs that answer from a queue the test fills: each call takes
/// the next answer, `None` (the user cancelled) when the queue is empty.
#[derive(Debug, Clone, Default)]
pub struct QueuedDialogs {
    answers: Arc<Mutex<VecDeque<Option<PathBuf>>>>,
    /// What each dialog was asked, in order: `open_project`,
    /// `save_project <file name>`, `open_drawing`, `open_picture`,
    /// `open_model`, `open_library`,
    /// `save_library <file name>`, `export_folder`,
    /// `save_setup_sheet <suggested path>`.
    pub asked: Arc<Mutex<Vec<String>>>,
}

impl QueuedDialogs {
    /// Queues `path` as the next dialog's answer.
    pub fn answer(&self, path: &Path) {
        self.answers
            .lock()
            .expect("queue")
            .push_back(Some(path.to_path_buf()));
    }

    /// The dialogs asked so far.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("asked").clone()
    }

    fn next(&self, asked: String) -> Option<PathBuf> {
        self.asked.lock().expect("asked").push(asked);
        self.answers.lock().expect("queue").pop_front().flatten()
    }
}

impl Dialogs for QueuedDialogs {
    fn open_project(&mut self, _title: &str) -> Option<PathBuf> {
        self.next("open_project".to_owned())
    }

    fn save_project(&mut self, _title: &str, file_name: &str) -> Option<PathBuf> {
        self.next(format!("save_project {file_name}"))
    }

    fn open_drawing(&mut self, _title: &str) -> Option<PathBuf> {
        self.next("open_drawing".to_owned())
    }

    fn open_picture(&mut self, _title: &str) -> Option<PathBuf> {
        self.next("open_picture".to_owned())
    }

    fn open_model(&mut self, _title: &str) -> Option<PathBuf> {
        self.next("open_model".to_owned())
    }

    fn open_library(&mut self, _title: &str) -> Option<PathBuf> {
        self.next("open_library".to_owned())
    }

    fn open_font(&mut self, _title: &str) -> Option<PathBuf> {
        self.next("open_font".to_owned())
    }

    fn save_library(&mut self, _title: &str, file_name: &str) -> Option<PathBuf> {
        self.next(format!("save_library {file_name}"))
    }

    fn export_folder(&mut self, _title: &str, _start: Option<&Path>) -> Option<PathBuf> {
        self.next("export_folder".to_owned())
    }

    fn save_setup_sheet(&mut self, _title: &str, dir: &Path, file_name: &str) -> Option<PathBuf> {
        self.next(format!(
            "save_setup_sheet {}",
            dir.join(file_name).display()
        ))
    }
}

/// The options a test window starts with: `gui.toml` under `config`, the
/// project `open` passed as `--open`, and `dialogs`.
pub fn options(config: &Path, open: Option<PathBuf>, dialogs: &QueuedDialogs) -> Options {
    Options {
        config: Some(Paths::in_dir(config.to_path_buf())),
        open,
        dialogs: Box::new(dialogs.clone()),
        sources: Arc::new(dreamcarve_app::NativeSources),
    }
}

/// What a test's window asked of the file system for its models' links,
/// in order: `stat <recorded path>`, `read <recorded path>`, `named
/// <file>`, and `open <file>` and `show <file>` with the checked path
/// the system would be handed (`open refused <recorded path>` when the
/// check refuses it). The answers are the computer's own, but nothing
/// is launched.
#[derive(Debug, Clone, Default)]
pub struct RecordedSources {
    asked: Arc<Mutex<Vec<String>>>,
}

impl RecordedSources {
    /// What was asked so far.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().expect("asked").clone()
    }

    /// Forgets what was asked so far.
    pub fn clear(&self) {
        self.asked.lock().expect("asked").clear();
    }

    fn note(&self, what: &str, of: &str) {
        self.asked
            .lock()
            .expect("asked")
            .push(format!("{what} {of}"));
    }
}

impl dreamcarve_app::Sources for RecordedSources {
    fn stat(&self, project_dir: Option<&Path>, recorded: &str) -> Option<dc_job::model::FileStat> {
        self.note("stat", recorded);
        dreamcarve_app::NativeSources.stat(project_dir, recorded)
    }

    fn read(
        &self,
        project_dir: Option<&Path>,
        recorded: &str,
    ) -> dreamcarve_shell::model_source::Reread {
        self.note("read", recorded);
        dreamcarve_app::NativeSources.read(project_dir, recorded)
    }

    fn read_named(
        &self,
        project_file: &Path,
        file: &Path,
    ) -> Result<(Vec<u8>, dc_job::model::SourceFile), String> {
        self.note("named", &file.display().to_string());
        dreamcarve_app::NativeSources.read_named(project_file, file)
    }

    fn open(&self, project_dir: Option<&Path>, recorded: &str) -> bool {
        // What the computer's own would launch, and launches nothing.
        match dreamcarve_app::vetted(project_dir, recorded, dreamcarve_app::Wanted::Open) {
            Some(file) => {
                self.note("open", &file.display().to_string());
                true
            }
            None => {
                self.note("open refused", recorded);
                false
            }
        }
    }

    fn show(&self, project_dir: Option<&Path>, recorded: &str) -> bool {
        match dreamcarve_app::vetted(project_dir, recorded, dreamcarve_app::Wanted::Show) {
            Some(file) => {
                self.note("show", &file.display().to_string());
                true
            }
            None => {
                self.note("show refused", recorded);
                false
            }
        }
    }
}

/// [`options`] with the links' file system `sources`.
pub fn options_with(
    config: &Path,
    open: Option<PathBuf>,
    dialogs: &QueuedDialogs,
    sources: &RecordedSources,
) -> Options {
    Options {
        sources: Arc::new(sources.clone()),
        ..options(config, open, dialogs)
    }
}

/// Draws frames until no model file is being read for its link.
pub fn settle_sources(harness: &mut Harness<'_, Shell>) {
    let started = std::time::Instant::now();
    harness.step();
    while harness.state().reading_sources() {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "the model's file never landed"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        harness.step();
    }
    harness.run();
}

/// A shell in a `width` × `height` window on egui's CPU harness: every
/// behaviour test but the smoke's rendered frame runs on it, with no GPU.
pub fn harness(options: Options, width: f32, height: f32) -> Harness<'static, Shell> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(width, height))
        .build_eframe(move |cc| Shell::new(cc, options).expect("the shell starts"));
    harness.run();
    harness
}

/// Opens step `name` (*Design*, *Stock*, *Tools*, *Operations*,
/// *Simulate*, *Export*) from the rail.
pub fn go_to(harness: &mut Harness<'_, Shell>, name: &str) {
    use egui_kittest::kittest::Queryable as _;
    harness
        .get_by_role_and_label(egui::accesskit::Role::Tab, name)
        .click();
    run_or_settle(harness);
}

/// Draws frames until the window is still, as `run` does; but where it
/// is still working (toolpaths generating keep the spinner repainting,
/// which on a slow runner, Windows CI, outlasts the frames `run`
/// allows) it waits for that work instead ([`settle`]) of failing.
pub fn run_or_settle(harness: &mut Harness<'_, Shell>) {
    if harness.try_run().is_err() {
        settle(harness);
    }
}

/// Opens operation `name` in the Inspector, from the Operations step's
/// list.
pub fn open_operation(harness: &mut Harness<'_, Shell>, name: &str) {
    use egui_kittest::kittest::Queryable as _;
    go_to(harness, "Operations");
    harness
        .get_by_role_and_label(egui::accesskit::Role::ListItem, name)
        .click();
    run_or_settle(harness);
}

/// Draws frames until the picture the Add picture sheet waits for is
/// decoded (on its own thread) and the sheet is open, or its refusal is
/// in the status bar. Call it straight after the click or the drop that
/// asks for the picture, with no `run` between.
///
/// The frames are drawn one at a time (`step`) until the picture has
/// landed, and only then is the window left to settle (`run`). The
/// thread lands when it lands; `run` gives a window four frames to stop
/// asking for more, and a picture that landed between two of them left
/// the sheet it opens too few: the test then failed with "exceeded
/// max_steps (4). It would have settled after 6 steps", three times in
/// 150 runs of `drop_of_png_opens_the_picture_sheet` (the phase 4
/// audit's "`Harness::run` and `max_steps`"). The first few frames take
/// the click and start the thread.
pub fn settle_picture(harness: &mut Harness<'_, Shell>) {
    let started = std::time::Instant::now();
    for _ in 0..3 {
        harness.step();
    }
    while harness.state().opening_picture() {
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "the picture never landed"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        harness.step();
    }
    harness.run();
}

/// A picture file for a test: `pixels` as an 8-bit RGB PNG at `dir/name`,
/// tinted warm so it is a colour picture (the importer converts it to
/// grayscale and says so), so no picture needs committing to show one
/// the fixtures lack. Written without compression: a zlib stream of
/// stored blocks.
pub fn write_colour_png(dir: &Path, name: &str, pixels: &dc_project::Grayscale) -> PathBuf {
    let (width, height) = (pixels.width_px as usize, pixels.height_px as usize);
    // Each row: filter 0, then R, G, B a sample: a sepia of the gray.
    let mut raw = Vec::with_capacity(height * (1 + 3 * width));
    for row in pixels.bytes.chunks(width).take(height) {
        raw.push(0);
        for gray in row {
            let g = f64::from(*gray);
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to a byte"
            )]
            let byte = |v: f64| v.clamp(0.0, 255.0).round() as u8;
            raw.extend([byte(g * 1.06 + 6.0), byte(g * 0.98), byte(g * 0.84)]);
        }
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks = raw.chunks(0xFFFF).count();
    for (k, block) in raw.chunks(0xFFFF).enumerate() {
        let len = u16::try_from(block.len()).expect("a stored block's length");
        zlib.push(u8::from(k + 1 == blocks));
        zlib.extend(len.to_le_bytes());
        zlib.extend((!len).to_le_bytes());
        zlib.extend(block);
    }
    let (mut a, mut b) = (1_u32, 0_u32);
    for byte in &raw {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    zlib.extend(((b << 16) | a).to_be_bytes());

    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        png.extend(
            u32::try_from(body.len())
                .expect("a chunk's length")
                .to_be_bytes(),
        );
        let mut crc = !0_u32;
        for byte in kind.iter().chain(body) {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        png.extend(kind);
        png.extend(body);
        png.extend((!crc).to_be_bytes());
    };
    let mut header = Vec::with_capacity(13);
    header.extend(pixels.width_px.to_be_bytes());
    header.extend(pixels.height_px.to_be_bytes());
    // 8 bits a channel, colour type 2 (RGB), no interlace.
    header.extend([8, 2, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &zlib);
    chunk(b"IEND", &[]);
    let path = dir.join(name);
    std::fs::write(&path, png).expect("the PNG is written");
    path
}

/// A picture with no symmetry, `width_px × height_px`: a pale sky that
/// darkens toward the bottom, a white sun in the top right, a dark hill
/// rising to the left along the bottom. Turned or mirrored, it shows.
pub fn landscape(width_px: u32, height_px: u32) -> dc_project::Grayscale {
    let (w, h) = (f64::from(width_px), f64::from(height_px));
    let mut bytes = Vec::with_capacity(width_px as usize * height_px as usize);
    for row in 0..height_px {
        for column in 0..width_px {
            let (x, y) = (f64::from(column) / w, f64::from(row) / h);
            // The sky: 215 at the top down to 150 at the horizon.
            let mut gray = 215.0 - 65.0 * y;
            // The sun, top right, with a soft edge.
            let sun = ((x - 0.78).powi(2) * (w / h).powi(2) + (y - 0.24).powi(2)).sqrt();
            if sun < 0.13 {
                gray = 255.0;
            } else if sun < 0.16 {
                gray += (255.0 - gray) * (0.16 - sun) / 0.03;
            }
            // The far hill, mid grey, and the near one, dark, higher at
            // the left.
            let far = 0.62 + 0.10 * (x * 5.0).sin() + 0.08 * x;
            let near = 0.70 + 0.22 * x - 0.06 * (x * 9.0).cos();
            if y > far {
                gray = 105.0 - 25.0 * (y - far);
            }
            if y > near {
                gray = 38.0 + 30.0 * (y - near);
            }
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to a byte"
            )]
            bytes.push(gray.clamp(0.0, 255.0).round() as u8);
        }
    }
    dc_project::Grayscale {
        width_px,
        height_px,
        bytes,
    }
}

/// Presses the window's close button, as the OS reports it.
pub fn press_close(harness: &mut Harness<'_, Shell>) {
    harness
        .input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
}

/// The commands the shell sent the window in the last frame.
pub fn window_commands(harness: &Harness<'_, Shell>) -> Vec<egui::ViewportCommand> {
    harness
        .output()
        .viewport_output
        .get(&egui::ViewportId::ROOT)
        .map(|v| v.commands.clone())
        .unwrap_or_default()
}

/// ⌘ on macOS, Ctrl elsewhere, with `key`.
pub fn command_key(harness: &Harness<'_, Shell>, key: egui::Key) {
    harness.key_press_modifiers(egui::Modifiers::COMMAND, key);
}

/// ⇧⌘ on macOS, Shift+Ctrl elsewhere, with `key`.
pub fn shift_command_key(harness: &Harness<'_, Shell>, key: egui::Key) {
    harness.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, key);
}

/// The project bytes the app writes for the `.dcv` at `path`: the file
/// loaded and serialized, as the CLI would save it.
pub fn saved_form(path: &Path) -> String {
    let bytes = std::fs::read(path).expect("fixture readable");
    let loaded = dc_project::load(&bytes).expect("fixture loads");
    dc_project::save(&loaded.project).expect("fixture saves")
}

/// Whether this machine has a wgpu adapter to render with, asked the way
/// egui_kittest's renderer will ask (the backends `WGPU_BACKEND` allows).
pub fn wgpu_adapter_available() -> bool {
    use eframe::egui_wgpu::{WgpuSetup, wgpu};
    let WgpuSetup::CreateNew(setup) = WgpuSetup::without_display_handle() else {
        return false;
    };
    let instance = wgpu::Instance::new(setup.instance_descriptor);
    let adapters = block_on(instance.enumerate_adapters(wgpu::Backends::all()));
    !adapters.is_empty()
}

/// Runs a future that native wgpu completes without waiting.
pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::yield_now();
    }
}

/// A shell on the wgpu renderer when this machine has an adapter, else
/// `None`, having printed why `test` renders nothing.
pub fn wgpu_harness(
    test: &str,
    options: Options,
    width: f32,
    height: f32,
) -> Option<Harness<'static, Shell>> {
    if !wgpu_adapter_available() {
        println!(
            "{test}: no wgpu adapter on this machine, so nothing is rendered (set WGPU_BACKEND \
             or install Mesa's lavapipe to render)"
        );
        return None;
    }
    let mut harness = Harness::builder()
        .with_size(egui::vec2(width, height))
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::new())
        .build_eframe(move |cc| Shell::new(cc, options).expect("the shell starts"));
    harness.run();
    Some(harness)
}

/// Where project point `p` (mm) is on the window: the Viewport pane's
/// corner plus the camera's screen position for it.
pub fn on_screen(harness: &Harness<'_, Shell>, p: dc_geometry::Point) -> egui::Pos2 {
    let pane = harness.state().layout().viewport;
    let s = harness.state().app().view().camera.to_screen(p);
    #[allow(
        clippy::cast_possible_truncation,
        reason = "window coordinates, exact enough in f32"
    )]
    let at = pane.min + egui::vec2(s.x_px as f32, s.y_px as f32);
    at
}

/// Where window point `at` is in the Viewport pane, as the camera reads it.
pub fn in_pane(harness: &Harness<'_, Shell>, at: egui::Pos2) -> dc_app::viewport::camera::Pos {
    let pane = harness.state().layout().viewport;
    dc_app::viewport::camera::Pos::new(f64::from(at.x - pane.min.x), f64::from(at.y - pane.min.y))
}

/// A press and release of the primary button at `at`, with `modifiers`
/// held.
pub fn click_at(harness: &mut Harness<'_, Shell>, at: egui::Pos2, modifiers: egui::Modifiers) {
    harness.event(egui::Event::PointerMoved(at));
    harness.event(egui::Event::ModifiersChanged(modifiers));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        });
    }
    harness.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    harness.run();
}

/// A drag of `button` from `from` to `to`, a frame per step.
pub fn drag(
    harness: &mut Harness<'_, Shell>,
    from: egui::Pos2,
    to: egui::Pos2,
    button: egui::PointerButton,
) {
    harness.event(egui::Event::PointerMoved(from));
    harness.event(egui::Event::PointerButton {
        pos: from,
        button,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    for k in 1..=4_u8 {
        let t = f32::from(k) / 4.0;
        harness.event(egui::Event::PointerMoved(from + (to - from) * t));
        harness.run();
    }
    harness.event(egui::Event::PointerButton {
        pos: to,
        button,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
}

/// Draws frames until generation, the worker, any export plan and what
/// a rough could not reach are done, so nothing asks for another frame
/// while a test drags or looks.
pub fn settle(harness: &mut Harness<'_, Shell>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    while harness.state().app().generation().busy()
        || harness.state().worker_busy()
        || harness.state().export_planning()
        || harness.state().simulation_busy()
        || harness.state().reach_busy()
    {
        assert!(std::time::Instant::now() < deadline, "the window settles");
        harness.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    harness.run();
}

/// A binary STL of a box `x` × `y` × `z` with a corner at the origin:
/// what a modelling program exports, with no units. Written by the test,
/// so a changed design is the same call with other sizes.
pub fn box_stl(x: f32, y: f32, z: f32) -> Vec<u8> {
    let corner = |k: usize| {
        [
            if k & 1 == 0 { 0.0 } else { x },
            if k & 2 == 0 { 0.0 } else { y },
            if k & 4 == 0 { 0.0 } else { z },
        ]
    };
    // Two triangles a face, wound counter-clockwise from outside.
    const FACES: [[usize; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut stl = vec![0_u8; 80];
    stl.extend_from_slice(&12_u32.to_le_bytes());
    for [a, b, c, d] in FACES {
        for triangle in [[a, b, c], [a, c, d]] {
            stl.extend_from_slice(&[0_u8; 12]);
            for k in triangle {
                for value in corner(k) {
                    stl.extend_from_slice(&value.to_le_bytes());
                }
            }
            stl.extend_from_slice(&[0_u8; 2]);
        }
    }
    stl
}

/// `mesh` as a binary STL, its numbers as they are: a model file to
/// add, as a user's would be, with no units.
pub fn stl_of(mesh: &dc_geometry::TriMesh) -> Vec<u8> {
    let mut stl = vec![0_u8; 80];
    let triangles = u32::try_from(mesh.triangles().len()).expect("an STL's count");
    stl.extend_from_slice(&triangles.to_le_bytes());
    for corners in mesh.corners() {
        stl.extend_from_slice(&[0_u8; 12]);
        for corner in corners {
            for value in [corner.x, corner.y, corner.z] {
                #[allow(clippy::cast_possible_truncation, reason = "an STL's f32")]
                stl.extend_from_slice(&(value as f32).to_le_bytes());
            }
        }
        stl.extend_from_slice(&[0_u8; 2]);
    }
    stl
}

/// A mushroom, the shape with an underside the tests of how a model is
/// drawn look under: a stem 5 mm in radius and 12 mm high, and on it a
/// cap 15 mm in radius whose flat underside overhangs the stem, 20 mm
/// high in all, its axis on the file's origin.
pub fn mushroom() -> dc_geometry::TriMesh {
    dc_geometry::mesh::shapes::mushroom(5.0, 12.0, 15.0, 3.0, 5.0, 48)
        .mesh()
        .clone()
}

/// A spoon `length_mm` long, lying along +X with its bowl up and its
/// rim at Z 0: the shape the maintainer imported on 2026-12-06 and saw
/// with a flat bottom. Its underside is rounded (the bowl is the lower
/// half of an ellipsoid, the handle half a round bar) and its bowl is
/// dished, so it reads differently from above and from below. A closed
/// skin, counter-clockwise seen from outside.
pub fn spoon(length_mm: f64) -> dc_geometry::TriMesh {
    use dc_geometry::Point3;
    const STATIONS: u32 = 96;
    const ACROSS: u32 = 24;
    let s = length_mm / 160.0;
    // In a spoon 160 long: the bowl's ellipse about X 32, the handle's
    // half-width and its rounded end.
    let bowl = |x: f64| (1.0 - ((x - 32.0) / 32.0).powi(2)).max(0.0).sqrt();
    let handle = |x: f64| {
        if x < 56.0 {
            0.0
        } else if x > 154.5 {
            (1.0 - ((x - 154.5) / 5.5).powi(2)).max(0.0).sqrt()
        } else {
            1.0
        }
    };
    let half_width = |x: f64| (22.0 * bowl(x)).max(5.5 * handle(x));
    let depth = |x: f64| (16.0 * bowl(x)).max(5.0 * handle(x));
    let dish = |x: f64, y: f64| {
        13.5 * (1.0 - ((x - 32.0) / 29.5).powi(2) - (y / 19.5).powi(2))
            .max(0.0)
            .sqrt()
    };
    let mut positions = Vec::new();
    // Each station's corners: the top's, then the bottom's between its
    // two edges, which the top's ends are.
    let mut tops: Vec<Vec<u32>> = Vec::new();
    let mut bottoms: Vec<Vec<u32>> = Vec::new();
    for i in 0..=STATIONS {
        let x = 160.0 * f64::from(i) / f64::from(STATIONS);
        let w = half_width(x);
        let mut push = |p: Point3| {
            positions.push(Point3::new(p.x * s, p.y * s, p.z * s));
            u32::try_from(positions.len() - 1).expect("a small mesh")
        };
        if w <= 1e-9 {
            let tip = push(Point3::new(x, 0.0, 0.0));
            tops.push(vec![tip; ACROSS as usize + 1]);
            bottoms.push(vec![tip; ACROSS as usize + 1]);
            continue;
        }
        let (mut top, mut bottom) = (Vec::new(), Vec::new());
        for j in 0..=ACROSS {
            let across = (std::f64::consts::PI * (f64::from(j) / f64::from(ACROSS) - 0.5)).sin();
            let y = w * across;
            let edge = j == 0 || j == ACROSS;
            let at = push(Point3::new(x, y, if edge { 0.0 } else { -dish(x, y) }));
            top.push(at);
            bottom.push(if edge {
                at
            } else {
                push(Point3::new(
                    x,
                    y,
                    -depth(x) * (1.0 - across * across).max(0.0).sqrt(),
                ))
            });
        }
        tops.push(top);
        bottoms.push(bottom);
    }
    let mut triangles = Vec::new();
    let mut face = |a: u32, b: u32, c: u32| {
        if a != b && b != c && a != c {
            triangles.push([a, b, c]);
        }
    };
    for i in 0..STATIONS as usize {
        for j in 0..ACROSS as usize {
            let (t, b) = (&tops, &bottoms);
            face(t[i][j], t[i + 1][j], t[i + 1][j + 1]);
            face(t[i][j], t[i + 1][j + 1], t[i][j + 1]);
            face(b[i][j], b[i + 1][j + 1], b[i + 1][j]);
            face(b[i][j], b[i][j + 1], b[i + 1][j + 1]);
        }
    }
    dc_geometry::TriMesh::new(positions, triangles).expect("a spoon")
}

/// The relief example's stock made 100 × 50 × 12 mm, its tool, and on
/// it a spoon 80 mm long ([`spoon`]) in place of the relief, its rim at
/// the stock's top; with `cut_out`, the example's Profile round the
/// model's outline, and without it no operation. Written into `dir`.
pub fn spoon_job(dir: &Path, cut_out: bool) -> PathBuf {
    let bytes = std::fs::read(fixture("relief.dcv")).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    let mut operations = std::mem::take(&mut project.operations);
    project.tabs.clear();
    project.instances.clear();
    project.definitions.clear();
    project.models.clear();
    project.stock.width_mm = 100.0;
    project.stock.height_mm = 50.0;
    project.stock.thickness_mm = Some(12.0);
    let mesh = spoon(80.0);
    let height_mm = mesh.bounds().height_mm();
    std::fs::write(dir.join("spoon.stl"), stl_of(&mesh)).unwrap();
    let mut project = with_model(&project, &dir.join("spoon.stl"), "spoon", "spoon.stl");
    let placed = project.instances.last_mut().expect("the spoon");
    placed.transform = dc_geometry::Transform::translate(10.0, 25.0);
    placed.z_top_mm = Some(12.0);
    placed.z_bottom_mm = Some(12.0 - height_mm);
    let id = placed.id.clone();
    if cut_out {
        for operation in &mut operations {
            if let dc_project::Operation::Profile(profile) = operation {
                profile.targets = vec![id.clone()];
                profile.depth = Some(Depth::Mm(12.0));
            }
        }
        project.operations = operations;
    }
    let path = dir.join(if cut_out {
        "spoon-cut-out.dcv"
    } else {
        "spoon.dcv"
    });
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// The plaque's stock and tools with nothing drawn and no operation,
/// 20 mm thick, and on it two mushrooms ([`mushroom`]) from the bed to
/// the stock's top: one with its axis at (40, 60), and a mirror image
/// of it at (120, 60). Written into `dir`.
pub fn mushrooms(dir: &Path) -> PathBuf {
    let bytes = std::fs::read(fixture("plaque.dcv")).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    project.operations.clear();
    project.tabs.clear();
    project.instances.clear();
    project.definitions.clear();
    project.stock.thickness_mm = Some(20.0);
    std::fs::write(dir.join("mushroom.stl"), stl_of(&mushroom())).unwrap();
    let mut project = with_model(
        &project,
        &dir.join("mushroom.stl"),
        "mushroom",
        "mushroom.stl",
    );
    let first = project.instances.last_mut().expect("the mushroom");
    first.transform = dc_geometry::Transform::translate(40.0, 60.0);
    first.z_top_mm = Some(20.0);
    first.z_bottom_mm = Some(0.0);
    let mut mirrored = first.clone();
    mirrored.id = dc_project::InstanceId::new("mirrored");
    mirrored.name = "mirrored".to_owned();
    mirrored.transform = dc_geometry::Transform::scale(-1.0, 1.0)
        .then(dc_geometry::Transform::translate(120.0, 60.0));
    project.instances.push(mirrored);
    let path = dir.join("mushrooms.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// `project` with the mesh file `file` added to it as a model named
/// `name`, in millimetres, recorded as `recorded` with the fingerprint
/// of the file's bytes: what *Add model* writes for a file beside the
/// project.
pub fn with_model(
    project: &dc_project::Project,
    file: &Path,
    name: &str,
    recorded: &str,
) -> dc_project::Project {
    let bytes = std::fs::read(file).expect("the model file");
    let mesh = dc_import::model::read_mesh(&bytes, dc_import::model::ModelFormat::Stl)
        .expect("the model reads");
    let choice = dc_job::model::MeshChoice {
        name: name.to_owned(),
        units: Some(dc_project::MeshUnits::Mm),
        up: dc_project::UpAxis::Z,
        flipped: false,
    };
    let source = dc_job::model::SourceFile {
        path: recorded.to_owned(),
        stamp: dc_job::model::SourceStamp::of(&bytes),
    };
    let placed = dc_job::model::place_mesh(project, &mesh, &choice, Some(&source)).expect("placed");
    dc_job::model::add(project, &placed).expect("added")
}

/// The plaque with a block standing across the left half of its square
/// recess, the recess cut with square corners, and a shallow *Skim* of a
/// square a fifth larger round it. The recess and the skim cut into the
/// block (gouges); the recess's corners are left standing (uncut
/// material); and in its two corners over the block the skim has cut
/// below the block's top where the recess asks for its floor: gouged
/// and uncut at once.
pub fn gouged_plaque(dir: &Path) -> PathBuf {
    use dc_project::{CornerRelief, Operation};

    let bytes = std::fs::read(fixture("plaque.dcv")).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    let mut skim = None;
    for operation in &mut project.operations {
        if let Operation::Pocket(pocket) = operation
            && pocket.corner_relief == CornerRelief::Dogbone
        {
            pocket.corner_relief = CornerRelief::None;
            let mut shallow = pocket.clone();
            shallow.id = dc_project::OperationId::new("skim");
            shallow.name = "Skim".to_owned();
            shallow.targets = vec![dc_project::InstanceId::new("skim")];
            shallow.depth = Some(Depth::Mm(1.0));
            skim = Some(shallow);
        }
    }
    let skim = skim.expect("the square recess");
    // The square is X 70 to 100, Y 18 to 48; the skim's, about the same
    // middle, X 67 to 103, Y 15 to 51.
    let mut wider = project
        .instances
        .iter()
        .find(|instance| instance.name == "square")
        .expect("the square")
        .clone();
    wider.id = dc_project::InstanceId::new("skim");
    wider.name = "skim".to_owned();
    wider.transform =
        dc_geometry::Transform::scale(1.2, 1.2).then(dc_geometry::Transform::translate(-5.0, 5.4));
    project.instances.push(wider);
    project.operations.push(Operation::Pocket(skim));
    let thickness = project.stock.thickness_mm.expect("a thickness");
    #[allow(clippy::cast_possible_truncation, reason = "an STL's f32")]
    std::fs::write(dir.join("block.stl"), box_stl(23.0, 36.0, thickness as f32)).unwrap();
    let mut project = with_model(&project, &dir.join("block.stl"), "block", "block.stl");
    // The block covers the square's left half and stands past it, and
    // past the skim, on three sides.
    let block = project.instances.last_mut().expect("the block");
    block.transform = block
        .transform
        .then(dc_geometry::Transform::translate(62.0, 14.0));
    let path = dir.join("plaque-block.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// A project for the surface operations' window tests and review
/// pictures (phase 7, slice 12), written into `dir`: the relief example
/// (an 80 × 80 × 8 mm stock, the model `relief` on
/// it, the 1/4 in end mill `t1`) with no operation, and added to it: a
/// 3 mm ball nose `t2`, a 60° V-bit `t3`, a 3 mm drill `t4`; a closed
/// `frame` round the model, a closed `island` on it, and an open
/// `scratch`.
pub fn surface_job(dir: &Path) -> PathBuf {
    use dc_geometry::{Point, Polyline, Transform, Vertex};
    use dc_project::{FeatureDefinition, FeatureInstance, InstanceId, ToolId, ToolKind};
    let bytes = std::fs::read(fixture("relief.dcv")).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    project.operations.clear();
    // The example's tabs hold its cut-out, which is gone.
    project.tabs.clear();
    let mill = project.tools[0].clone();
    for (id, name, cutter, diameter_mm) in [
        ("t2", "3 mm ball nose", ToolKind::BallNose, 3.0),
        (
            "t3",
            "60° V-bit",
            ToolKind::VBit {
                included_angle_deg: 60.0,
            },
            6.35,
        ),
        ("t4", "3 mm drill", ToolKind::Drill, 3.0),
    ] {
        let mut tool = mill.clone();
        tool.id = ToolId::new(id);
        tool.name = name.to_owned();
        tool.cutter = cutter;
        tool.diameter_mm = diameter_mm;
        tool.number = None;
        tool.step_down_mm = Some(1.0);
        tool.step_over_fraction = Some(0.1);
        project.tools.push(tool);
    }
    let open = Polyline::new(vec![Vertex::line(0.0, 0.0), Vertex::line(20.0, 5.0)], false);
    for (id, profile, at) in [
        (
            "frame",
            Polyline::rect(Point::new(0.0, 0.0), 76.0, 76.0),
            (2.0, 2.0),
        ),
        (
            "island",
            Polyline::rect(Point::new(0.0, 0.0), 10.0, 10.0),
            (35.0, 35.0),
        ),
        ("scratch", open, (5.0, 74.0)),
    ] {
        let definition = FeatureDefinition {
            id: dc_project::DefinitionId::new(format!("d-{id}")),
            name: id.to_owned(),
            shape: None,
            profiles: vec![profile],
            model: None,
        };
        project.instances.push(FeatureInstance {
            id: InstanceId::new(id),
            definition: definition.id.clone(),
            transform: Transform::translate(at.0, at.1),
            name: id.to_owned(),
            visible: true,
            locked: false,
            construction: false,
            group: None,
            z_top_mm: None,
            z_bottom_mm: None,
        });
        project
            .definitions
            .insert(definition.id.clone(), definition);
    }
    let path = dir.join("surface.dcv");
    std::fs::write(&path, dc_project::save(&project).unwrap()).unwrap();
    path
}

/// Chooses `units` (*Millimetres*, *Centimetres*, *Metres*, *Inches* or
/// *Feet*) in the Units dropdown on show: the model sheet's, or a
/// model's Properties'.
#[allow(dead_code, reason = "not every test binary adds a mesh")]
pub fn choose_units(harness: &mut Harness<'_, Shell>, units: &str) {
    use egui_kittest::kittest::Queryable as _;
    harness
        .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Units")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::Button, units)
        .click();
    harness.run();
}
