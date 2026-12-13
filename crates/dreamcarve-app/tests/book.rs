// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The book's screenshots (#550; `docs/specs/phase-4/functional.md`,
//! "Documentation deliverables": "screenshots from the shipped build").
//! Every picture of the app a chapter shows is written here, by driving
//! the window as the chapter tells the reader to: the same clicks, the
//! same typed values. Nothing is drawn or edited by hand.
//!
//! Ignored, since it writes files and needs a wgpu adapter; run it by
//! hand after a change to the window or to a chapter's steps:
//!
//! ```sh
//! cargo test -p dreamcarve-app --test book -- --ignored
//! ```
//!
//! The pictures go to `docs/book/src/quick-start/figures/app/` and
//! `docs/book/src/user-guide/figures/app/`, where they are committed
//! (`DC_BOOK_DIR` writes them under another folder instead). They are
//! rendered at 2× in the default, dark appearance, in a 1280 × 800 point
//! window, and most are cropped to the region the chapter is about, so
//! the labels read at the book's width.
//! `docs::book_builds_and_every_screenshot_exists`
//! (`crates/dreamcarve/tests/docs.rs`) checks that every picture a
//! chapter names is there and that none is left unused.
//!
//! The quick start's values are not repeated here: they are read from the
//! chapter's own tables (`crates/dreamcarve/tests/app_steps`), the tables
//! `gui_equality::quick_start_parts_from_the_app` builds the four parts
//! from. The coaster is driven through the window, click by click, and
//! the project it leaves must be the one those steps build headless; the
//! plaque, the sign and the inlay pair are built by the steps and opened
//! in the window.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

#[path = "../../dreamcarve/tests/app_steps/mod.rs"]
mod app_steps;
#[path = "../../dreamcarve/tests/design_steps/mod.rs"]
mod design_steps;
mod design_window;

use std::path::{Path, PathBuf};

use common::{QueuedDialogs, go_to, open_operation, options};
use eframe::egui;
use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

type H = Harness<'static, dreamcarve_app::Shell>;

/// The scale the pictures are rendered at.
const SCALE: f32 = 2.0;

/// The window the pictures are of, points.
const WINDOW: egui::Vec2 = egui::vec2(1280.0, 800.0);

/// Where the pictures of `part` (`quick-start` or `user-guide`) go.
fn out_dir(part: &str) -> PathBuf {
    let book = std::env::var_os("DC_BOOK_DIR")
        .map_or_else(|| common::repo_root().join("docs/book/src"), PathBuf::from);
    let dir = book.join(part).join("figures/app");
    std::fs::create_dir_all(&dir).expect("the figures directory");
    dir
}

/// Steps the window until generation, the worker and any export plan are
/// done.
fn settle(h: &mut H) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    while h.state().app().generation().busy()
        || h.state().worker_busy()
        || h.state().export_planning()
        || h.state().simulation_busy()
    {
        assert!(std::time::Instant::now() < deadline, "the window settles");
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run();
}

/// A window with a config directory under `dir` and `open` (if any) open,
/// in the dark appearance whatever the OS says; `None` with no wgpu
/// adapter.
fn window(dir: &Path, open: Option<PathBuf>, dialogs: &QueuedDialogs) -> Option<H> {
    if !common::wgpu_adapter_available() {
        println!("book: no wgpu adapter on this machine, so nothing is rendered");
        return None;
    }
    let options = options(&dir.join("config"), open, dialogs);
    let mut h = Harness::builder()
        .with_size(WINDOW)
        .with_pixels_per_point(SCALE)
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::new())
        .build_eframe(move |cc| dreamcarve_app::Shell::new(cc, options).expect("the shell starts"));
    h.state_mut().app_mut().prefs_mut().theme = dc_app::Theme::Dark;
    settle(&mut h);
    Some(h)
}

/// Takes the pointer off the window, so no control shows its hover.
fn park_pointer(h: &mut H) {
    h.event(egui::Event::PointerGone);
    h.run();
}

/// What a picture shows of the window.
#[derive(Debug, Clone, Copy)]
enum Crop {
    /// All of it.
    Window,
    /// The open sheet, with a margin of the dimmed window round it.
    Sheet,
    /// The rail and the step panel.
    StepPanel,
    /// The Viewport and the Inspector.
    ViewportAndInspector,
}

/// The open sheet's card: the box round its buttons, fields and text
/// (the sheet itself reports no rectangle), with the sheet's 24-px
/// padding put back. The Import drawing sheet scrolls, and what is
/// scrolled out of it still reports where it would be: that sheet's card
/// ends at its corner grip, and it is centred in the window.
fn sheet_rect(h: &H) -> egui::Rect {
    let sheet = h.get_by_role(Role::Dialog);
    let mut content = egui::Rect::NOTHING;
    for role in [Role::Button, Role::TextInput, Role::Label, Role::CheckBox] {
        for node in sheet.query_all_by_role(role) {
            content = content.union(node.rect());
        }
    }
    assert!(content.is_positive(), "the sheet has content");
    let card = content.expand(24.0);
    match sheet.query_by_role_and_label(Role::Splitter, "Resize the sheet") {
        Some(grip) => {
            let corner = grip.rect().max;
            card.intersect(egui::Rect::from_min_max(
                egui::pos2(WINDOW.x - corner.x, WINDOW.y - corner.y),
                corner,
            ))
        }
        None => card,
    }
}

/// The part of the window `crop` names, points.
fn region(h: &H, crop: Crop) -> egui::Rect {
    let full = egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW);
    let layout = h.state().layout();
    // Most of a card's 8-px gap, kept round a region so its corners show
    // and its neighbours do not.
    let gap = 6.0;
    match crop {
        Crop::Window => full,
        Crop::Sheet => sheet_rect(h).expand(24.0),
        Crop::StepPanel => {
            let panel = layout.step_panel.expect("the step panel shows");
            egui::Rect::from_min_max(
                egui::pos2(0.0, panel.min.y - gap),
                egui::pos2(panel.max.x + gap, panel.max.y + gap),
            )
        }
        Crop::ViewportAndInspector => {
            let inspector = layout.inspector.expect("the Inspector shows");
            layout.viewport.union(inspector).expand(gap)
        }
    }
    .intersect(full)
}

/// Writes the window as `dir/name.png`, cropped to `crop`, once
/// generation has settled: a picture taken while the worker is busy
/// shows *Checking…* or a stale toolpath, and which it shows depends on
/// how loaded the machine is.
fn shoot(h: &mut H, dir: &Path, name: &str, crop: Crop) {
    settle(h);
    park_pointer(h);
    capture(h, dir, name, crop);
}

/// [`shoot`] with the pointer resting on the problem glyph whose name
/// holds `words`, so the picture shows the glyph's tooltip: a field's
/// problem is not written in the layout ("Field problem"), and a reader
/// of the book sees its words where the app shows them.
fn shoot_problem(h: &mut H, dir: &Path, name: &str, crop: Crop, words: &str) {
    settle(h);
    let glyph = h
        .query_all(egui_kittest::kittest::by().predicate(|node| {
            matches!(node.role(), Role::Button | Role::Image)
                && node.label().is_some_and(|label| label.contains(words))
        }))
        .next()
        .unwrap_or_else(|| panic!("{name}: no problem glyph says `{words}`"))
        .rect()
        .center();
    h.event(egui::Event::PointerMoved(glyph));
    // egui shows a tooltip after half a second, at 0.1 s a frame.
    for _ in 0..10 {
        h.step();
    }
    h.run();
    capture(h, dir, name, crop);
    park_pointer(h);
}

/// Writes the window as it stands as `dir/name.png`, cropped to `crop`.
fn capture(h: &mut H, dir: &Path, name: &str, crop: Crop) {
    let crop = region(h, crop);
    let image = h.render().expect("the window renders");
    let (width, height) = (image.width(), image.height());
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "pixel coordinates inside the window"
    )]
    let px = |points: f32, most: u32| ((points * SCALE).round() as u32).min(most);
    let (x0, y0) = (px(crop.min.x, width), px(crop.min.y, height));
    let (x1, y1) = (px(crop.max.x, width), px(crop.max.y, height));
    assert!(x1 > x0 && y1 > y0, "{name}: an empty crop");
    // RGB, since the window is opaque.
    let raw = image.as_raw();
    let mut rgb = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 3) as usize);
    for y in y0..y1 {
        let row = (y * width * 4) as usize;
        for x in x0..x1 {
            let at = row + (x * 4) as usize;
            rgb.extend_from_slice(&raw[at..at + 3]);
        }
    }
    let path = dir.join(format!("{name}.png"));
    let file = std::fs::File::create(&path).expect("the picture's file");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), x1 - x0, y1 - y0);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().expect("the PNG header");
    writer.write_image_data(&rgb).expect("the PNG data");
    writer.finish().expect("the PNG is written");
}

fn click(h: &mut H, label: &str) {
    h.get_by_label(label).click();
    h.run();
}

/// Clicks the button `label` and lets the window settle. A button that
/// asks for a picture (*New from picture…*, *Add picture*) hands the
/// file to a thread that decodes it, and the sheet opens when that lands.
/// `run` gives a window four frames to stop asking for more, so a picture
/// landing between two of them failed the test with "exceeded max_steps";
/// the frames are drawn one at a time until the picture has landed, as
/// the kittest drop tests draw them (`common::settle_picture`), and only
/// then is the window left to settle. A button that starts no decode
/// costs three frames more.
fn click_button(h: &mut H, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    common::settle_picture(h);
}

fn click_in_sheet(h: &mut H, label: &str) {
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::Button, label)
        .click();
    h.run();
}

/// Types `text` into the text field named `label`, replacing what it
/// holds, and leaves it with Enter, so the field commits and no field
/// keeps the keyboard focus.
fn type_in(h: &mut H, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text(text.to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
}

/// What the text field named `label` shows.
fn field(h: &H, label: &str) -> String {
    h.get_by_role_and_label(Role::TextInput, label)
        .value()
        .unwrap_or_default()
}

/// Whether the last frame painted text containing `needle`: the
/// Viewport's legend and captions are painted, not controls.
fn painted(h: &H, needle: &str) -> bool {
    h.output().shapes.iter().any(|clipped| {
        matches!(&clipped.shape, egui::Shape::Text(text) if text.galley.text().contains(needle))
    })
}

/// The step **Undo** would take back, as the Edit menu names it.
fn undo_label(h: &H) -> String {
    h.state().app().undo_label().unwrap_or_default().to_owned()
}

/// [`type_in`] for a field of the open sheet.
fn type_in_sheet(h: &mut H, label: &str, text: &str) {
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::TextInput, label)
        .focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.event(egui::Event::Text(text.to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
}

/// Opens the operation editor's group `title`: its header, the rightmost
/// button of that name, since the editor is the right-hand card.
fn open_group(h: &mut H, title: &str) {
    h.query_all_by_role_and_label(Role::Button, title)
        .max_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
        .unwrap_or_else(|| panic!("no {title} group"))
        .click();
    h.run();
}

/// Opens the Export step's *Program Details*, unless it is open: the
/// window leaves it as the user left it, and closed it says how many
/// programs there are.
fn open_program_details(h: &mut H) {
    // Closed, its header's value is its summary; open, it has none.
    let closed = h.get_by_label("Program Details").value().is_some();
    if closed {
        click(h, "Program Details");
    }
}

/// Makes row `row` of the chapter's tools table in the open Tool Library:
/// *New tool*, then each cell typed into the editing pane's field of the
/// header's label. An end mill is what *New tool* makes, so the Type is
/// only checked.
fn make_library_tool(h: &mut H, header: &[String], row: &[String]) {
    h.get_by_role(Role::Dialog)
        .query_all_by_role_and_label(Role::Button, "New tool")
        .next()
        .expect("New tool")
        .click();
    h.run();
    for (label, cell) in header.iter().zip(row) {
        let value = cell.replace('`', "");
        match (label.as_str(), value.as_str()) {
            (_, "") => {}
            ("Type", kind) => assert_eq!(kind, "End mill", "New tool makes an end mill"),
            (label, value) => type_in_sheet(h, label, value),
        }
    }
}

/// Ticks library row `name` in the open Tool Library.
fn tick(h: &mut H, name: &str) {
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::CheckBox, name)
        .click();
    h.run();
}

/// The drawing part `part` starts from, copied into `dir` as a reader
/// puts it in a folder, so the sheet shows a plain path.
fn drawing_in(dir: &Path, text: &str, part: &str) -> PathBuf {
    let name = app_steps::drawing_of(text, part);
    let to = dir.join(&name);
    std::fs::copy(app_steps::drawing_path(&name), &to).expect("the drawing is copied");
    to
}

/// The Stock step's thickness the chapter gives part `part`.
fn thickness_of(text: &str, part: &str) -> String {
    let rows = app_steps::table(text, &format!("part {part}"));
    let stock = rows
        .iter()
        .find(|row| row[0] == "Stock")
        .expect("a Stock row");
    app_steps::settings(&stock[1])[0].1.clone()
}

/// The coaster, end to end, in the window: every step of the chapter's
/// first part, with a picture at each.
fn coaster(h: &mut H, dialogs: &QueuedDialogs, dir: &Path, out: &Path, text: &str) {
    let header = app_steps::header(text, "tools");
    let tools = app_steps::table(text, "tools");

    // 1. The start screen, and New from drawing…
    shoot(h, out, "01-start-screen", Crop::Window);
    dialogs.answer(&drawing_in(dir, text, "coaster"));
    click_button(h, "New from drawing…");
    shoot(h, out, "02-new-from-drawing", Crop::Sheet);
    click_in_sheet(h, "Create project");
    settle(h);
    assert_eq!(
        h.state().step(),
        dc_app::steps::Step::Stock,
        "a project fresh from a drawing opens on Stock"
    );

    // 2. The stock: the thickness.
    shoot(h, out, "03-stock-thickness-required", Crop::Window);
    type_in(h, "Thickness", &thickness_of(text, "coaster"));
    settle(h);
    shoot(h, out, "04-stock", Crop::StepPanel);

    // 3. The tool: made in the library, then added to the project.
    click_button(h, "Continue");
    assert_eq!(h.state().step(), dc_app::steps::Step::Tools);
    shoot(h, out, "05-tools-empty", Crop::StepPanel);
    click_button(h, "Tool Library…");
    make_library_tool(h, &header, &tools[0]);
    tick(h, "1/4 end mill");
    shoot(h, out, "06-tool-library", Crop::Sheet);
    click_in_sheet(h, "Add 1 tool to project");
    settle(h);
    h.get_by_role_and_label(Role::ListItem, "1/4 end mill")
        .click();
    h.run();
    shoot(h, out, "07-tools", Crop::Window);

    // 4. The Profile: select the circle, Add ▸ Profile, its two numbers,
    // Place tabs.
    click_button(h, "Continue");
    assert_eq!(h.state().step(), dc_app::steps::Step::Operations);
    let on_the_circle = common::on_screen(h, dc_geometry::Point::new(100.0, 55.0));
    common::click_at(h, on_the_circle, egui::Modifiers::NONE);
    click_button(h, "Add");
    shoot(h, out, "08-add-menu", Crop::Window);
    h.get_by_role_and_label(Role::MenuItem, "Profile").click();
    h.run();
    settle(h);
    shoot(h, out, "09-profile-new", Crop::ViewportAndInspector);
    open_group(h, "Depth");
    let row = &app_steps::table(text, "operations coaster")[0];
    for (label, value) in app_steps::settings(&row[4]) {
        if value.is_empty() {
            click_button(h, &label);
        } else {
            type_in(h, &label, &value);
        }
        settle(h);
    }
    shoot(h, out, "10-profile", Crop::Window);
    go_to(h, "Design");
    assert!(
        h.query_by_label_contains("4 tabs").is_some(),
        "the placed tabs are listed under Tabs on the Design step"
    );
    go_to(h, "Operations");

    // 5. The preview: the Inspector closed, the Layers popover, then the
    // cuts coloured by depth with the program's extents drawn.
    click(h, "Close the Inspector");
    click_button(h, "Layers");
    shoot(h, out, "11-layers", Crop::Window);
    click(h, "Program extents");
    h.key_press(egui::Key::Escape);
    h.run();
    click(h, "By depth");
    shoot(h, out, "12-by-depth", Crop::Window);
    click(h, "By operation");
    click_button(h, "Layers");
    click(h, "Program extents");
    h.key_press(egui::Key::Escape);
    h.run();

    // 6. Save, then Export.
    let saved = dir.join("coaster.dcv");
    dialogs.answer(&saved);
    common::command_key(h, egui::Key::S);
    h.run();
    settle(h);
    assert!(saved.exists(), "⌘S saved the project");
    // Continue leads through Simulate, which nothing has built yet.
    click_button(h, "Continue");
    assert_eq!(h.state().step(), dc_app::steps::Step::Simulate);
    settle(h);
    shoot(h, out, "12a-simulate", Crop::Window);
    click_button(h, "Continue");
    assert_eq!(h.state().step(), dc_app::steps::Step::Export);
    settle(h);
    open_program_details(h);
    shoot(h, out, "13-export", Crop::Window);
    click_button(h, "Export G-code");
    settle(h);
    click(h, "Run instructions");
    // The result is a sheet: Done closes it, and the step keeps a line.
    shoot(h, out, "14-export-result", Crop::Sheet);
    click_button(h, "Done");
    assert!(
        h.query_by_role_and_label(Role::Button, "Show result")
            .is_some(),
        "the step can open the result again"
    );

    // The window did what the chapter's tables say: the project it holds
    // is the one the steps build headless, and the program it wrote names
    // the operation and the tool as the reader left them.
    let lib = app_steps::library(text);
    let steps = app_steps::build(text, "coaster", &lib);
    assert_eq!(
        h.state().app().serialize().unwrap(),
        steps.serialize().unwrap(),
        "the window's coaster is the chapter's"
    );
    let program = std::fs::read_to_string(dir.join("coaster.nc")).expect("coaster.nc is written");
    assert!(
        program.contains("( Operation 1: Profile 1 )")
            && program.contains("( Tool 1: 1/4 end mill )"),
        "the program names the operation and the tool"
    );
}

/// A part of the chapter built by its steps and saved as `<stem>.dcv` in
/// a folder named `stem` beside `dir`.
fn built(text: &str, part: &str, stem: &str, dir: &Path) -> PathBuf {
    let lib = app_steps::library(text);
    let app = app_steps::build(text, part, &lib);
    let dir = dir.with_file_name(stem);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the part's folder");
    let path = dir.join(format!("{stem}.dcv"));
    std::fs::write(&path, app.serialize().expect("the project saves")).expect("written");
    path
}

/// The plaque's second tool, made and added in the window that still
/// holds the coaster's library.
fn second_tool(h: &mut H, dialogs: &QueuedDialogs, dir: &Path, out: &Path, text: &str) {
    let header = app_steps::header(text, "tools");
    let tools = app_steps::table(text, "tools");
    dialogs.answer(&drawing_in(dir, text, "plaque"));
    click_button(h, "File");
    click(h, "New Project from Drawing…");
    click_in_sheet(h, "Create project");
    settle(h);
    // The squiggle is an open path nothing cuts yet, a warning that marks
    // Design, so the plaque opens there.
    assert_eq!(h.state().step(), dc_app::steps::Step::Design);
    go_to(h, "Stock");
    type_in(h, "Thickness", &thickness_of(text, "plaque"));
    go_to(h, "Tools");
    click_button(h, "Tool Library…");
    make_library_tool(h, &header, &tools[1]);
    tick(h, "1/4 end mill");
    tick(h, "1/8 end mill");
    shoot(h, out, "15-plaque-tool-library", Crop::Sheet);
    click_in_sheet(h, "Add 2 tools to project");
    settle(h);
    let names: Vec<String> = h
        .state()
        .app()
        .project()
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect();
    assert_eq!(names, ["1/4 end mill", "1/8 end mill"]);

    // The plaque's first operation, as the chapter's table gives it,
    // with the gestures the chapter names: the shapes picked in the
    // Design Tree (click, then Shift-click), Add ▸ kind on the Operations
    // step, the name typed in the editor's header, the tool picked from
    // the Tool row, then each field.
    let row = &app_steps::table(text, "operations plaque")[0];
    let [name, kind, shapes, tool, then] = &row[..] else {
        panic!("an operation's row has five cells");
    };
    go_to(h, "Design");
    for (k, shape) in app_steps::names(shapes).iter().enumerate() {
        let at = h
            .get_by_role_and_label(Role::TreeItem, shape)
            .rect()
            .center();
        let modifiers = if k == 0 {
            egui::Modifiers::NONE
        } else {
            egui::Modifiers::SHIFT
        };
        common::click_at(h, at, modifiers);
    }
    go_to(h, "Operations");
    click_button(h, "Add");
    h.get_by_role_and_label(Role::MenuItem, kind).click();
    h.run();
    let made = format!("{kind} 1");
    click_button(h, &made);
    h.get_by_role_and_label(Role::TextInput, &format!("Rename {made}"))
        .type_text(&app_steps::names(name)[0]);
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Tool").click();
    h.run();
    h.get_by_role_and_label(Role::Button, &format!("{} (T2)", app_steps::names(tool)[0]))
        .click();
    h.run();
    for group in ["Depth", "Heights"] {
        open_group(h, group);
    }
    for (label, value) in app_steps::settings(then) {
        type_in(h, &label, &value);
    }
    settle(h);
    shoot(h, out, "16-plaque-first-operation", Crop::Window);

    // The operation the window made is the one the chapter's steps build.
    let lib = app_steps::library(text);
    let steps = app_steps::build(text, "plaque", &lib);
    assert_eq!(
        h.state().app().project().operations[0],
        steps.project().operations[0],
        "the window's first plaque operation is the chapter's"
    );
    assert_eq!(h.state().app().project().tools, steps.project().tools);
}

/// The quick start "From SVG to G-code in the app"
/// (`docs/book/src/quick-start/app.md`): the coaster driven through the
/// window, the plaque's second tool made in it, then the plaque, the sign
/// and the inlay pair as the chapter's tables build them, each opened in
/// the window.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn quick_start_screenshots() {
    let out = out_dir("quick-start");
    // A short path, so the folder reads whole in the pictures.
    let dir = std::env::temp_dir().join("coaster");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let text = app_steps::chapter();
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = window(&dir, None, &dialogs) else {
        return;
    };
    coaster(&mut h, &dialogs, &dir, &out, &text);
    second_tool(&mut h, &dialogs, &dir, &out, &text);
    drop(h);

    let plaque = built(&text, "plaque", "plaque", &dir);
    let mut h = window(&dir, Some(plaque), &dialogs).unwrap();
    open_operation(&mut h, "Panel");
    settle(&mut h);
    shoot(&mut h, &out, "17-plaque-operations", Crop::Window);
    go_to(&mut h, "Export");
    settle(&mut h);
    open_program_details(&mut h);
    shoot(&mut h, &out, "18-plaque-export", Crop::StepPanel);
    drop(h);

    let sign = built(&text, "sign", "sign", &dir);
    let mut h = window(&dir, Some(sign), &dialogs).unwrap();
    open_operation(&mut h, "Background");
    settle(&mut h);
    shoot(&mut h, &out, "19-sign-v-carve", Crop::Window);
    drop(h);

    let inlay = built(&text, "inlay", "dc", &dir);
    let mut h = window(&dir, Some(inlay), &dialogs).unwrap();
    open_operation(&mut h, "DC");
    settle(&mut h);
    shoot(&mut h, &out, "20-inlay", Crop::Window);
    go_to(&mut h, "Export");
    settle(&mut h);
    open_program_details(&mut h);
    shoot(&mut h, &out, "21-inlay-export", Crop::StepPanel);
    drop(h);
    for folder in ["coaster", "plaque", "sign", "dc"] {
        std::fs::remove_dir_all(dir.with_file_name(folder)).ok();
    }
}

/// As [`settle`] while a tool is in hand: the checking is done before a
/// picture is taken, and the window is then drawn a fixed number of
/// frames, since a tool bar that is laying itself out asks for more
/// frames than `run` allows.
fn steady(h: &mut H) {
    while h.state().app().generation().busy()
        || h.state().worker_busy()
        || h.state().export_planning()
        || h.state().simulation_busy()
    {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(12);
}

/// The pictures of the quick start "Your first design": the hook plate
/// drawn in the window by the chapter's own steps (`design_window`), a
/// picture at each point the chapter shows one; then its tools and
/// operations, and the Export step. The window's project is held to the
/// one the steps build with no window, as `first_design.rs` holds it.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn first_design_screenshots() {
    use design_window::Stage;
    let out = out_dir("quick-start");
    let dir = std::env::temp_dir().join("hook-plate");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let text = design_steps::chapter();
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = window(&dir, None, &dialogs) else {
        return;
    };
    shoot(&mut h, &out, "design-01-start-screen", Crop::Window);
    h.get_by_label("Draw from scratch").click();
    h.run_steps(12);
    shoot(&mut h, &out, "design-02-draw-from-scratch", Crop::Window);

    // The board: the Stock step's three sizes.
    go_to(&mut h, "Stock");
    for (label, value) in app_steps::settings(&design_steps::part_cell(&text, "Stock")) {
        type_in(&mut h, &label, &value);
        h.run_steps(12);
    }
    shoot(&mut h, &out, "design-03-stock", Crop::Window);
    go_to(&mut h, "Design");
    h.key_press(egui::Key::F);
    h.run_steps(12);

    design_window::draw_all(&mut h, &text, &mut |h, stage| {
        let name = match stage {
            Stage::Armed("Rectangle 1") => "design-04-rectangle-tool",
            Stage::Typed("Rectangle 1") => "design-05-rectangle-typed",
            Stage::Drawn("Rectangle 1") => "design-06-plate",
            Stage::Typed("Line 1") => "design-07-construction-line",
            Stage::Typed("Slot 1") => "design-08-slot",
            Stage::Typed("Circle 1") => "design-09-hole",
            Stage::Typed("Hexagon 1") => "design-10-hexagon",
            Stage::Typed("Text 1") => "design-11-text",
            Stage::Set("Slot 1") => "design-12-array-slots",
            Stage::Set("Circle 1") => "design-13-array-holes",
            Stage::Arranged("Text 1") => "design-14-text-centred",
            _ => return,
        };
        steady(h);
        capture(h, &out, name, Crop::Window);
    });
    let steps = design_steps::drawn(&text);
    design_window::assert_same_drawing(h.state().app().project(), steps.project());
    h.state_mut().app_mut().select(dc_app::Selection::Nothing);
    h.run_steps(12);
    shoot(&mut h, &out, "design-15-drawn", Crop::Window);
    // Saved, as the chapter says, so the programs carry the part's name.
    let saved = dir.join("hook-plate.dcv");
    dialogs.answer(&saved);
    common::command_key(&h, egui::Key::S);
    h.run_steps(12);
    settle(&mut h);
    assert!(saved.exists(), "⌘S saved the project");

    // A week later: the slot's width typed in Properties, and both slots
    // follow, since they are linked copies.
    h.get_by_role_and_label(Role::TreeItem, "Slot 1").click();
    h.run_steps(12);
    shoot(
        &mut h,
        &out,
        "design-16-slot-properties",
        Crop::ViewportAndInspector,
    );

    // The rest of the chapter: tools and operations, then Export.
    let lib = app_steps::library(&text);
    design_steps::finish(h.state_mut().app_mut(), &text, &lib);
    h.state_mut().app_mut().select(dc_app::Selection::Nothing);
    go_to(&mut h, "Tools");
    settle(&mut h);
    shoot(&mut h, &out, "design-17-tools", Crop::StepPanel);
    go_to(&mut h, "Operations");
    settle(&mut h);
    shoot(&mut h, &out, "design-18-operations", Crop::Window);
    open_operation(&mut h, "Lettering");
    settle(&mut h);
    shoot(&mut h, &out, "design-19-lettering", Crop::Window);
    go_to(&mut h, "Export");
    settle(&mut h);
    open_program_details(&mut h);
    shoot(&mut h, &out, "design-20-export", Crop::StepPanel);
    drop(h);
    std::fs::remove_dir_all(&dir).ok();
}

/// The pictures of the user guide's drawing chapters (phase 5,
/// "Documentation deliverables"): the Draw button's list, a snapped
/// point, the Font list, a path's nodes, an offset previewed, a picture
/// being scaled to trace over, and the Measure tool's tape. Each is
/// taken on the hook plate the quick start "Your first design" draws
/// (`design_steps::drawn`), so the chapters show a part the reader has.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn drawing_guide_screenshots() {
    let out = out_dir("user-guide");
    let dir = std::env::temp_dir().join("hook-plate-guide");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let text = design_steps::chapter();
    let project = dir.join("hook-plate.dcv");
    std::fs::write(
        &project,
        design_steps::drawn(&text)
            .serialize()
            .expect("the project saves"),
    )
    .unwrap();
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = window(&dir, Some(project), &dialogs) else {
        return;
    };
    go_to(&mut h, "Design");
    h.key_press(egui::Key::F);
    h.run_steps(12);
    // The pointer at a project point, with the frames a tool bar takes
    // to lay itself out.
    let move_to = |h: &mut H, x: f64, y: f64| {
        let at = at_mm(h, x, y);
        h.event(egui::Event::PointerMoved(at));
        h.run_steps(12);
        at
    };
    let press = |h: &mut H, at: egui::Pos2| {
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.run_steps(12);
    };
    let menu = |h: &mut H, path: &[&str]| {
        // A row with a key carries the key in its label.
        for item in path {
            h.query_all_by_role(Role::Button)
                .find(|node| {
                    node.accesskit_node()
                        .label()
                        .is_some_and(|label| label.starts_with(item))
                })
                .unwrap_or_else(|| panic!("no menu row {item}"))
                .click();
            h.run_steps(12);
        }
        h.event(egui::Event::PointerGone);
        h.run_steps(12);
    };
    let select = |h: &mut H, name: &str| {
        let id = h
            .state()
            .app()
            .project()
            .instances
            .iter()
            .find(|i| i.name == name)
            .expect("the shape")
            .id
            .clone();
        h.state_mut()
            .app_mut()
            .select(dc_app::Selection::Instances(vec![id]));
        h.run_steps(12);
    };

    // The tool strip, with the shapes' list open beside its button.
    h.get_by_role_and_label(Role::Button, "Shape tools").click();
    h.run_steps(12);
    steady(&mut h);
    capture(&mut h, &out, "draw-tools", Crop::Window);
    // The Line tool, for the next picture: its key closes the list.
    h.key_press(egui::Key::Escape);
    h.run_steps(12);
    h.key_press(egui::Key::P);
    h.run_steps(12);

    // A point about to be taken, snapped to the centre of a hole.
    move_to(&mut h, 18.6, 18.4);
    steady(&mut h);
    capture(&mut h, &out, "draw-snap", Crop::Window);

    // The Font list of the Text tool.
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::T);
    h.run_steps(12);
    h.event(egui::Event::PointerGone);
    h.run_steps(4);
    h.get_by_role_and_label(Role::ComboBox, "Font").click();
    h.run_steps(12);
    steady(&mut h);
    capture(&mut h, &out, "draw-fonts", Crop::Window);
    h.key_press(egui::Key::Escape);
    h.run_steps(12);
    h.key_press(egui::Key::V);
    h.run_steps(12);

    // Measure: from one hole's centre to the next.
    h.key_press(egui::Key::K);
    h.run_steps(12);
    let at = move_to(&mut h, 18.0, 18.0);
    press(&mut h, at);
    let at = move_to(&mut h, 162.0, 18.0);
    press(&mut h, at);
    select(&mut h, "Rectangle 1");
    h.event(egui::Event::PointerGone);
    h.run_steps(12);
    steady(&mut h);
    capture(&mut h, &out, "draw-measure", Crop::Window);
    h.key_press(egui::Key::Escape);
    h.run_steps(12);

    // Offset…: the plate, 5 mm inward, previewed.
    select(&mut h, "Rectangle 1");
    menu(&mut h, &["Shape", "Offset…"]);
    h.get_by_role_and_label(Role::RadioButton, "Inward").click();
    h.run_steps(12);
    h.event(egui::Event::PointerGone);
    h.run_steps(12);
    steady(&mut h);
    capture(&mut h, &out, "draw-offset", Crop::Window);
    h.key_press(egui::Key::Escape);
    h.run_steps(12);

    // Edit nodes: the plate as a path, one corner's nodes selected.
    select(&mut h, "Rectangle 1");
    menu(&mut h, &["Shape", "Convert to Path"]);
    h.key_press(egui::Key::N);
    h.run_steps(12);
    let at = move_to(&mut h, 170.0, 82.0);
    press(&mut h, at);
    h.event(egui::Event::PointerGone);
    h.run_steps(12);
    steady(&mut h);
    capture(&mut h, &out, "draw-nodes", Crop::Window);
    drop(h);

    // Tracing: a picture on a blank project, faded, with Set scale…'s
    // two points clicked.
    let Some(mut h) = window(&dir, None, &dialogs) else {
        return;
    };
    h.get_by_label("Draw from scratch").click();
    h.run_steps(12);
    let picture = common::write_colour_png(&dir, "sketch.png", &common::landscape(480, 320));
    let mut sheet = dc_app::import::PictureImport::open(
        dc_import::ImageFormat::Png,
        "sketch.png",
        &std::fs::read(&picture).unwrap(),
        dc_app::import::Purpose::Import,
    );
    sheet.set_width_mm(90.0);
    {
        let app = h.state_mut().app_mut();
        app.import_picture(&sheet).unwrap();
        let id = app.project().bitmaps[0].id.clone();
        app.run(dc_app::Command::SetBitmapOpacity {
            ids: vec![id.clone()],
            opacity_fraction: 0.4,
        })
        .unwrap();
        app.arm(dc_app::Tool::Select);
        app.select(dc_app::Selection::Bitmaps(vec![id]));
    }
    go_to(&mut h, "Design");
    h.run_steps(12);
    steady(&mut h);
    capture(&mut h, &out, "draw-backdrop", Crop::ViewportAndInspector);
    h.get_by_role_and_label(Role::Button, "Set scale…").click();
    h.run_steps(12);
    let at = move_to(&mut h, 10.0, 12.0);
    press(&mut h, at);
    h.run_steps(30);
    let at = move_to(&mut h, 80.0, 12.0);
    press(&mut h, at);
    h.event(egui::Event::PointerGone);
    h.run_steps(12);
    steady(&mut h);
    capture(&mut h, &out, "draw-set-scale", Crop::Window);
    drop(h);
    std::fs::remove_dir_all(&dir).ok();
}

/// The plaque as the quick start's tables build it, in a folder named
/// `plaque` under a fresh scratch directory `name`, and a window on it;
/// `None` with no wgpu adapter.
fn plaque_window(name: &str, dialogs: &QueuedDialogs) -> Option<(H, PathBuf)> {
    let dir = std::env::temp_dir().join(name).join("scratch");
    let _ = std::fs::remove_dir_all(dir.parent().expect("a parent"));
    std::fs::create_dir_all(&dir).expect("the scratch directory");
    let plaque = built(&app_steps::chapter(), "plaque", "plaque", &dir);
    let h = window(&dir, Some(plaque), dialogs)?;
    Some((h, dir))
}

/// The plaque's first tool that an operation cuts with, without its feed:
/// an error that blocks export.
fn delete_a_feed(h: &mut H) {
    let project = h.state().app().project();
    let used = project.operations[0].tool().clone();
    let mut tool = project.tools.iter().find(|t| t.id == used).unwrap().clone();
    tool.feed_mm_min = None;
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::UpdateTool(tool))
        .unwrap();
    settle(h);
}

/// The chapter "The app" (`docs/book/src/user-guide/the-app.md`): the
/// window with a shape selected, the rail's marks and the Warnings drawer
/// with an error in the project, and the light appearance.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn the_app_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-app", &dialogs) else {
        return;
    };

    // The six regions: a shape selected on the Design step.
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "square").click();
    h.run();
    shoot(&mut h, &out, "app-window", Crop::Window);
    h.key_press(egui::Key::Escape);
    h.run();

    // The same window in the light appearance, an operation selected.
    open_operation(&mut h, "Panel");
    settle(&mut h);
    h.state_mut().app_mut().prefs_mut().theme = dc_app::Theme::Light;
    h.run();
    shoot(&mut h, &out, "app-light", Crop::Window);
    h.state_mut().app_mut().prefs_mut().theme = dc_app::Theme::Dark;
    h.run();

    // A tool without its feed: Tools and Export need attention, and the
    // Warnings drawer says why.
    delete_a_feed(&mut h);
    go_to(&mut h, "Tools");
    shoot(&mut h, &out, "app-rail-marks", Crop::StepPanel);
    h.get_by_label_contains("Warnings:").click();
    h.run();
    shoot(&mut h, &out, "app-warnings-drawer", Crop::Window);
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The plaque's square recess with its corner relief off: what the
/// quick start "Check the cut in 3D" has the reader set in the
/// Inspector.
fn square_corners(h: &mut H) {
    let mut recess = h
        .state()
        .app()
        .project()
        .operations
        .iter()
        .find(|op| op.name() == "Square recess")
        .expect("the plaque's square recess")
        .clone();
    if let dc_project::Operation::Pocket(pocket) = &mut recess {
        pocket.corner_relief = dc_project::CornerRelief::None;
    }
    h.state_mut()
        .app_mut()
        .run(dc_app::Command::UpdateOperation(recess))
        .unwrap();
    h.run();
    settle(h);
}

/// The quick start "Check the cut in 3D"
/// (`docs/book/src/quick-start/simulate.md`) and the chapter
/// "Simulation" (`docs/book/src/user-guide/simulation.md`): the plaque
/// on the Simulate step, finished, from the top, as the Panel leaves it,
/// coloured by operation and by depth, and with the square recess's
/// corners found as uncut material.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn simulation_screenshots() {
    let quick = out_dir("quick-start");
    let guide = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-simulate", &dialogs) else {
        return;
    };

    // The step, opened from the rail: the finished stock.
    go_to(&mut h, "Simulate");
    settle(&mut h);
    shoot(&mut h, &quick, "sim-01-finished", Crop::Window);
    shoot(&mut h, &guide, "sim-finished", Crop::Window);

    // From the top, and back.
    click_button(&mut h, "Top");
    shoot(&mut h, &quick, "sim-02-top", Crop::Window);
    click_button(&mut h, "Home");

    // The stock as the Panel leaves it: the rows after it dimmed, the
    // tool where the next operation starts.
    h.get_by_role_and_label(Role::ListItem, "Panel").click();
    h.run();
    shoot(&mut h, &quick, "sim-03-after-the-panel", Crop::Window);
    shoot(&mut h, &guide, "sim-part-way", Crop::Window);
    click_button(&mut h, "Next operation");
    click_button(&mut h, "Next operation");

    // Colour.
    for (choice, out, name) in [
        ("By operation", &quick, "sim-04-by-operation"),
        ("By depth", &guide, "sim-by-depth"),
    ] {
        h.query_all_by_role_and_label(Role::RadioButton, choice)
            .next()
            .expect("Colour's choices")
            .click();
        h.run();
        shoot(&mut h, out, name, Crop::Window);
    }
    h.query_all_by_role_and_label(Role::RadioButton, "Material")
        .next()
        .expect("Colour's choices")
        .click();
    h.run();

    // What is left: the recess's corners, listed, then framed.
    square_corners(&mut h);
    h.get_by_role_and_label(Role::CheckBox, "Uncut material")
        .click();
    h.run();
    shoot(&mut h, &guide, "sim-uncut", Crop::Window);
    h.get_by_label_contains(" places · ").click();
    h.run();
    shoot(&mut h, &quick, "sim-05-uncut-corners", Crop::Window);
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The chapter "Importing drawings and pictures"
/// (`docs/book/src/user-guide/importing.md`): a project made round a
/// picture (a landscape drawn here, so no photograph needs committing),
/// the picture selected on the Design step, and a DXF drawing added to
/// it. For "Preparing artwork" (`preparing-artwork.md`, "In the app"),
/// the sheet on the chapter's own messy drawing, scrolled to the end of
/// its checks.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn importing_screenshots() {
    let out = out_dir("user-guide");
    let dir = std::env::temp_dir().join("dreamcarve-book-import");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let picture = common::write_colour_png(&dir, "landscape.png", &common::landscape(480, 320));
    let drawing = dir.join("plaque.dxf");
    std::fs::copy(app_steps::drawing_path("plaque.dxf"), &drawing).unwrap();
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = window(&dir, None, &dialogs) else {
        return;
    };

    // New from picture…: the sheet asks for one side of the picture.
    dialogs.answer(&picture);
    click_button(&mut h, "New from picture…");
    type_in_sheet(&mut h, "Width", "120");
    shoot(&mut h, &out, "import-picture-sheet", Crop::Sheet);
    click_in_sheet(&mut h, "Create project");
    settle(&mut h);

    // The picture on the Design step, selected: its row, its handles on
    // the Viewport, its Properties in the Inspector.
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "landscape").click();
    h.run();
    settle(&mut h);
    shoot(&mut h, &out, "import-picture-selected", Crop::Window);

    // Add drawing: a DXF's sheet has the importer's options.
    dialogs.answer(&drawing);
    click_button(&mut h, "Add drawing");
    shoot(&mut h, &out, "import-dxf-sheet", Crop::Sheet);
    h.key_press(egui::Key::Escape);
    h.run();

    // Add drawing on the messy SVG: the artwork checks, all eight, and
    // the line under them that points to `image-prep`.
    let messy = dir.join("messy.svg");
    std::fs::copy(common::fixture("prep/messy.svg"), &messy).unwrap();
    dialogs.answer(&messy);
    click_button(&mut h, "Add drawing");
    let sheet = h.get_by_role(Role::Dialog);
    let listed = dc_job::checks::svg(&std::fs::read(&messy).unwrap()).unwrap();
    assert_eq!(listed.len(), 8, "the chapter's eight lines");
    for check in &listed {
        assert!(
            sheet.query_all_by_label(&check.message).next().is_some(),
            "the sheet lists what the chapter prints: {}",
            check.line()
        );
    }
    sheet.get_by_label("Preparing artwork").scroll_to_me();
    h.run();
    shoot(&mut h, &out, "import-checks-sheet", Crop::Sheet);
    drop(h);
    std::fs::remove_dir_all(&dir).ok();
}

/// The chapter "Stock, origin and heights"
/// (`docs/book/src/user-guide/stock-and-origin.md`): the plaque's Stock
/// step, and the Heights group of its Export step.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn stock_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-stock", &dialogs) else {
        return;
    };
    go_to(&mut h, "Stock");
    shoot(&mut h, &out, "stock-step", Crop::Window);
    go_to(&mut h, "Export");
    settle(&mut h);
    click_button(&mut h, "Heights");
    shoot(&mut h, &out, "stock-heights", Crop::StepPanel);
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The chapter "Checking and exporting"
/// (`docs/book/src/user-guide/exporting.md`): the plaque's Export step
/// with a tool that lacks its feed, so an error blocks export, with the
/// Post-processor group open, and written as one program for all tools,
/// with Program Details open on its two tools.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn exporting_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-export", &dialogs) else {
        return;
    };
    go_to(&mut h, "Export");
    settle(&mut h);
    click_button(&mut h, "Post-processor");
    shoot(&mut h, &out, "export-post-processor", Crop::StepPanel);
    click_button(&mut h, "Post-processor");
    delete_a_feed(&mut h);
    shoot(&mut h, &out, "export-blocked", Crop::StepPanel);

    // "The programs": one program for all tools lists each tool under
    // its one file, with what it cuts and its time, and the times add up
    // to the file's.
    undo(&mut h);
    settle(&mut h);
    h.get_by_role_and_label(Role::ComboBox, "Programs").click();
    h.run();
    click(&mut h, "One program for all tools");
    settle(&mut h);
    open_program_details(&mut h);
    for said in [
        "plaque.nc",
        "2 tools, 1 tool change",
        // In cut order, a new project's numbering (format 32), with
        // each tool's own number beside.
        "T1 1/8 end mill, numbered 2",
        "Screw holes, Border and squiggle",
        "45 s",
        "T2 1/4 end mill, numbered 1",
        "Panel, Square recess, Cut out",
        "2 min 54 s",
        "3 min 39 s",
        "Ready to write 1 program.",
    ] {
        assert!(h.query_by_label(said).is_some(), "the step says `{said}`");
    }
    assert!(
        h.query_by_label_contains(
            "Before: fit T1 1/8 end mill, numbered 2 and set work zero with it."
        )
        .is_some()
    );
    shoot(&mut h, &out, "export-one-program", Crop::StepPanel);
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// A drag of the primary button from `from` to `to` with `modifiers`
/// held, a frame per step.
fn drag_with(h: &mut H, from: egui::Pos2, to: egui::Pos2, modifiers: egui::Modifiers) {
    h.event(egui::Event::PointerMoved(from));
    h.event(egui::Event::ModifiersChanged(modifiers));
    h.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers,
    });
    h.run();
    for k in 1..=4_u8 {
        let t = f32::from(k) / 4.0;
        h.event(egui::Event::PointerMoved(from + (to - from) * t));
        h.run();
    }
    h.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers,
    });
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run();
}

/// Ctrl Z, or ⌘Z on macOS.
fn undo(h: &mut H) {
    common::command_key(h, egui::Key::Z);
    h.run();
}

/// Where project point (`x_mm`, `y_mm`) is on the window.
fn at_mm(h: &H, x_mm: f64, y_mm: f64) -> egui::Pos2 {
    common::on_screen(h, dc_geometry::Point::new(x_mm, y_mm))
}

/// What `check` says of the project, as the Warnings drawer copies it.
fn problems(h: &H) -> Vec<String> {
    dc_app::warnings::lines(h.state().app())
}

/// The chapter "Placing shapes"
/// (`docs/book/src/user-guide/placing-shapes.md`), on the plaque: every
/// gesture the chapter names, done as it says and checked against the
/// values it gives, with a picture of the square selected, of the Rotate
/// popover, of the list with a hidden row, a locked row and a linked
/// copy, of a locked shape, and of a row's menu.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn placing_shapes_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-place", &dialogs) else {
        return;
    };
    go_to(&mut h, "Design");
    let row = |h: &mut H, name: &str| {
        h.get_by_role_and_label(Role::TreeItem, name).click();
        h.run();
    };
    // X and Y are the origin's point of the box: its centre, until
    // another dot is chosen.
    let size = |h: &H| ["X", "Y", "W", "H"].map(|label| field(h, label));
    let saved = h.state().app().project().clone();

    // The square, selected from its row: its Properties.
    row(&mut h, "square");
    assert_eq!(size(&h), ["85", "33", "30", "30"]);
    assert!(h.query_by_label("Targeted by: Square recess").is_some());
    shoot(&mut h, &out, "place-selected", Crop::ViewportAndInspector);

    // Moving: X typed, the arrow keys, a drag.
    type_in(&mut h, "X", "95");
    assert_eq!(size(&h), ["95", "33", "30", "30"]);
    assert_eq!(undo_label(&h), "Move “square”");
    undo(&mut h);
    assert_eq!(size(&h), ["85", "33", "30", "30"], "Undo puts it back");
    h.key_press(egui::Key::ArrowRight);
    h.run();
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowUp);
    h.run();
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowLeft);
    h.run();
    assert_eq!(
        size(&h),
        ["85.9", "43", "30", "30"],
        "1 mm right, 10 mm up, 0.1 mm left"
    );
    for _ in 0..3 {
        undo(&mut h);
    }
    // By its edge, a quarter of the way up: the middle of a side is the
    // handle that stretches it.
    let (from, to) = (at_mm(&h, 70.0, 25.5), at_mm(&h, 60.0, 30.5));
    drag_with(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(size(&h), ["75", "38", "30", "30"], "dragged by its edge");
    assert_eq!(undo_label(&h), "Move “square”");
    undo(&mut h);

    // Resizing: W typed with the link closed and open, a corner dragged
    // with and without Alt.
    type_in(&mut h, "W", "20");
    assert_eq!(size(&h), ["85", "33", "20", "20"], "about its centre");
    assert_eq!(undo_label(&h), "Scale “square”");
    undo(&mut h);
    click(&mut h, "Keep proportions");
    type_in(&mut h, "H", "40");
    assert_eq!(size(&h), ["85", "33", "30", "40"], "the link open");
    undo(&mut h);
    click(&mut h, "Keep proportions");
    let (from, to) = (at_mm(&h, 100.0, 48.0), at_mm(&h, 105.0, 53.0));
    drag_with(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(size(&h), ["85", "33", "40", "40"], "a corner, 5 mm out");
    undo(&mut h);
    let (from, to) = (at_mm(&h, 100.0, 48.0), at_mm(&h, 110.0, 48.0));
    drag_with(&mut h, from, to, egui::Modifiers::ALT);
    assert_eq!(size(&h), ["85", "33", "50", "30"], "with Alt, one side");
    undo(&mut h);

    // Rotating: the button, R and Shift R, the handle with Shift, and
    // the popover's angle.
    click(&mut h, "Rotate 90° clockwise");
    assert_eq!(undo_label(&h), "Rotate “square” 90° clockwise");
    undo(&mut h);
    h.key_press(egui::Key::R);
    h.run();
    assert_eq!(undo_label(&h), "Rotate “square” 90° clockwise");
    undo(&mut h);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::R);
    h.run();
    assert_eq!(undo_label(&h), "Rotate “square” 90° counterclockwise");
    undo(&mut h);
    let handle = at_mm(&h, 85.0, 48.0) - egui::vec2(0.0, 20.0);
    let to = at_mm(&h, 85.0, 33.0) + egui::vec2(-60.0, -50.0);
    drag_with(&mut h, handle, to, egui::Modifiers::SHIFT);
    assert_eq!(
        size(&h),
        ["85", "33", "42.4264", "42.4264"],
        "with Shift the handle turns in 15° steps: here 45°"
    );
    assert_eq!(undo_label(&h), "Rotate “square”");
    undo(&mut h);
    click(&mut h, "Rotate by an angle");
    h.get_by_label("Angle").click();
    h.run();
    h.get_by_label("Angle").type_text("30");
    h.run();
    shoot(&mut h, &out, "place-rotate", Crop::ViewportAndInspector);
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(undo_label(&h), "Rotate “square” 30° counterclockwise");
    assert_eq!(size(&h), ["85", "33", "40.9808", "40.9808"]);
    undo(&mut h);
    click_button(&mut h, "Arrange");
    click(&mut h, "Rotate…");
    assert!(
        h.query_by_label("Angle").is_some(),
        "Arrange ▸ Rotate… opens the same popover"
    );
    h.key_press(egui::Key::Escape);
    h.run();

    // Flipping, and Centre on Stock (the stock is 170 × 120).
    click(&mut h, "Flip horizontal");
    assert_eq!(undo_label(&h), "Flip “square” horizontally");
    undo(&mut h);
    click(&mut h, "Flip vertical");
    assert_eq!(undo_label(&h), "Flip “square” vertically");
    undo(&mut h);
    click_button(&mut h, "Arrange");
    click(&mut h, "Center on Stock");
    assert_eq!(size(&h), ["85", "60", "30", "30"]);
    assert_eq!(undo_label(&h), "Center “square” on stock");
    undo(&mut h);

    // Mirror…: the line's first point clicked 10 mm right of the square
    // and its angle typed upright, the mirrored copy previewed; Enter
    // makes it. (The angle goes to the tool as its field would send it:
    // Enter in the field would mirror before the picture.)
    click_button(&mut h, "Arrange");
    click(&mut h, "Mirror…");
    assert_eq!(
        h.state().app().tool(),
        dc_app::Tool::Adjust(dc_app::tool::Adjust::Mirror)
    );
    let first = at_mm(&h, 110.0, 18.0);
    common::click_at(&mut h, first, egui::Modifiers::NONE);
    h.state_mut()
        .app_mut()
        .tool_event(dc_app::tool::Event::Field {
            field: dc_app::tool::SizeField::Angle,
            text: "90".to_owned(),
        });
    h.run();
    shoot(&mut h, &out, "place-mirror", Crop::Window);
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(undo_label(&h), "Mirror “square”");
    assert!(h.query_by_label("Properties · square (2)").is_some());
    undo(&mut h);
    row(&mut h, "square");
    assert_eq!(h.state().app().project(), &saved, "every step was undone");

    // A linked copy; a hidden shape; a locked one.
    common::command_key(&h, egui::Key::D);
    h.run();
    assert_eq!(undo_label(&h), "Duplicate “square”");
    assert!(h.query_by_label("Properties · square (2)").is_some());
    assert_eq!(size(&h), ["95", "43", "30", "30"], "10 mm right and up");
    // The copy is cut as its source is (phase 6, capability 127a).
    assert!(h.query_by_label("Targeted by: Square recess").is_some());
    row(&mut h, "island");
    h.key_press(egui::Key::H);
    h.run();
    assert_eq!(undo_label(&h), "Hide “island”");
    row(&mut h, "square (2)");
    h.key_press(egui::Key::L);
    h.run();
    assert_eq!(undo_label(&h), "Lock “square (2)”");
    settle(&mut h);
    // The copy lies 10 mm from its original, over it and across the
    // pocket's outline (acceptance 106), and is cut by the square's
    // pocket as the square is (phase 6, capability 127a): the two
    // outlines that pocket cuts cross, an error, and the overlap
    // warning, as the chapter says.
    let said = problems(&h);
    assert!(
        matches!(said.as_slice(), [cross, overlap]
        if cross.starts_with("error: shapes `square` (instance `i4`, profile 0) and \
            `square (2)`")
            && cross.ends_with("cross each other; separate them or merge them into one shape")
            && overlap.starts_with(
                "warning: shapes_overlap: 2 pair(s) of shapes overlap; the first is \
                 `pocket` and `square (2)`"
            )),
        "the copy crosses the square it is cut with: {said:?}"
    );
    shoot(&mut h, &out, "place-list", Crop::StepPanel);
    shoot(&mut h, &out, "place-locked", Crop::ViewportAndInspector);
    h.key_press(egui::Key::ArrowRight);
    h.run();
    assert_eq!(size(&h), ["95", "43", "30", "30"], "a locked shape stays");
    assert!(h.query_by_label("shape “square (2)” is locked").is_some());
    // With the square selected too: a nudge moves neither, and Rotate
    // turns the one that is not locked.
    h.get_by_role_and_label(Role::TreeItem, "square")
        .click_modifiers(egui::Modifiers::COMMAND);
    h.run();
    h.key_press(egui::Key::ArrowRight);
    h.run();
    assert_eq!(
        undo_label(&h),
        "Lock “square (2)”",
        "no step: neither moved"
    );
    click(&mut h, "Rotate 90° clockwise");
    assert_eq!(undo_label(&h), "Rotate “square” 90° clockwise");
    assert!(
        h.query_by_label_contains("“square (2)” is locked, so it stayed")
            .is_some(),
        "the status bar names the shape that stayed"
    );
    undo(&mut h);
    row(&mut h, "square (2)");
    h.key_press(egui::Key::L);
    h.run();
    assert_eq!(undo_label(&h), "Unlock “square (2)”");

    // A shape moved past the stock's right edge: its cut is an error,
    // and the Stock step says the shape reaches past the stock. There
    // it also crosses the plaque's outline, which is a warning.
    row(&mut h, "square");
    type_in(&mut h, "X", "165");
    settle(&mut h);
    let said = problems(&h);
    assert!(
        matches!(said.as_slice(), [error, overlap]
            if error == "error: operation `op4` cuts off the stock: 10.930 mm past the +X (right) edge"
                && overlap.starts_with("warning: shapes_overlap: ")
                && overlap.contains("the first is `outline` and `square`")),
        "{said:?}"
    );
    go_to(&mut h, "Stock");
    assert!(
        h.query_by_label_contains("reaches past the stock")
            .is_some()
    );
    go_to(&mut h, "Design");
    undo(&mut h);
    row(&mut h, "island");
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::H);
    h.run();
    assert_eq!(undo_label(&h), "Show “island”");

    // A row's menu.
    h.get_by_role_and_label(Role::TreeItem, "pocket")
        .click_secondary();
    h.run();
    for item in ["Rename", "Duplicate", "Zoom to", "Add operation"] {
        assert!(h.query_by_label(item).is_some(), "the menu has {item}");
    }
    shoot(&mut h, &out, "place-menu", Crop::StepPanel);
    h.key_press(egui::Key::Escape);
    h.run();

    // Deleting: the copy no operation targets, then the square the
    // Square recess cuts, which leaves that Pocket with nothing to cut.
    row(&mut h, "square (2)");
    h.key_press(egui::Key::Delete);
    h.run();
    assert_eq!(undo_label(&h), "Delete “square (2)”");
    row(&mut h, "square");
    h.key_press(egui::Key::Delete);
    h.run();
    settle(&mut h);
    assert_eq!(undo_label(&h), "Delete “square”");
    assert_eq!(
        problems(&h),
        [
            "error: operation `Square recess` (`op4`) is enabled but has no targets, so it would \
          cut nothing; add targets or disable it"
        ]
    );
    let without = h.state().app().project().clone();
    undo(&mut h);
    settle(&mut h);
    let targets = |project: &dc_project::Project| project.operations[3].targets().len();
    assert_eq!(
        (targets(&without), targets(h.state().app().project())),
        (0, 1),
        "Undo puts the square back among the Square recess's targets"
    );
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The pictures chapters, "Images"
/// (`docs/book/src/user-guide/images.md`, "In the app") and "Photo
/// V-Carve operation" (`photo-v-carve.md`, "In the app"), on a landscape
/// drawn here so no photograph needs committing. First a picture added
/// to the plaque: the sheet, the note about its colour, and every way
/// the chapter gives of moving and resizing it. Then a project made
/// round the picture and carved: the three required values, the editor,
/// and the grooves by depth.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn pictures_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-pictures", &dialogs) else {
        return;
    };
    let picture = common::write_colour_png(&dir, "landscape.png", &common::landscape(480, 320));

    // Add picture: the sheet's button is off until a side is typed, and
    // the other side follows the pixels (480 × 320).
    go_to(&mut h, "Design");
    dialogs.answer(&picture);
    click_button(&mut h, "Add picture");
    let add = h
        .get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::Button, "Add picture");
    assert!(add.accesskit_node().is_disabled(), "no size typed yet");
    type_in_sheet(&mut h, "Height", "40");
    let width = h
        .get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::TextInput, "Width")
        .value();
    assert_eq!(width.as_deref(), Some("60"));
    shoot(&mut h, &out, "picture-add-sheet", Crop::Sheet);
    click_in_sheet(&mut h, "Add picture");
    settle(&mut h);

    // It lands at the stock's bottom-left corner, selected, as one step,
    // and the conversion to grayscale is a note in the Warnings drawer.
    let size = |h: &H| ["X", "Y", "W", "H"].map(|label| field(h, label));
    assert_eq!(size(&h), ["0", "0", "60", "40"]);
    assert_eq!(field(&h, "Name"), "landscape");
    assert_eq!(field(&h, "Pixels"), "480 × 320 px");
    assert_eq!(undo_label(&h), "Import landscape.png");
    assert!(
        h.query_by_label("No Photo V-Carve carves the selection")
            .is_some()
    );
    assert!(
        h.query_by_label("Flip horizontal").is_none(),
        "no Arrange group"
    );
    assert_eq!(
        problems(&h),
        [
            "plaque.dcv: note: landscape.png: image_color_converted: the picture is in color; \
          it was converted to grayscale by luminance (0.299 R + 0.587 G + 0.114 B)"
        ]
    );
    h.get_by_label_contains("Warnings:").click();
    h.run();
    shoot(&mut h, &out, "picture-added", Crop::Window);
    click(&mut h, "Close the Warnings drawer");

    // Moving and resizing: X, the arrows, a drag, W, a corner handle.
    type_in(&mut h, "X", "20");
    assert_eq!(size(&h), ["20", "0", "60", "40"]);
    assert_eq!(undo_label(&h), "Move “landscape”");
    let inside = at_mm(&h, 45.0, 3.0);
    common::click_at(&mut h, inside, egui::Modifiers::NONE);
    h.key_press(egui::Key::ArrowUp);
    h.run();
    assert_eq!(size(&h), ["20", "1", "60", "40"]);
    let (from, to) = (at_mm(&h, 45.0, 3.0), at_mm(&h, 55.0, 12.0));
    drag_with(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(size(&h), ["30", "10", "60", "40"], "dragged 10 right, 9 up");
    type_in(&mut h, "W", "90");
    assert_eq!(size(&h), ["15", "0", "90", "60"], "about its centre");
    assert_eq!(undo_label(&h), "Resize “landscape”");
    let (from, to) = (at_mm(&h, 105.0, 60.0), at_mm(&h, 90.0, 50.0));
    drag_with(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(size(&h), ["30", "10", "60", "40"], "a corner, 15 mm in");

    // Locked, it stays; deleted, it is gone.
    h.get_by_role_and_label(Role::Switch, "Locked").click();
    h.run();
    assert_eq!(undo_label(&h), "Lock “landscape”");
    h.key_press(egui::Key::ArrowUp);
    h.run();
    assert!(h.query_by_label("picture “landscape” is locked").is_some());
    assert_eq!(size(&h), ["30", "10", "60", "40"]);
    h.key_press(egui::Key::L);
    h.run();
    assert_eq!(undo_label(&h), "Unlock “landscape”");

    // Add ▸ Photo V-Carve carves the selected picture. The plaque has no
    // V-bit, so the new operation has no tool yet.
    go_to(&mut h, "Operations");
    click_button(&mut h, "Add");
    h.get_by_role_and_label(Role::MenuItem, "Photo V-Carve")
        .click();
    h.run();
    settle(&mut h);
    assert_eq!(undo_label(&h), "Add “Photo V-Carve 1”");
    let picture_row = h.get_by_role_and_label(Role::ComboBox, "Picture").value();
    assert_eq!(picture_row.as_deref(), Some("landscape"));
    let no_tool = "error: operation `op6` uses tool ``, which does not exist";
    assert!(problems(&h).iter().any(|line| line == no_tool));
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "landscape").click();
    h.run();
    assert!(h.query_by_label("Carved by: Photo V-Carve 1").is_some());
    h.key_press(egui::Key::Delete);
    h.run();
    settle(&mut h);
    assert_eq!(undo_label(&h), "Delete “landscape”");
    assert!(h.state().app().project().bitmaps.is_empty());
    let no_picture = "error: operation `op6` carves bitmap `b1`, which does not exist";
    assert!(
        problems(&h).iter().any(|line| line == no_picture),
        "the Photo V-Carve that lost its picture says so"
    );
    open_operation(&mut h, "Photo V-Carve 1");
    let picture_row = h.get_by_role_and_label(Role::ComboBox, "Picture").value();
    assert_eq!(picture_row.as_deref(), Some("b1 · not in the project"));
    drop(h);

    // A project round the picture.
    let dir = dir.with_file_name("carve");
    std::fs::create_dir_all(&dir).unwrap();
    let mut h = window(&dir, None, &dialogs).unwrap();
    dialogs.answer(&picture);
    click_button(&mut h, "New from picture…");
    type_in_sheet(&mut h, "Width", "120");
    click_in_sheet(&mut h, "Create project");
    settle(&mut h);
    // It opens on Stock, with the picture and no tool or operation (as
    // a project from a drawing), and only the thickness to set.
    assert_eq!(h.state().step(), dc_app::steps::Step::Stock);
    let errors: Vec<String> = problems(&h)
        .into_iter()
        .filter(|line| line.starts_with("error"))
        .collect();
    assert_eq!(errors, ["error: stock.thickness_mm is not set (mm)"]);
    assert!(h.state().app().project().tools.is_empty());
    assert!(h.state().app().project().operations.is_empty());

    // The chapter's steps and example values: the thickness, a 60° V-bit
    // made on the Tools step, the picture selected, Add ▸ Photo V-Carve,
    // then the max depth.
    type_in(&mut h, "Thickness", "12");
    go_to(&mut h, "Tools");
    click_button(&mut h, "New tool");
    h.event(egui::Event::Text("60 degree V-bit".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Type").click();
    h.run();
    h.get_by_label("V-bit").click();
    h.run();
    settle(&mut h);
    type_in(&mut h, "Angle", "60");
    for (label, value) in [("Feed", "1000"), ("Plunge", "300"), ("RPM", "18000")] {
        type_in(&mut h, label, value);
    }
    let tool = &h.state().app().project().tools[0];
    assert_eq!(
        (tool.diameter_mm.to_string().as_str(), &tool.cutter),
        (
            "6.35",
            &dc_project::ToolKind::VBit {
                included_angle_deg: 60.0
            }
        )
    );
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "landscape").click();
    h.run();
    go_to(&mut h, "Operations");
    click_button(&mut h, "Add");
    h.get_by_role_and_label(Role::MenuItem, "Photo V-Carve")
        .click();
    h.run();
    settle(&mut h);
    let errors: Vec<String> = problems(&h)
        .into_iter()
        .filter(|line| line.starts_with("error"))
        .collect();
    assert_eq!(
        errors,
        ["error: operations[op1].max_depth_mm is not set (mm) for operation `Photo V-Carve 1`"]
    );
    open_operation(&mut h, "Photo V-Carve 1");
    for group in ["Depth", "Strategy"] {
        open_group(&mut h, group);
    }
    shoot(&mut h, &out, "photo-required", Crop::Window);
    type_in(&mut h, "Max depth", "1.5");
    settle(&mut h);
    assert!(
        problems(&h).iter().all(|line| !line.starts_with("error")),
        "nothing stops export: {:?}",
        problems(&h)
    );
    assert!(
        h.query_all_by_label("Photo V-Carve 1 · 63 grooves 1.732 mm wide, to 1.500 mm")
            .next()
            .is_some(),
        "the status bar's message is the carve's summary"
    );
    shoot(&mut h, &out, "photo-editor", Crop::Window);

    // By depth: the grooves shade with their depth, and the legend's
    // deepest value is this picture's darkest grey, not the max depth.
    click(&mut h, "Close the Inspector");
    click(&mut h, "By depth");
    assert!(painted(&h, "1.27"), "the legend's deepest value");
    shoot(&mut h, &out, "photo-by-depth", Crop::Window);

    // Hatch adds the second set of grooves.
    click(&mut h, "By operation");
    open_operation(&mut h, "Photo V-Carve 1");
    h.get_by_role_and_label(Role::RadioButton, "Hatch").click();
    h.run();
    settle(&mut h);
    assert_eq!(undo_label(&h), "Set strategy of “Photo V-Carve 1”");
    assert!(
        painted(&h, "Est. 11 min") && !painted(&h, "Est. 5 min 46 s"),
        "Hatch about doubles the estimate of 5 min 46 s"
    );
    assert!(
        problems(&h).iter().any(|line| line.contains("138 grooves")),
        "Hatch cuts a second set of grooves: {:?}",
        problems(&h)
    );
    h.get_by_role_and_label(Role::CheckBox, "Invert").click();
    h.run();
    assert_eq!(undo_label(&h), "Set invert of “Photo V-Carve 1”");
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// Whether the field named `label` is empty and says *Required*.
fn required(h: &H, label: &str) -> bool {
    h.query_all_by_role_and_label(Role::TextInput, label)
        .any(|n| n.accesskit_node().placeholder() == Some("Required"))
}

/// The right-hand of the open sheet's dropdowns named `label`: the
/// editing pane's, where the list's filter shares the name.
fn click_pane_dropdown(h: &mut H, label: &str) {
    h.get_by_role(Role::Dialog)
        .query_all_by_role_and_label(Role::ComboBox, label)
        .max_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
        .unwrap_or_else(|| panic!("no {label} dropdown"))
        .click();
    h.run();
}

/// The library's type filter: the left-hand of the sheet's two Type
/// dropdowns. Sets it to `kind`.
fn filter_library(h: &mut H, kind: &str) {
    h.get_by_role(Role::Dialog)
        .query_all_by_role_and_label(Role::ComboBox, "Type")
        .min_by(|a, b| a.rect().min.x.total_cmp(&b.rect().min.x))
        .expect("the type filter")
        .click();
    h.run();
    h.query_all_by_label(kind)
        .max_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y))
        .unwrap_or_else(|| panic!("the filter offers {kind}"))
        .click();
    h.run();
}

/// The names of the library rows the open sheet lists, top to bottom.
fn library_rows(h: &H) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = h
        .get_by_role(Role::Dialog)
        .query_all_by_role(Role::ListItem)
        .map(|n| {
            (
                n.rect().min.y,
                n.accesskit_node().label().unwrap_or_default(),
            )
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, name)| name).collect()
}

/// The chapters "Tool library" (`docs/book/src/user-guide/tool-library.md`,
/// "In the app") and "Tapered ball nose" (`tapered-ball-nose.md`, "In the
/// app"), on the plaque with an empty library: a tool made on the Tools
/// step, turned into a V-bit and saved to the library; the Fusion sample
/// imported through the review; a tapered ball nose made in the library,
/// found with the type filter, and added to the project; and a tapered
/// ball nose made on the Tools step, with nothing measured yet.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn tools_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-tools", &dialogs) else {
        return;
    };
    let tapered = "0.762 mm tip tapered ball nose";

    // New tool: an end mill named for its place, its name ready to type
    // over, its rates required.
    go_to(&mut h, "Tools");
    click_button(&mut h, "New tool");
    assert_eq!(undo_label(&h), "New tool “tool3”");
    assert_eq!(field(&h, "Diameter"), "6.35");
    assert_eq!(field(&h, "Flutes"), "2");
    for rate in ["Feed", "Plunge", "RPM"] {
        assert!(required(&h, rate), "{rate} is required");
    }
    h.event(egui::Event::Text("60 degree V-bit".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(undo_label(&h), "Edit tool “60 degree V-bit”");

    // Type ▸ V-bit waits for its angle.
    h.get_by_role_and_label(Role::ComboBox, "Type").click();
    h.run();
    for kind in [
        "End mill",
        "Ball nose",
        "V-bit",
        "Engraver",
        "Drill",
        "Tapered ball nose",
    ] {
        assert!(
            h.query_all_by_label(kind).next().is_some(),
            "Type offers {kind}"
        );
    }
    h.get_by_label("V-bit").click();
    h.run();
    settle(&mut h);
    // The Angle field asks: no line under it, its glyph and the help
    // line at the Inspector's foot say what to type.
    let asks = "error: Type the included angle to make this tool a V-bit";
    assert!(h.query_by_label(asks).is_some());
    assert!(
        h.query_by_label("Type the included angle to make this tool a V-bit")
            .is_none(),
        "no line under the field"
    );
    assert_eq!(
        h.state().app().project().tools[2].cutter,
        dc_project::ToolKind::EndMill,
        "still an end mill until the angle is typed"
    );
    shoot(&mut h, &out, "tools-editor", Crop::Window);
    type_in(&mut h, "Angle", "60");
    for (label, value) in [("Feed", "1000"), ("Plunge", "300"), ("RPM", "18000")] {
        type_in(&mut h, label, value);
    }
    let made = h.state().app().project().tools[2].clone();
    assert_eq!(
        made.cutter,
        dc_project::ToolKind::VBit {
            included_angle_deg: 60.0
        }
    );
    assert!(made.unset_values().is_empty(), "nothing left to set");

    // Save to library, twice.
    click_button(&mut h, "Save to library");
    assert_eq!(
        h.state().message(),
        Some("Saved “60 degree V-bit” to the library as lt1")
    );
    click_button(&mut h, "Save to library");
    assert_eq!(
        h.state().message(),
        Some("“60 degree V-bit” is already in the library as lt1")
    );

    // A tool an operation uses cannot be deleted; Duplicate copies it.
    h.get_by_role_and_label(Role::ListItem, "1/4 end mill")
        .click();
    h.run();
    assert!(
        h.get_by_role_and_label(Role::Button, "Delete")
            .accesskit_node()
            .is_disabled()
    );
    click_button(&mut h, "Duplicate");
    assert_eq!(undo_label(&h), "Add tool “1/4 end mill (2)”");
    undo(&mut h);

    // The library: Import… shows the review before anything is written.
    click_button(&mut h, "Tool Library…");
    assert_eq!(library_rows(&h), ["60 degree V-bit"]);
    dialogs.answer(&common::fixture("fusion/sample.tools"));
    h.get_by_role(Role::Dialog)
        .query_all_by_label("Import…")
        .next()
        .expect("Import…")
        .click();
    h.run();
    for count in [
        "13 New",
        "0 Already in your library",
        "0 Changed",
        "10 Skipped",
    ] {
        assert!(
            h.get_by_role(Role::Dialog).query_by_label(count).is_some(),
            "the review counts {count}"
        );
    }
    shoot(&mut h, &out, "library-import-review", Crop::Sheet);
    click(&mut h, "Import 13 tools");
    assert!(
        h.query_by_label("Imported 13 tools from sample.tools. 10 skipped.")
            .is_some()
    );
    assert_eq!(library_rows(&h).len(), 14);

    // A tapered ball nose made in the library: the type is taken at
    // once, and its three values are required until typed.
    h.get_by_role(Role::Dialog)
        .query_all_by_role_and_label(Role::Button, "New tool")
        .next()
        .expect("New tool")
        .click();
    h.run();
    click_pane_dropdown(&mut h, "Type");
    h.get_by_label("Tapered ball nose").click();
    h.run();
    for value in ["Tip diameter", "Taper per side", "Flute length"] {
        assert!(required(&h, value), "{value} is required");
    }
    for (label, value) in [
        ("Name", tapered),
        ("Tip diameter", "0.762"),
        ("Taper per side", "6.7"),
        ("Flute length", "19.05"),
        ("Feed", "1524"),
        ("Plunge", "635"),
        ("RPM", "19000"),
        ("Stepover", "10"),
    ] {
        type_in_sheet(&mut h, label, value);
    }

    // The type filter, and the search, which reads a tip as a diameter.
    filter_library(&mut h, "V-bit");
    assert_eq!(
        library_rows(&h),
        ["60 degree V-bit", "12 mm 90-Degree Chamfer Mill"]
    );
    filter_library(&mut h, "Tapered ball nose");
    assert_eq!(library_rows(&h), [tapered]);
    filter_library(&mut h, "All types");
    let search = h
        .get_by_role(Role::Dialog)
        .query_all_by_role(Role::TextInput)
        .find(|n| {
            n.accesskit_node().placeholder() == Some("Search name, vendor, product, diameter")
        })
        .expect("the search field")
        .rect()
        .center();
    common::click_at(&mut h, search, egui::Modifiers::NONE);
    h.event(egui::Event::Text("0.762".to_owned()));
    h.run();
    assert_eq!(library_rows(&h), [tapered], "the search reads the tip");
    click(&mut h, "Clear the search");
    assert_eq!(library_rows(&h).len(), 15);

    // The sheet's own units: inches show the 6.35 mm cutter as 0.25.
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::RadioButton, "in")
        .click();
    h.run();
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::TextInput, "Diameter")
        .scroll_to_me();
    h.run();
    let diameter = h
        .get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::TextInput, "Diameter")
        .value();
    assert_eq!(diameter.as_deref(), Some("0.25"));
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::RadioButton, "mm")
        .click();
    h.run();

    // The picture: the tapered ball nose's row and the top of its pane.
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::ListItem, tapered)
        .scroll_to_me();
    h.run();
    h.get_by_role(Role::Dialog)
        .get_by_role_and_label(Role::TextInput, "Name")
        .scroll_to_me();
    h.run();
    settle(&mut h);
    shoot(&mut h, &out, "library-sheet", Crop::Sheet);

    // Tick it and add it: the sheet closes and the project has a copy.
    tick(&mut h, tapered);
    click_in_sheet(&mut h, "Add 1 tool to project");
    settle(&mut h);
    assert!(h.query_by_role(Role::Dialog).is_none(), "the sheet closed");
    assert_eq!(h.state().message(), Some("Added 1 tool from the library"));
    assert_eq!(undo_label(&h), format!("Add tool “{tapered}”"));
    assert!(
        painted(&h, "6.35 mm · tip 0.762 mm · 6.7°/side"),
        "its row names the tip and the angle per side"
    );

    // A tapered ball nose made on the Tools step, nothing measured yet.
    click_button(&mut h, "New tool");
    h.key_press(egui::Key::Enter);
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Type").click();
    h.run();
    h.get_by_label("Tapered ball nose").click();
    h.run();
    settle(&mut h);
    assert_eq!(undo_label(&h), "Edit tool “tool5”");
    for value in [
        "Tip diameter",
        "Taper per side",
        "Flute length",
        "Feed",
        "Plunge",
        "RPM",
    ] {
        assert!(required(&h, value), "{value} is required");
    }
    shoot(&mut h, &out, "tools-tapered-unset", Crop::Window);
    type_in(&mut h, "Tip diameter", "0.762");
    assert!(!required(&h, "Tip diameter"));
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The chapter "Tapered ball nose", "In the app": the tapered ball nose
/// test part (`tests/fixtures/dc-tbn.dcv`, the part of the quick start
/// "Carving and inlaying with a tapered ball nose") with its Inlay in the
/// editor. Under the Tool row is the bit's cutting height, and under
/// Depth the engagement against it and the seat line.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn tapered_ball_nose_screenshots() {
    let out = out_dir("user-guide");
    let dir = std::env::temp_dir().join("dreamcarve-book-tbn");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let part = common::copy_fixture("dc-tbn.dcv", &dir);
    let dialogs = QueuedDialogs::default();
    let Some(mut h) = window(&dir, Some(part), &dialogs) else {
        return;
    };
    open_operation(&mut h, "DC inlay");
    open_group(&mut h, "Depth");
    settle(&mut h);
    assert!(
        h.query_by_label("one bit for both boards · cutting height 19.05 mm")
            .is_some()
    );
    assert!(
        h.query_by_label_contains("of the tapered ball nose's 19.05 mm cutting height")
            .is_some()
    );
    assert!(
        h.query_by_label_contains(
            "seat: moves 0.55 mm per 0.5° of taper, 0.76 mm per 0.05 mm of tip radius"
        )
        .is_some()
    );
    shoot(&mut h, &out, "tapered-inlay", Crop::Window);

    // A V-Carve's Tool row offers the project's tapered ball noses.
    open_operation(&mut h, "DC carve");
    h.get_by_role_and_label(Role::ComboBox, "Tool").click();
    h.run();
    for tool in [
        "2.286 mm tip tapered ball nose (T1)",
        "0.762 mm tip tapered ball nose (T2)",
    ] {
        assert!(
            h.query_all_by_role_and_label(Role::Button, tool)
                .next()
                .is_some(),
            "the picker offers {tool}"
        );
    }
    drop(h);
    std::fs::remove_dir_all(&dir).ok();
}

/// The names of the project's operations, in cut order.
fn operation_names(h: &H) -> Vec<String> {
    let project = h.state().app().project();
    project
        .operations
        .iter()
        .map(|op| op.name().to_owned())
        .collect()
}

/// The names of the shapes operation `name` cuts, in order.
fn targets_of(h: &H, name: &str) -> Vec<String> {
    let project = h.state().app().project();
    let op = project
        .operations
        .iter()
        .find(|op| op.name() == name)
        .unwrap_or_else(|| panic!("no operation {name}"));
    op.targets()
        .iter()
        .map(|id| {
            let instance = project.instances.iter().find(|i| i.id == *id);
            instance.map_or_else(|| id.as_str().to_owned(), |i| i.name.clone())
        })
        .collect()
}

/// The rows of the open menu: each one's label and whether it is off.
fn menu_rows(h: &H) -> Vec<(String, bool)> {
    h.query_all_by_role(Role::MenuItem)
        .map(|n| {
            let node = n.accesskit_node();
            (node.label().unwrap_or_default(), node.is_disabled())
        })
        .collect()
}

/// What the empty field named `label` shows in grey.
fn placeholder(h: &H, label: &str) -> String {
    h.get_by_role_and_label(Role::TextInput, label)
        .accesskit_node()
        .placeholder()
        .unwrap_or_default()
        .to_owned()
}

/// The chapter "Operations in the app"
/// (`docs/book/src/user-guide/operations.md`), on the plaque: the list
/// and its row controls, the Add menu, the editor's header, Setup and
/// groups, the three ways of changing an operation's targets, the tool
/// picker, and a value the tool gives.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn operations_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-operations", &dialogs) else {
        return;
    };
    let plaque = [
        "Screw holes",
        "Border and squiggle",
        "Panel",
        "Square recess",
        "Cut out",
    ];
    open_operation(&mut h, "Cut out");
    settle(&mut h);
    assert_eq!(operation_names(&h), plaque);
    shoot(&mut h, &out, "operations-step", Crop::Window);

    // The header's name is a field once clicked.
    click_button(&mut h, "Cut out");
    h.get_by_role_and_label(Role::TextInput, "Rename Cut out")
        .type_text("Outline");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(undo_label(&h), "Rename “Cut out”");
    assert_eq!(operation_names(&h)[4], "Outline");
    undo(&mut h);

    // The checkbox turns an operation off, and its time leaves the
    // estimate; the eye only hides its toolpath.
    h.get_by_role_and_label(Role::CheckBox, "Enable Panel")
        .click();
    h.run();
    settle(&mut h);
    assert_eq!(undo_label(&h), "Disable “Panel”");
    assert!(!painted(&h, "Est. 3 min 39 s"), "the estimate is shorter");
    assert_eq!(
        problems(&h),
        ["warning: operation_disabled: operation `op3` is disabled and will not be exported"]
    );

    // Text that is no length is refused: the field keeps its value and
    // says why, and the project is untouched.
    type_in(&mut h, "Depth", "deep");
    assert_eq!(undo_label(&h), "Disable “Panel”", "no step was made");
    assert_eq!(field(&h, "Depth"), "12");
    assert!(
        h.query_by_label_contains("`deep` is not a length")
            .is_some()
    );
    h.get_by_role_and_label(Role::TextInput, "Depth").focus();
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    h.get_by_role_and_label(Role::CheckBox, "Enable Panel")
        .click();
    h.run();
    settle(&mut h);
    assert_eq!(undo_label(&h), "Enable “Panel”");
    assert!(painted(&h, "Est. 3 min 39 s"));
    let steps = undo_label(&h);
    click(&mut h, "Hide the toolpath of Panel");
    assert_eq!(undo_label(&h), steps, "hiding a toolpath is no undo step");
    assert!(painted(&h, "Est. 3 min 39 s"), "and changes no program");
    click(&mut h, "Show the toolpath of Panel");

    // Dragging a row by its grip changes the cut order.
    let grips: Vec<egui::Pos2> = h
        .query_all_by_label("Drag to reorder")
        .map(|n| n.rect().center())
        .collect();
    assert_eq!(grips.len(), 5, "a grip on each row");
    common::drag(
        &mut h,
        grips[4],
        grips[0] - egui::vec2(0.0, 12.0),
        egui::PointerButton::Primary,
    );
    assert_eq!(
        operation_names(&h),
        [
            "Cut out",
            "Screw holes",
            "Border and squiggle",
            "Panel",
            "Square recess"
        ]
    );
    assert_eq!(undo_label(&h), "Reorder operations");
    undo(&mut h);

    // Duplicate and Delete act on the selected operation.
    click_button(&mut h, "Duplicate");
    assert_eq!(undo_label(&h), "Duplicate “Cut out”");
    assert_eq!(operation_names(&h)[5], "Cut out (2)");
    click_button(&mut h, "Delete");
    assert_eq!(undo_label(&h), "Delete “Cut out (2)”");
    undo(&mut h);
    undo(&mut h);
    assert_eq!(operation_names(&h), plaque);

    // Add, with an open path selected: the kinds it can take, then the
    // rest, each with its reason.
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "squiggle").click();
    h.run();
    go_to(&mut h, "Operations");
    settle(&mut h);
    click_button(&mut h, "Add");
    assert_eq!(
        menu_rows(&h),
        [
            ("Profile", false),
            ("Engrave", false),
            ("Pocket", true),
            ("Drill", true),
            ("Bore", true),
            ("V-Carve", true),
            ("Inlay", true),
            ("Photo V-Carve", true),
        ]
        .map(|(kind, off)| (kind.to_owned(), off))
    );
    for reason in [
        "An open path cannot take a Pocket",
        "A Drill needs circles",
        "A Photo V-Carve needs a picture",
    ] {
        assert!(painted(&h, reason), "the menu says: {reason}");
    }
    shoot(&mut h, &out, "operations-add-menu", Crop::Window);
    h.get_by_role_and_label(Role::MenuItem, "Engrave").click();
    h.run();
    settle(&mut h);
    assert_eq!(undo_label(&h), "Add “Engrave 1”");
    assert_eq!(targets_of(&h, "Engrave 1"), ["squiggle"]);
    assert!(required(&h, "Depth"), "a new operation's depth is required");
    assert_eq!(
        problems(&h),
        ["error: operations[op6].depth_mm is not set (mm) for operation `Engrave 1`"]
    );
    undo(&mut h);
    h.key_press(egui::Key::Escape);
    h.run();
    click_button(&mut h, "Add");
    assert!(
        menu_rows(&h).iter().all(|(_, off)| *off),
        "with nothing selected every kind is off"
    );
    assert!(painted(&h, "Select shapes to add an operation"));
    h.key_press(egui::Key::Escape);
    h.run();

    // Edit targets: click a shape to add it, Enter to finish.
    open_operation(&mut h, "Panel");
    assert_eq!(targets_of(&h, "Panel"), ["pocket", "island"]);
    click(&mut h, "Edit targets");
    let on_the_square = at_mm(&h, 85.0, 20.0);
    common::click_at(&mut h, on_the_square, egui::Modifiers::NONE);
    shoot(&mut h, &out, "operations-targets", Crop::Window);
    assert_eq!(
        targets_of(&h, "Panel"),
        ["pocket", "island"],
        "nothing is written until Done"
    );
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(targets_of(&h, "Panel"), ["pocket", "island", "square"]);
    assert_eq!(undo_label(&h), "Set targets of “Panel”");
    undo(&mut h);
    click(&mut h, "Edit targets");
    common::click_at(&mut h, on_the_square, egui::Modifiers::NONE);
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(targets_of(&h, "Panel"), ["pocket", "island"], "Cancel");

    // The Targets row's menu takes the selection.
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "square").click();
    h.run();
    go_to(&mut h, "Operations");
    click(&mut h, "Target actions");
    click(&mut h, "Add selection");
    assert_eq!(targets_of(&h, "Panel"), ["pocket", "island", "square"]);
    click(&mut h, "Target actions");
    click(&mut h, "Use selection");
    assert_eq!(targets_of(&h, "Panel"), ["square"]);
    undo(&mut h);
    undo(&mut h);

    // A shape's row on the Design step offers the selected operation.
    go_to(&mut h, "Design");
    h.get_by_role_and_label(Role::TreeItem, "square")
        .click_secondary();
    h.run();
    click(&mut h, "Add to “Panel”");
    assert_eq!(targets_of(&h, "Panel"), ["pocket", "island", "square"]);
    h.get_by_role_and_label(Role::TreeItem, "square")
        .click_secondary();
    h.run();
    click(&mut h, "Remove from “Panel”");
    assert_eq!(targets_of(&h, "Panel"), ["pocket", "island"]);
    h.key_press(egui::Key::Escape);
    h.run();

    // The Tool row lists the project's tools that fit the kind.
    open_operation(&mut h, "Panel");
    h.get_by_role_and_label(Role::ComboBox, "Tool").click();
    h.run();
    for row in [
        "1/4 end mill (T1)",
        "1/8 end mill (T2)",
        "Add from library…",
    ] {
        assert!(
            h.query_all_by_role_and_label(Role::Button, row)
                .next()
                .is_some(),
            "the picker has {row}"
        );
    }
    h.get_by_role_and_label(Role::Button, "1/8 end mill (T2)")
        .click();
    h.run();
    assert_eq!(undo_label(&h), "Set tool of “Panel”");
    undo(&mut h);

    // A value the tool gives: empty, the field shows the tool's; typed,
    // the operation's own, with a button to go back.
    open_group(&mut h, "Depth");
    assert_eq!(placeholder(&h, "Step-down"), "tool's: 4 mm");
    assert!(h.query_by_label("Use the tool's value").is_none());
    type_in(&mut h, "Step-down", "2");
    assert_eq!(undo_label(&h), "Set step down of “Panel”");
    click(&mut h, "Use the tool's value");
    assert_eq!(placeholder(&h, "Step-down"), "tool's: 4 mm");

    // A problem located at a field.
    type_in(&mut h, "Step-down", "8");
    settle(&mut h);
    let warning = "operation `Panel` (`op3`) cuts 8 mm per pass, deeper than the 6.35 mm \
                   diameter of tool `1/4 end mill`; passes that deep can break the bit, so use \
                   a step-down of at most 6.35 mm";
    assert_eq!(
        problems(&h),
        [format!("warning: step_down_above_diameter: {warning}")]
    );
    // The warning marks its field, and its words are the glyph's
    // tooltip; no line under the field carries them.
    assert!(
        h.query_by_label(warning).is_none(),
        "no line under the field"
    );
    assert!(
        h.query_by_label(&format!("warning: step_down_above_diameter: {warning}"))
            .is_some(),
        "the warning's glyph is in its field"
    );
    shoot_problem(
        &mut h,
        &out,
        "operations-field-warning",
        Crop::ViewportAndInspector,
        "step_down_above_diameter",
    );
    undo(&mut h);

    // A value out of range is kept, and is an error at its field.
    open_group(&mut h, "Entry and leads");
    type_in(&mut h, "Helix angle", "60");
    settle(&mut h);
    let error = "operations[op3].entry.helix.angle_deg is 60, expected an angle greater than \
                 0 and at most 45 degrees";
    assert_eq!(problems(&h), [format!("error: {error}")]);
    // That is `check`'s line. The window calls the field by its label.
    let shown = "Helix angle of operation `Panel` (`op3`) is 60, expected an angle greater \
                 than 0 and at most 45 degrees";
    assert!(h.query_by_label(shown).is_none(), "no line under the field");
    assert!(
        h.query_by_label(&format!("error: {shown}")).is_some(),
        "the error's glyph is in its field"
    );
    undo(&mut h);
    settle(&mut h);
    assert!(problems(&h).is_empty());
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// One picture of operation `name`'s editor, with `groups` open: the
/// Viewport and the Inspector, as `<picture>.png`. Every row in `rows`
/// must be in the editor and in view, so the chapter's table of field
/// names is the picture's.
fn editor_picture(
    h: &mut H,
    out: &Path,
    name: &str,
    groups: &[&str],
    rows: &[&str],
    picture: &str,
) {
    open_operation(h, name);
    for group in groups {
        open_group(h, group);
    }
    settle(h);
    let inspector = h.state().layout().inspector.expect("the Inspector shows");
    for row in rows {
        let shown = h
            .query_all_by_label(row)
            .any(|n| inspector.contains_rect(n.rect()) && n.rect().is_positive());
        assert!(shown, "{picture}: the row {row} is in view in the editor");
    }
    shoot(h, out, picture, Crop::ViewportAndInspector);
}

/// The operation chapters' "In the app" parts (`profile.md`, `pocket.md`,
/// `drill.md`, `bore.md`, `engrave.md`, `v-carve.md`, `inlay.md`): one
/// picture of each kind's editor, on the parts the app quick start
/// builds, with the groups open that the window has room for.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn operation_editor_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-editors", &dialogs) else {
        return;
    };
    editor_picture(
        &mut h,
        &out,
        "Cut out",
        &["Depth"],
        &[
            "Targets",
            "Tool",
            "Side",
            "Depth",
            "Tab request",
            "Placement",
            "Count",
            "Step-down",
            "Depth passes",
            "Through-cut allowance",
            "Strategy",
            "Entry and leads",
            "Corners and tabs",
            "Order",
        ],
        "op-profile",
    );
    editor_picture(
        &mut h,
        &out,
        "Panel",
        &["Strategy"],
        &[
            "Targets",
            "Tool",
            "Depth",
            "Strategy",
            "Raster angle",
            "Direction",
            "Wall pass",
            "Stepover",
            "Rest of",
            "Entry and leads",
            "Corners and tabs",
            "Order",
            "Heights",
        ],
        "op-pocket",
    );
    editor_picture(
        &mut h,
        &out,
        "Screw holes",
        &["Depth", "Strategy", "Heights"],
        &[
            "Targets",
            "Tool",
            "Depth",
            "Pitch",
            "Stock to leave",
            "Through-cut allowance",
            "Direction",
            "Safe Z",
        ],
        "op-bore",
    );
    editor_picture(
        &mut h,
        &out,
        "Border and squiggle",
        &["Depth", "Strategy", "Order", "Heights"],
        &[
            "Targets",
            "Tool",
            "Depth",
            "Step-down",
            "Depth passes",
            "Through-cut allowance",
            "Alternate direction",
            "Machining order",
            "Safe Z",
        ],
        "op-engrave",
    );
    drop(h);

    let text = app_steps::chapter();
    let sign = built(&text, "sign", "sign", &dir);
    let mut h = window(&dir, Some(sign), &dialogs).unwrap();
    editor_picture(
        &mut h,
        &out,
        "Hanging holes",
        &["Depth", "Strategy", "Heights"],
        &[
            "Targets",
            "Tool",
            "Cycle",
            "Depth",
            "Retract height",
            "Through-cut allowance",
            "Dwell",
            "Allow tool wider than hole",
            "Safe Z",
        ],
        "op-drill",
    );
    editor_picture(
        &mut h,
        &out,
        "Lettering",
        &["Strategy"],
        &[
            "Targets",
            "Tool",
            "Flat depth",
            "Clearing passes",
            "Add pass",
            "Depth",
            "Strategy",
            "Floor stepover",
            "Order",
            "Heights",
        ],
        "op-v-carve",
    );
    assert!(
        painted(&h, "Lettering · deepest cut 1.658 mm, no flat depth"),
        "the status bar's message is the selected carve's summary"
    );
    drop(h);

    let inlay = built(&text, "inlay", "dc", &dir);
    let mut h = window(&dir, Some(inlay), &dialogs).unwrap();
    editor_picture(
        &mut h,
        &out,
        "DC",
        &["Male board"],
        &[
            "Targets",
            "Tool",
            "Inlay depth",
            "Glue gap",
            "Plug depth",
            "Depth",
            "Board thickness",
            "Board width",
            "Board height",
            "Strategy",
            "Cut-out",
            "Order",
            "Heights",
        ],
        "op-inlay",
    );
    drop(h);

    // An Inlay with a drawn boundary, which the editor has no row for:
    // editing another of its values leaves the boundary as the file had
    // it.
    let drawn = common::copy_fixture("dc-boundary.dcv", &dir);
    let mut h = window(&dir, Some(drawn), &dialogs).unwrap();
    open_operation(&mut h, "DC");
    assert!(
        h.query_by_label("Boundary").is_none(),
        "no row for the boundary"
    );
    type_in(&mut h, "Glue gap", "0.8");
    let dc_project::Operation::Inlay(inlay) = &h.state().app().project().operations[0] else {
        panic!("the fixture's Inlay");
    };
    assert_eq!(inlay.glue_gap_mm, Some(0.8));
    assert_eq!(inlay.boundary, [dc_project::InstanceId::new("i3")]);
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The project's placed tabs: each one's id and where it is on the
/// stock, mm.
fn placed_tabs(h: &H) -> Vec<(String, dc_geometry::Point)> {
    let tabs = h.state().app().scene().tabs();
    tabs.iter()
        .map(|tab| (tab.id.as_str().to_owned(), tab.at_mm))
        .collect()
}

/// The labels of the Design step's tab rows, top to bottom.
fn tab_rows(h: &H) -> Vec<String> {
    h.query_all_by_role(Role::TreeItem)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .filter(|label| label.starts_with("tab"))
        .collect()
}

/// The chapter "Tabs" (`docs/book/src/user-guide/tabs.md`, "In the
/// app"), on the plaque: *Place tabs* on the Cut out's request, a tab
/// selected from its mark and from its row, its Properties, a drag along
/// the outline, Delete, several tabs edited at once, and the Tab tool on
/// two outlines, one of which no Profile cuts.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn tabs_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-tabs", &dialogs) else {
        return;
    };

    // Place tabs: the request of four becomes four placed tabs, the
    // request's switch goes off, and the cut is the same cut.
    open_operation(&mut h, "Cut out");
    settle(&mut h);
    assert!(h.state().app().project().tabs.is_empty());
    click_button(&mut h, "Place tabs");
    settle(&mut h);
    assert_eq!(undo_label(&h), "Place 4 tabs");
    let dc_project::Operation::Profile(cut_out) = &h.state().app().project().operations[4] else {
        panic!("the Cut out is a Profile");
    };
    assert!(
        cut_out.tabs.is_none(),
        "the request is placed, so it is gone"
    );
    assert!(
        h.get_by_role_and_label(Role::Button, "Place tabs")
            .accesskit_node()
            .is_disabled()
    );
    assert!(painted(&h, "Est. 3 min 39 s"), "the same program");
    let tabs = placed_tabs(&h);
    assert_eq!(tabs.len(), 4);

    // On the Design step they are listed under Tabs, by their outline.
    go_to(&mut h, "Design");
    assert!(h.query_by_label_contains("outline · 4 tabs").is_some());
    assert_eq!(
        tab_rows(&h),
        [
            "tab1  (82.85, 113.17)",
            "tab2  (163.18, 62.15)",
            "tab3  (87.15, 6.83)",
            "tab4  (6.83, 57.85)"
        ]
    );

    // A click on a tab's mark selects the tab, not the shape under it.
    let (id, at) = tabs[0].clone();
    let mark = common::on_screen(&h, at);
    common::click_at(&mut h, mark, egui::Modifiers::NONE);
    assert!(h.query_by_label(&format!("Properties · {id}")).is_some());
    assert_eq!(
        ["Width", "Height", "Position"].map(|label| field(&h, label)),
        ["8", "3", "82.85, 113.17"]
    );
    assert!(
        h.get_by_role_and_label(Role::TextInput, "Position")
            .accesskit_node()
            .is_disabled(),
        "the position is read, not typed"
    );
    assert!(h.query_by_label("Crossed by: Cut out.").is_some());
    shoot(&mut h, &out, "tabs-selected", Crop::Window);

    // Its size and shape.
    type_in(&mut h, "Width", "6");
    assert_eq!(undo_label(&h), "Edit tab");
    h.get_by_role_and_label(Role::RadioButton, "Smooth").click();
    h.run();
    assert_eq!(undo_label(&h), "Edit tab");
    settle(&mut h);

    // Dragged along its outline, it stays on the outline.
    let from = common::on_screen(&h, at);
    let to = common::on_screen(&h, dc_geometry::Point::new(at.x + 20.0, at.y + 3.0));
    drag_with(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(undo_label(&h), "Move tab");
    assert_eq!(tab_rows(&h)[0], "tab1  (102.85, 110)");

    // Delete, from the key and from the button.
    h.key_press(egui::Key::Delete);
    h.run();
    assert_eq!(undo_label(&h), "Delete tab");
    assert_eq!(h.state().app().project().tabs.len(), 3);
    undo(&mut h);
    h.get_by_role_and_label(Role::TreeItem, "tab1  (102.85, 110)")
        .click();
    h.run();
    click_button(&mut h, "Delete");
    assert_eq!(h.state().app().project().tabs.len(), 3);
    undo(&mut h);

    // Several at once, from their rows.
    h.get_by_role_and_label(Role::TreeItem, "tab2  (163.18, 62.15)")
        .click();
    h.run();
    h.get_by_role_and_label(Role::TreeItem, "tab4  (6.83, 57.85)")
        .click_modifiers(egui::Modifiers::SHIFT);
    h.run();
    assert!(h.query_by_label("Properties · 2 tabs").is_some());
    type_in(&mut h, "Height", "4");
    assert_eq!(undo_label(&h), "Edit 2 tabs");
    h.key_press(egui::Key::Escape);
    h.run();
    settle(&mut h);

    // The Tab tool: each click on an outline adds a tab there, until
    // Escape. The square is pocketed, not profiled, so a tab on it is
    // crossed by no cut.
    h.key_press(egui::Key::T);
    h.run();
    let on_the_outline = at_mm(&h, 10.0, 40.0);
    common::click_at(&mut h, on_the_outline, egui::Modifiers::NONE);
    assert_eq!(undo_label(&h), "Add tab");
    let on_the_square = at_mm(&h, 70.0, 33.0);
    common::click_at(&mut h, on_the_square, egui::Modifiers::NONE);
    assert_eq!(h.state().app().project().tabs.len(), 6);
    for tab in &h.state().app().project().tabs[4..] {
        assert_eq!(
            (
                tab.width_mm.to_string().as_str(),
                tab.height_mm.to_string().as_str(),
                tab.shape
            ),
            ("8", "4", dc_project::TabShape::Rect),
            "a new tab has the size and shape last given to a tab"
        );
    }
    settle(&mut h);
    assert!(h.query_by_label("Properties · tab6").is_some());
    assert!(
        h.query_by_label_contains("No enabled Profile crosses it")
            .is_some()
    );
    assert_eq!(
        problems(&h),
        [
            "warning: tab_not_crossed: tab `tab6` on `square` (instance `i4`, profile 0) is \
          crossed by no enabled Profile operation, so it holds nothing; cut that outline \
          with a Profile, or remove the tab (`dreamcarve tabs clear <dcv> --tab tab6`)"
        ]
    );
    shoot(&mut h, &out, "tabs-tool", Crop::Window);

    // Escape ends the tool: the next click selects, and adds nothing.
    h.key_press(egui::Key::Escape);
    h.run();
    common::click_at(&mut h, on_the_outline, egui::Modifiers::NONE);
    assert_eq!(h.state().app().project().tabs.len(), 6);
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// Clicks the Warnings drawer's row named `line` (`Row::name`): the one of that name
/// that is not in the step panel.
fn click_drawer_row(h: &mut H, line: &str) {
    let panel = h.state().layout().step_panel;
    h.query_all_by_label(line)
        .find(|node| panel.is_none_or(|panel| !panel.contains_rect(node.rect())))
        .unwrap_or_else(|| panic!("no drawer row `{line}`"))
        .click();
    h.run();
}

/// The drawer's row whose line of `check` contains `needle`.
fn drawer_row(h: &H, needle: &str) -> dc_app::warnings::Row {
    dc_app::warnings::panel(h.state().app())
        .into_iter()
        .flat_map(|group| group.rows)
        .find(|row| row.line.contains(needle))
        .unwrap_or_else(|| panic!("no finding about `{needle}`"))
}

/// The chapter "Warnings" (`docs/book/src/user-guide/warnings.md`, "In
/// the app"), on the plaque given one finding of each kind through the
/// window: a feed deleted (an error), a plunge rate above its feed (a
/// warning) and a tool nothing uses (a hint). The status bar's counts,
/// the rail's marks, the drawer, a row clicked to go to its field, and
/// *Copy*.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn warnings_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-warnings", &dialogs) else {
        return;
    };
    assert!(problems(&h).is_empty());
    assert!(painted(&h, "No problems"));

    // An error: the 1/8 end mill's feed deleted. A warning: the 1/4 end
    // mill plunging faster than it cuts. A hint: a tool nothing uses.
    go_to(&mut h, "Tools");
    h.get_by_role_and_label(Role::ListItem, "1/8 end mill")
        .click();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Feed").focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    h.key_press(egui::Key::Backspace);
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(required(&h, "Feed"), "the feed is unset again");
    h.get_by_role_and_label(Role::ListItem, "1/4 end mill")
        .click();
    h.run();
    type_in(&mut h, "Plunge", "5000");
    click_button(&mut h, "New tool");
    h.key_press(egui::Key::Enter);
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    settle(&mut h);
    assert_eq!(
        problems(&h),
        [
            "error: tools[t2].feed_mm_min is not set (mm/min) for tool `1/8 end mill`",
            "warning: plunge_above_feed: tool `1/4 end mill` (`t1`) plunges at 5000 mm/min, \
             faster than it cuts (1500 mm/min); a plunge rate is usually well below the feed \
             rate, so check the two are not swapped",
            "warning: unused_tool: tool `t3` (`tool3`) is defined but not used by any enabled \
             operation",
        ]
    );

    // The status bar counts each kind, and the rail marks the steps that
    // hold an error: Tools, and Export, which it blocks.
    for count in ["1 error", "1 warning", "1 hint"] {
        assert!(painted(&h, count), "the status bar says {count}");
    }
    use dc_app::steps::{Severity, State};
    let states = h.state().step_states();
    for (step, state) in [
        (dc_app::steps::Step::Design, State::Complete),
        (dc_app::steps::Step::Stock, State::Complete),
        (
            dc_app::steps::Step::Tools,
            State::Attention(Severity::Error),
        ),
        (dc_app::steps::Step::Operations, State::Complete),
        (
            dc_app::steps::Step::Export,
            State::Attention(Severity::Error),
        ),
    ] {
        assert_eq!(states.of(step), state, "the rail's mark on {step:?}");
    }

    // The drawer, from the rail's button.
    go_to(&mut h, "Operations");
    h.get_by_label_contains("Warnings: 1 error").click();
    h.run();
    assert!(h.state().warnings_open());
    assert!(painted(&h, "Warnings · 1 error · 1 warning · 1 hint"));
    let link = drawer_row(&h, "plunge_above_feed").chapter_url();
    assert_eq!(
        link.as_deref(),
        Some("https://grayzu.github.io/dreamcarve/user-guide/warnings.html#plunge_above_feed"),
        "a row's code is a link to its entry in the chapter"
    );
    assert!(h.query_all_by_label("plunge_above_feed").next().is_some());
    shoot(&mut h, &out, "warnings-drawer", Crop::Window);

    // A row goes to what it is about: a tool's row to the Tools step,
    // with the tool in the Inspector. The drawer stays open, and follows
    // the project once the value is put right.
    let row = drawer_row(&h, "plunge_above_feed");
    assert_eq!(row.field.as_deref(), Some("tools[t1].plunge_mm_min"));
    click_drawer_row(&mut h, &row.name);
    assert_eq!(h.state().step(), dc_app::steps::Step::Tools);
    assert_eq!(field(&h, "Name"), "1/4 end mill");
    assert!(h.state().warnings_open(), "the drawer stays open");
    shoot(&mut h, &out, "warnings-go-to", Crop::Window);
    type_in(&mut h, "Plunge", "500");
    settle(&mut h);
    assert!(
        !problems(&h).iter().any(|l| l.contains("plunge_above_feed")),
        "and the drawer follows the project"
    );

    // Copy is `check`'s text, with its own count: a hint is a warning
    // there.
    click_button(&mut h, "Copy");
    assert_eq!(
        dc_app::warnings::copy_text(h.state().app()),
        "error: tools[t2].feed_mm_min is not set (mm/min) for tool `1/8 end mill`\n\
         warning: unused_tool: tool `t3` (`tool3`) is defined but not used by any enabled \
         operation\n\
         plaque.dcv: 1 error(s), 1 warning(s)\n"
    );
    click(&mut h, "Close the Warnings drawer");
    assert!(!h.state().warnings_open());
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The chapter "Configuration"
/// (`docs/book/src/user-guide/configuration.md`, "The app's
/// preferences"): the Appearance menu and its three choices, what the
/// app writes to `gui.toml` beside `config.toml`, and that the file can
/// be deleted or damaged: the app starts with its defaults and writes a
/// new one.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn configuration_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-config", &dialogs) else {
        return;
    };
    let gui_toml = dir.join("config").join("gui.toml");
    let written = || std::fs::read_to_string(&gui_toml).unwrap_or_default();
    assert!(
        written().contains("plaque.dcv"),
        "opening a project writes it to the recent files"
    );

    // Appearance, from the rail: three choices, the current one ticked.
    h.get_by_label_contains("Appearance: Dark").click();
    h.run();
    for choice in ["System", "Light", "Dark"] {
        assert!(h.query_by_label(choice).is_some(), "the menu has {choice}");
    }
    shoot(&mut h, &out, "appearance-menu", Crop::StepPanel);
    click(&mut h, "Light");
    h.run();
    assert_eq!(h.state().app().prefs().theme, dc_app::Theme::Light);
    assert!(written().contains("theme = \"light\""), "written at once");

    // View ▸ Appearance is the same menu.
    click_button(&mut h, "View");
    click(&mut h, "Appearance");
    click(&mut h, "System");
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(h.state().app().prefs().theme, dc_app::Theme::System);

    // A group left open and the colour mode are remembered too.
    open_operation(&mut h, "Panel");
    open_group(&mut h, "Depth");
    click(&mut h, "By depth");
    h.run();
    drop(h);
    let text = written();
    for line in [
        "theme = \"system\"",
        "color = \"by_depth\"",
        "\"operation.pocket.depth\" = true",
        "[visibility]",
        "[panels]",
        "[tab]",
    ] {
        assert!(text.contains(line), "gui.toml has `{line}`:\n{text}");
    }

    // Deleted, it is the defaults again: dark, the groups closed.
    std::fs::remove_file(&gui_toml).unwrap();
    let plaque = dir.with_file_name("plaque").join("plaque.dcv");
    let mut h = window(&dir, Some(plaque.clone()), &dialogs).unwrap();
    assert!(h.state().app().prefs().sections.is_empty());
    assert!(gui_toml.exists(), "and the app writes a new one");
    open_operation(&mut h, "Panel");
    assert!(
        h.query_by_role_and_label(Role::TextInput, "Step-down")
            .is_none(),
        "the Depth group is closed again"
    );
    drop(h);

    // Damaged, it is the defaults too: the app starts all the same. (The
    // window is built without `window`'s override of the appearance.)
    std::fs::write(&gui_toml, "theme = 7\n").unwrap();
    let h = Harness::builder()
        .with_size(WINDOW)
        .with_pixels_per_point(SCALE)
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::new())
        .build_eframe({
            let options = options(&dir.join("config"), Some(plaque), &dialogs);
            move |cc| dreamcarve_app::Shell::new(cc, options).expect("the shell starts")
        });
    assert_eq!(
        h.state().app().prefs().theme,
        dc_app::Theme::Dark,
        "a file the app cannot read is the defaults"
    );
    assert_eq!(h.state().app().project().operations.len(), 5);
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The Controller dropdown's rows while it is open, top to bottom: each
/// bundled post-processor with its latest version.
fn controller_rows(h: &H) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = h
        .query_all_by_role(Role::Button)
        .map(|n| {
            (
                n.rect().min.y,
                n.accesskit_node().label().unwrap_or_default(),
            )
        })
        .filter(|(_, label)| label.ends_with("(latest)"))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, label)| label).collect()
}

/// The chapter "Post-processors"
/// (`docs/book/src/user-guide/post-processors.md`, "In the app"): the
/// Export step's Post-processor group on the plaque. The six controllers,
/// a setting grblHAL has and LinuxCNC has not, and the switch that
/// resets it and says so.
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn post_processor_screenshots() {
    let out = out_dir("user-guide");
    let dialogs = QueuedDialogs::default();
    let Some((mut h, dir)) = plaque_window("dreamcarve-book-post", &dialogs) else {
        return;
    };
    go_to(&mut h, "Export");
    settle(&mut h);
    click_button(&mut h, "Post-processor");
    let controller = |h: &H| {
        h.get_by_role_and_label(Role::ComboBox, "Controller")
            .value()
            .unwrap_or_default()
    };
    assert_eq!(controller(&h), "grblHAL v4 (latest)");
    assert_eq!(field(&h, "File extension"), "nc");
    assert_eq!(field(&h, "Spin-up dwell"), "3");
    assert!(
        h.query_by_label("Not offered: grblHAL has no canned cycles.")
            .is_some()
    );
    // grblHAL changes tools within a program, so the First tool row is
    // there, set silently by default.
    assert_eq!(
        h.get_by_role_and_label(Role::ComboBox, "First tool")
            .value()
            .unwrap_or_default(),
        "Set it silently (M61)"
    );
    h.get_by_role_and_label(Role::ComboBox, "Controller")
        .click();
    h.run();
    assert_eq!(
        controller_rows(&h),
        [
            "grblHAL v4 (latest)",
            "GRBL 1.1 v3 (latest)",
            "LinuxCNC v2 (latest)",
            "Mach3 v3 (latest)",
            "UCCNC v3 (latest)",
            "Generic RS274/NGC v1 (latest)"
        ]
    );
    h.key_press(egui::Key::Escape);
    h.run();

    // One program for all tools, which grblHAL can write.
    h.get_by_role_and_label(Role::ComboBox, "Programs")
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Programs").click();
    h.run();
    click(&mut h, "One program for all tools");
    settle(&mut h);
    assert_eq!(undo_label(&h), "Set post-processor settings");
    assert!(problems(&h).is_empty());

    // LinuxCNC has no M6: the switch resets that setting and says so, and
    // takes LinuxCNC's own extension, since the old one was a default.
    // With the First tool row the group is taller, so the Controller is
    // brought back into view first.
    h.get_by_role_and_label(Role::ComboBox, "Controller")
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Controller")
        .click();
    h.run();
    click(&mut h, "LinuxCNC v2 (latest)");
    settle(&mut h);
    assert_eq!(undo_label(&h), "Switch post-processor to linuxcnc");
    assert_eq!(controller(&h), "LinuxCNC v2 (latest)");
    assert_eq!(field(&h, "File extension"), "ngc");
    assert!(
        h.query_by_label_contains(
            "Reset tool_change_mode \"m6\" → \"separate_programs\": post-processor linuxcnc has \
             no M6 tool change."
        )
        .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::CheckBox, "Canned drill cycles")
            .is_some(),
        "LinuxCNC has canned cycles, so the tick is offered"
    );
    assert!(
        h.query_by_role_and_label(Role::ComboBox, "First tool")
            .is_none(),
        "LinuxCNC changes no tool within a program, so there is no First tool row"
    );
    shoot_problem(
        &mut h,
        &out,
        "post-processor-switched",
        // The tooltip opens over the Viewport, past the step panel.
        Crop::Window,
        "Reset tool_change_mode",
    );
    h.get_by_role_and_label(Role::ComboBox, "Programs")
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::ComboBox, "Programs").click();
    h.run();
    assert!(
        h.query_all_by_label("One program for all tools")
            .all(|choice| choice.accesskit_node().is_disabled()),
        "a mode the controller lacks is listed and off"
    );
    h.key_press(egui::Key::Escape);
    h.run();

    // Undo puts the old controller back, with the setting it had.
    undo(&mut h);
    assert_eq!(controller(&h), "grblHAL v4 (latest)");
    assert_eq!(
        h.state().app().project().post_processor.tool_change_mode,
        dc_project::ToolChangeMode::M6
    );
    drop(h);
    std::fs::remove_dir_all(dir.parent().unwrap()).ok();
}

/// The relief example (`tests/fixtures/relief.dcv`, its cut-out held by
/// four placed tabs) with the end mill stepping down 2 mm, a 1/8 in
/// ball nose `t2`, and a Surface Rough and a Surface Finish put before
/// the cut-out, as "Carve a relief" sets them: the rough leaving
/// 0.3 mm, the finish Parallel both ways at a scallop height of 0.02 mm.
fn relief_with_surface_operations() -> dc_project::Project {
    use dc_project::{
        Boundary, ClearanceStrategy, CutDirection, Entry, FinishDirection, FinishStrategy,
        Operation, OperationId, SurfaceFinishOp, SurfaceOrder, SurfaceRoughOp, ToolId, ToolKind,
    };
    let bytes = std::fs::read(common::fixture("relief.dcv")).expect("the relief example");
    let mut project = dc_project::load(&bytes).expect("it loads").project;
    project.tools[0].step_down_mm = Some(2.0);
    let mut ball = project.tools[0].clone();
    ball.id = ToolId::new("t2");
    ball.name = "1/8 ball nose".to_owned();
    ball.number = Some(2);
    ball.cutter = ToolKind::BallNose;
    ball.diameter_mm = 3.175;
    ball.feed_mm_min = Some(1000.0);
    ball.plunge_mm_min = Some(300.0);
    ball.step_down_mm = Some(1.5);
    ball.step_over_fraction = Some(0.1);
    project.tools.push(ball);
    let targets = vec![project.instances[0].id.clone()];
    let rough = SurfaceRoughOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("rough"),
        name: "Rough".to_owned(),
        enabled: true,
        targets: targets.clone(),
        tool: ToolId::new("t1"),
        step_down_mm: None,
        step_over_fraction: None,
        clearance: ClearanceStrategy::Offset,
        direction: CutDirection::Conventional,
        order: SurfaceOrder::ByArea,
        leave_radial_mm: 0.3,
        leave_axial_mm: 0.3,
        entry: Entry::Plunge,
        boundary: Boundary::ToModelEdge,
        safe_z_mm: 15.0,
        face: dc_project::Face::Top,
        past_edge_mm: 0.0,
        rest_of: None,
    };
    let finish = SurfaceFinishOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("finish"),
        name: "Finish".to_owned(),
        enabled: true,
        targets,
        tool: ToolId::new("t2"),
        strategy: FinishStrategy::Parallel,
        scallop_height_mm: Some(0.02),
        step_over_fraction: None,
        step_down_mm: None,
        angle_deg: 0.0,
        direction: FinishDirection::BothWays,
        leave_mm: 0.0,
        slope_min_deg: None,
        slope_max_deg: None,
        adaptive: true,
        cleanup: None,
        boundary: Boundary::ToModelEdge,
        safe_z_mm: 15.0,
        face: dc_project::Face::Top,
        past_edge_mm: 0.0,
    };
    project
        .operations
        .insert(0, Operation::SurfaceFinish(finish));
    project.operations.insert(0, Operation::SurfaceRough(rough));
    project
}

/// [`relief_with_surface_operations`] with its finish changed for the
/// Surface Finish chapter and "Carve a relief" section 9: one finish of
/// `strategy`, Climb for any but Parallel, which alone cuts both ways;
/// or, with `paired`, the finish split by slope into a Waterline "Steep
/// sides" from 45° to 90° and a Parallel "Top" from 0° to 45°, as the
/// chapter pastes them.
fn relief_finished(strategy: dc_project::FinishStrategy, paired: bool) -> dc_project::Project {
    use dc_project::{FinishDirection, FinishStrategy, Operation, OperationId};
    let mut project = relief_with_surface_operations();
    let Some(Operation::SurfaceFinish(parallel)) = project.operations.get(1).cloned() else {
        panic!("the relief's second operation is its finish");
    };
    let mut ring = parallel.clone();
    ring.strategy = if paired {
        FinishStrategy::Waterline
    } else {
        strategy
    };
    ring.direction = FinishDirection::Climb;
    if paired {
        ring.name = "Steep sides".to_owned();
        ring.slope_min_deg = Some(45.0);
        ring.slope_max_deg = Some(90.0);
        let mut top = parallel;
        top.id = OperationId::new("top");
        top.name = "Top".to_owned();
        top.slope_min_deg = Some(0.0);
        top.slope_max_deg = Some(45.0);
        project.operations.insert(2, Operation::SurfaceFinish(top));
    }
    if strategy != FinishStrategy::Parallel || paired {
        project.operations[1] = Operation::SurfaceFinish(ring);
    }
    project
}

/// The tray of "Design in a 3D modeller" (`tray-1.stl`, 60 × 40 × 12 mm
/// with a pocket 6 mm deep) 10 mm in from the edges of stock 80 × 60 ×
/// 15 mm, its top at the stock top, with the relief's tools: a Surface Rough with the 1/4 in end
/// mill leaving 0.3 mm, and a Surface Finish "Finish" with the same end
/// mill, Parallel, cleaning up after roughing, walls and floors (the
/// Surface Finish chapter's "After roughing").
fn tray_cleaned_up(file: &Path) -> dc_project::Project {
    use dc_project::{
        Boundary, Cleanup, ClearanceStrategy, CutDirection, Entry, FinishDirection, FinishStrategy,
        Operation, OperationId, SurfaceFinishOp, SurfaceOrder, SurfaceRoughOp, ToolId,
    };
    let mut project = dc_app::App::new_project().expect("a project");
    project.stock.width_mm = 80.0;
    project.stock.height_mm = 60.0;
    project.stock.thickness_mm = Some(15.0);
    let mut project = common::with_model(&project, file, "tray", "tray.stl");
    let instance = &mut project.instances[0];
    instance.transform = instance
        .transform
        .then(dc_geometry::Transform::translate(10.0, 10.0));
    project.tools = relief_with_surface_operations().tools;
    let targets = vec![project.instances[0].id.clone()];
    let rough = SurfaceRoughOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("rough"),
        name: "Rough".to_owned(),
        enabled: true,
        targets: targets.clone(),
        tool: ToolId::new("t1"),
        step_down_mm: None,
        step_over_fraction: None,
        clearance: ClearanceStrategy::Offset,
        direction: CutDirection::Conventional,
        order: SurfaceOrder::ByArea,
        leave_radial_mm: 0.3,
        leave_axial_mm: 0.3,
        entry: Entry::Plunge,
        boundary: Boundary::ToModelEdge,
        safe_z_mm: 15.0,
        face: dc_project::Face::Top,
        past_edge_mm: 0.0,
        rest_of: None,
    };
    let finish = SurfaceFinishOp {
        twin: None,
        stop_after: None,
        id: OperationId::new("finish"),
        name: "Finish".to_owned(),
        enabled: true,
        targets,
        tool: ToolId::new("t1"),
        strategy: FinishStrategy::Parallel,
        scallop_height_mm: None,
        step_over_fraction: None,
        step_down_mm: None,
        angle_deg: 0.0,
        direction: FinishDirection::Conventional,
        leave_mm: 0.0,
        slope_min_deg: None,
        slope_max_deg: None,
        adaptive: true,
        cleanup: Some(Cleanup {
            walls: true,
            floors: true,
        }),
        boundary: Boundary::ToModelEdge,
        safe_z_mm: 15.0,
        face: dc_project::Face::Top,
        past_edge_mm: 0.0,
    };
    project.operations = vec![
        Operation::SurfaceRough(rough),
        Operation::SurfaceFinish(finish),
    ];
    project
}

/// Draws frames until the models' pictures for the 2D Viewport are made.
fn settle_model_pictures(h: &mut H) {
    h.step();
    while h.state().model_pictures().1 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.step();
    }
    h.run();
}

/// The window loses the focus and gains it again, twice: two looks at
/// the models' files that agree, so a changed file is read.
fn look_twice(h: &mut H) {
    for _ in 0..2 {
        h.input_mut().focused = false;
        h.step();
        h.input_mut().focused = true;
        common::settle_sources(h);
    }
}

/// Selects the project's first instance, as a click on it would.
fn select_first(h: &mut H) {
    let first = h.state().app().project().instances[0].id.clone();
    h.state_mut()
        .app_mut()
        .select(dc_app::Selection::Instances(vec![first]));
    h.run();
}

/// Phase 7's three quick starts ("Carve a relief", "Carve a lake from a
/// picture", "Design in a 3D modeller") and its chapters Models, Surface
/// Rough and Simulation: the model sheet on the relief's STL and on the
/// lake's picture of heights, a model's and a heightmap's Properties,
/// the two surface operations' editors, the Simulate step on the carved
/// relief and lake and on a plaque a Pocket gouges, the relief finished
/// by Parallel, by Waterline and by Constant scallop from the top, the
/// Waterline of "Carve a relief" section 9 with its slope range and that
/// tile carved by the two finishes, a finish's cleanup after roughing on
/// the tray, and the change line
/// of a linked model before and after **Update**. The models are the
/// book's own fixtures (`tests/fixtures/book/`).
#[test]
#[ignore = "writes the book's screenshots; run by hand"]
fn models_screenshots() {
    let quick = out_dir("quick-start");
    let guide = out_dir("user-guide");
    let dir = std::env::temp_dir().join("dreamcarve-book-models");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the scratch directory");
    let book = |name: &str| common::fixture(&format!("book/{name}"));
    let dialogs = QueuedDialogs::default();

    // The relief: New from model…, the sheet with its units chosen, and
    // the model on the Design step.
    let stl = dir.join("relief.stl");
    std::fs::copy(book("relief.stl"), &stl).expect("the relief");
    let Some(mut h) = window(&dir, None, &dialogs) else {
        return;
    };
    dialogs.answer(&stl);
    click_button(&mut h, "New from model…");
    common::choose_units(&mut h, "Millimeters");
    shoot(&mut h, &quick, "relief-01-sheet", Crop::Sheet);
    click_in_sheet(&mut h, "Create project");
    settle(&mut h);
    go_to(&mut h, "Design");
    select_first(&mut h);
    settle_model_pictures(&mut h);
    shoot(
        &mut h,
        &quick,
        "relief-02-properties",
        Crop::ViewportAndInspector,
    );
    drop(h);

    // The relief with its rough and finish: the two editors, and the
    // Simulate step.
    let job = dir.join("relief.dcv");
    std::fs::write(
        &job,
        dc_project::save(&relief_with_surface_operations()).expect("it saves"),
    )
    .expect("the relief job");
    if let Some(mut h) = window(&dir, Some(job), &dialogs) {
        go_to(&mut h, "Operations");
        open_operation(&mut h, "Finish");
        settle(&mut h);
        shoot(
            &mut h,
            &quick,
            "relief-03-finish",
            Crop::ViewportAndInspector,
        );
        open_operation(&mut h, "Rough");
        settle(&mut h);
        shoot(
            &mut h,
            &guide,
            "surface-rough-editor",
            Crop::ViewportAndInspector,
        );
        go_to(&mut h, "Simulate");
        settle(&mut h);
        shoot(&mut h, &quick, "relief-04-simulate", Crop::Window);
    }

    // Surface Finish's strategies on the relief, from the Simulate
    // step's top view, and the finish split by slope: the Waterline's
    // editor with its slope range, and the carved tile.
    for (name, strategy) in [
        (
            "surface-finish-parallel",
            dc_project::FinishStrategy::Parallel,
        ),
        (
            "surface-finish-waterline",
            dc_project::FinishStrategy::Waterline,
        ),
        (
            "surface-finish-constant-scallop",
            dc_project::FinishStrategy::ConstantScallop,
        ),
    ] {
        let job = dir.join(format!("{name}.dcv"));
        std::fs::write(
            &job,
            dc_project::save(&relief_finished(strategy, false)).expect("it saves"),
        )
        .expect("the strategy's job");
        if let Some(mut h) = window(&dir, Some(job), &dialogs) {
            go_to(&mut h, "Simulate");
            settle(&mut h);
            h.key_press(egui::Key::Num7);
            h.run();
            settle(&mut h);
            shoot(&mut h, &guide, name, Crop::Window);
        }
    }
    let job = dir.join("relief-steep-and-top.dcv");
    std::fs::write(
        &job,
        dc_project::save(&relief_finished(dc_project::FinishStrategy::Parallel, true))
            .expect("it saves"),
    )
    .expect("the paired job");
    if let Some(mut h) = window(&dir, Some(job), &dialogs) {
        go_to(&mut h, "Operations");
        open_operation(&mut h, "Steep sides");
        for group in ["Depth", "Strategy"] {
            open_group(&mut h, group);
        }
        settle(&mut h);
        shoot(
            &mut h,
            &quick,
            "relief-05-steep-sides",
            Crop::ViewportAndInspector,
        );
        go_to(&mut h, "Simulate");
        settle(&mut h);
        shoot(&mut h, &quick, "relief-06-steep-and-top", Crop::Window);
    }

    // The cleanup after roughing on the tray: the finish's editor with
    // After roughing, Walls and Floors, beside its toolpaths.
    let file = dir.join("tray.stl");
    std::fs::copy(book("tray-1.stl"), &file).expect("the tray");
    let job = dir.join("tray-cleanup.dcv");
    std::fs::write(
        &job,
        dc_project::save(&tray_cleaned_up(&file)).expect("it saves"),
    )
    .expect("the cleanup job");
    if let Some(mut h) = window(&dir, Some(job), &dialogs) {
        // The groups are as the last window left them: Depth closed and
        // Strategy open, so its rows are in view.
        open_operation(&mut h, "Finish");
        if h.query_all_by_label("Stock to leave").next().is_some() {
            open_group(&mut h, "Depth");
        }
        if h.query_all_by_label("After roughing").next().is_none() {
            open_group(&mut h, "Strategy");
        }
        editor_picture(
            &mut h,
            &guide,
            "Finish",
            &[],
            &["After roughing", "Walls", "Floors"],
            "surface-finish-cleanup",
        );
    }

    // The lake: the heightmap's sheet, its Properties, and carved.
    let png = dir.join("lake.png");
    std::fs::copy(book("lake.png"), &png).expect("the lake");
    let Some(mut h) = window(&dir, None, &dialogs) else {
        return;
    };
    // The start screen behind the sheet lists the recent files, which
    // are the projects the scenes above opened: forgotten, so the
    // picture does not change when a scene is added or taken away.
    h.state_mut().app_mut().prefs_mut().recent.clear();
    h.run();
    dialogs.answer(&png);
    click_button(&mut h, "New from model…");
    for (label, value) in [("Width", "80"), ("Depth", "6"), ("Smoothing", "1")] {
        type_in_sheet(&mut h, label, value);
    }
    settle(&mut h);
    shoot(&mut h, &quick, "lake-01-sheet", Crop::Sheet);
    click_in_sheet(&mut h, "Create project");
    settle(&mut h);
    go_to(&mut h, "Design");
    select_first(&mut h);
    settle_model_pictures(&mut h);
    shoot(
        &mut h,
        &guide,
        "model-heightmap-properties",
        Crop::ViewportAndInspector,
    );
    // The chapter's board, 12 mm, the lake's top at the stock top, and
    // the relief's tools and surface operations on it.
    let mut lake = h.state().app().project().clone();
    drop(h);
    let relief = relief_with_surface_operations();
    lake.stock.thickness_mm = Some(12.0);
    lake.instances[0].z_top_mm = Some(12.0);
    lake.instances[0].z_bottom_mm = Some(6.0);
    lake.tools = relief.tools.clone();
    let target = lake.instances[0].id.clone();
    for operation in relief.operations.iter().take(2) {
        let mut operation = operation.clone();
        match &mut operation {
            dc_project::Operation::SurfaceRough(op) => op.targets = vec![target.clone()],
            dc_project::Operation::SurfaceFinish(op) => {
                op.targets = vec![target.clone()];
                op.scallop_height_mm = Some(0.05);
            }
            _ => {}
        }
        lake.operations.push(operation);
    }
    let job = dir.join("lake.dcv");
    std::fs::write(&job, dc_project::save(&lake).expect("it saves")).expect("the lake job");
    if let Some(mut h) = window(&dir, Some(job), &dialogs) {
        go_to(&mut h, "Simulate");
        settle(&mut h);
        shoot(&mut h, &quick, "lake-02-simulate", Crop::Window);
    }

    // A Pocket across a model: the gouges listed and tinted.
    let gouged = common::gouged_plaque(&dir);
    if let Some(mut h) = window(&dir, Some(gouged), &dialogs) {
        go_to(&mut h, "Simulate");
        settle(&mut h);
        shoot(&mut h, &guide, "sim-gouges", Crop::Window);
    }

    // The tray: its file exported again, the change line, and Update.
    let file = dir.join("tray.stl");
    std::fs::copy(book("tray-1.stl"), &file).expect("the tray");
    let mut project = dc_app::App::new_project().expect("a project");
    project.stock.thickness_mm = Some(12.0);
    let project = common::with_model(&project, &file, "tray", "tray.stl");
    let job = dir.join("tray.dcv");
    std::fs::write(&job, dc_project::save(&project).expect("it saves")).expect("the tray job");
    if let Some(mut h) = window(&dir, Some(job), &dialogs) {
        go_to(&mut h, "Design");
        select_first(&mut h);
        look_twice(&mut h);
        settle_model_pictures(&mut h);
        std::fs::copy(book("tray-2.stl"), &file).expect("the second export");
        look_twice(&mut h);
        shoot(&mut h, &quick, "tray-01-change-line", Crop::StepPanel);
        h.query_all_by_role_and_label(Role::Button, "Update")
            .next()
            .expect("the change line's Update")
            .click();
        common::settle_sources(&mut h);
        settle_model_pictures(&mut h);
        shoot(&mut h, &quick, "tray-02-updated", Crop::StepPanel);
    }
    std::fs::remove_dir_all(&dir).ok();
    spoon_screenshots(&quick, &guide);
}

/// The radio button named `label` clicked: the first of that name, which
/// is the step header's where the Viewport's switch has the same names.
fn choose(h: &mut H, label: &str) {
    h.query_all_by_role(Role::RadioButton)
        .find(|n| n.accesskit_node().label().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no option {label}"))
        .click();
    h.run();
    settle(h);
}

/// Whether a node's label holds `text`.
fn says(h: &H, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Sub-phase 7.7's quick start "Carve a spoon from both sides" and the
/// chapters Two-sided machining and Simulation, on DreamCarve's own
/// generated spoon (`tests/fixtures/book/spoon.stl`). The quick start's
/// first steps are driven in the window as the chapter says (New from
/// model…, Millimetres, Thickness 25, Sides Two, XY zero Centre, Centre
/// in thickness), and what the chapter says the window shows is held
/// on the way; the rest is the test part the chapter's steps make
/// (`tests/fixtures/book/spoon.dcv`): its Stock step, the 2D Viewport
/// on the Bottom side, its four model tabs from both sides, the
/// Operations step on the Bottom side, and the Simulate step at the
/// turn and at the end from the Bottom view.
fn spoon_screenshots(quick: &Path, guide: &Path) {
    let dir = std::env::temp_dir().join("dreamcarve-book-spoon");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the scratch directory");
    let dialogs = QueuedDialogs::default();
    let stl = dir.join("spoon.stl");
    std::fs::copy(common::fixture("book/spoon.stl"), &stl).expect("the spoon");

    // Steps 1 to 3 of the quick start, in the window.
    let Some(mut h) = window(&dir, None, &dialogs) else {
        return;
    };
    dialogs.answer(&stl);
    click_button(&mut h, "New from model…");
    assert!(says(
        &h,
        "Parts of this model are hidden from above and will be cut as walls"
    ));
    common::choose_units(&mut h, "Millimeters");
    click_in_sheet(&mut h, "Create project");
    settle(&mut h);
    {
        let stock = &h.state().app().project().stock;
        assert_eq!(
            (stock.width_mm, stock.height_mm, stock.thickness_mm),
            (270.0, 80.0, Some(22.0)),
            "the spoon's size and a 10 mm margin"
        );
    }
    go_to(&mut h, "Stock");
    type_in(&mut h, "Thickness", "25");
    choose(&mut h, "Two");
    assert!(says(&h, "Turned over"));
    // XY zero Centre: the dropdown's own command (in an 800-point
    // window the Origin group is below the panel's fold, where a click
    // does not reach it).
    let centre = dc_app::project::set_origin_xy(
        h.state().app().project(),
        dc_app::project::OriginPreset::Centre,
    )
    .expect("a change");
    h.state_mut().app_mut().run(centre).expect("it applies");
    h.run();
    settle(&mut h);
    assert!(says(
        &h,
        "Work zero is on the flip line. Put the stock back on the same holes; do not touch X and Y zero."
    ));
    assert!(says(&h, "Set Z zero again after turning."));
    shoot(&mut h, quick, "spoon-01-stock", Crop::Window);
    go_to(&mut h, "Design");
    select_first(&mut h);
    settle_model_pictures(&mut h);
    h.get_by_role_and_label(Role::Button, "Center in thickness")
        .click();
    h.run();
    settle(&mut h);
    assert!(says(
        &h,
        "1.50 mm of stock above the model, 1.50 mm below it"
    ));
    drop(h);

    // The test part.
    let job = dir.join("spoon.dcv");
    std::fs::copy(common::fixture("book/spoon.dcv"), &job).expect("the test part");
    let Some(mut h) = window(&dir, Some(job), &dialogs) else {
        return;
    };
    go_to(&mut h, "Stock");
    settle(&mut h);
    assert!(h.query_all_by_label("Hole diameter").next().is_some());
    shoot(&mut h, guide, "two-sided-stock", Crop::Window);
    go_to(&mut h, "Design");
    settle_model_pictures(&mut h);
    shoot(&mut h, guide, "two-sided-tabs-top", Crop::Window);
    choose(&mut h, "Bottom");
    settle_model_pictures(&mut h);
    assert!(says(&h, "Bottom side · turned over left to right"));
    shoot(&mut h, guide, "two-sided-bottom", Crop::Window);
    go_to(&mut h, "Operations");
    settle(&mut h);
    assert!(says(&h, "Rough the bottom") && says(&h, "Finish the bottom"));
    shoot(&mut h, quick, "spoon-02-bottom", Crop::Window);

    // Simulate: the step opens at the end; Top on the switch is the turn.
    go_to(&mut h, "Simulate");
    settle(&mut h);
    choose(&mut h, "Top");
    assert!(h.state().sim_at_turn());
    assert!(says(&h, "Turn the stock over"));
    shoot(&mut h, quick, "spoon-03-turn", Crop::Window);
    shoot(&mut h, guide, "simulate-two-sided-turn", Crop::Window);
    // Play from the turn: the bottom side, the view going under with it.
    while h.state().sim_speed() != Some(dc_app::sim::Speed::X500) {
        h.key_press(egui::Key::Equals);
        h.run();
    }
    h.get_by_role_and_label(Role::Button, "Play").click();
    for _ in 0..20_000 {
        h.step();
        if !h.state().sim_playing() {
            break;
        }
    }
    settle(&mut h);
    assert_eq!(
        h.state().sim_camera().and_then(|c| c.view()),
        Some(dc_app::sim::View3::Bottom(dc_project::Flip::LeftToRight)),
        "the view turns to look up at the underside"
    );
    for heading in ["Top side", "Bottom side", "Both sides together"] {
        assert!(says(&h, heading), "Result has {heading}");
    }
    shoot(&mut h, quick, "spoon-04-bottom-view", Crop::Window);
    shoot(&mut h, guide, "simulate-two-sided-bottom", Crop::Window);
    drop(h);
    std::fs::remove_dir_all(&dir).ok();
}
