// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/store/gearCreation.test.ts

//! Slice 7 of phase 5 (`docs/specs/phase-5/design.md`, "Test plan →
//! Drawing tools"): the Gear tool, driven as the window drives it
//! (functional capability 86; acceptance 111).
//!
//! `gearCreation.test.ts`'s cases that are about the tool are ported: a
//! gear is one shape, its bore a second outline of it, placed by its
//! centre, named *Gear N*, one undo step, and the tool arms again.
//! Upstream's cases about its add and subtract operations have no
//! counterpart: a DreamCarve shape has none until an operation cuts it.
//! The gear's own geometry is tested where it lives
//! (`dc_geometry::shapes::gear`).
//!
//! Changed from upstream, at the maintainer's request of 2026-11-30: the
//! gear's options are in the tool bar from the moment the tool is armed,
//! as the Polygon's sides are, and the second click places the finished
//! gear; there is no sizes step after the diameter.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

use dc_app::test_support::Harness;
use dc_app::tool::{Event, Key, Quantity, SizeField, ToolBar, ToolOption};
use dc_app::{App, Drawing, Pointer, Tool};
use dc_geometry::shapes::gear::{
    CREST_RADIUS_MODULES, Gear, GearCrest, GearFlanks, GearRoot, ROOT_FILLET_MODULES,
    WHOLE_DEPTH_MODULES,
};
use dc_geometry::{Point, Transform};
use dc_project::{FeatureDefinition, FeatureInstance, Shape, Units};

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A blank project with the Gear tool armed and snapping off.
fn armed() -> App {
    let mut app = Harness::from_project(App::new_project().unwrap()).app;
    app.prefs_mut().snap.enabled = false;
    app.arm(Tool::Draw(Drawing::Gear));
    app
}

fn move_to(app: &mut App, at: Point) {
    app.tool_event(Event::Move(Pointer::at(at)));
}

fn click(app: &mut App, at: Point) -> Option<String> {
    let pointer = Pointer::at(at);
    app.tool_event(Event::Move(pointer));
    let pressed = app.tool_event(Event::Press(pointer));
    let released = app.tool_event(Event::Release(pointer));
    assert_eq!(pressed.refused, None);
    pressed.ran.or(released.ran)
}

fn type_size(app: &mut App, field: SizeField, text: &str) {
    app.tool_event(Event::Field {
        field,
        text: text.to_owned(),
    });
}

fn bar(app: &App) -> ToolBar {
    app.tool_bar().expect("the Gear tool has a bar")
}

fn fields(app: &App) -> Vec<SizeField> {
    bar(app).fields.iter().map(|row| row.field).collect()
}

fn row_of(app: &App, field: SizeField) -> dc_app::tool::SizeRow {
    let bar = bar(app);
    let row = bar.fields.into_iter().find(|row| row.field == field);
    row.unwrap_or_else(|| panic!("no field {field:?}"))
}

fn text_of(app: &App, field: SizeField) -> String {
    row_of(app, field).text
}

fn problem_of(app: &App, field: SizeField) -> Option<String> {
    row_of(app, field).problem
}

/// The gear's options, in the bar after the step's own fields: the
/// default gear's, involute with a rounded root and a flat crest.
const OPTIONS: [SizeField; 5] = [
    SizeField::Teeth,
    SizeField::PressureAngle,
    SizeField::WholeDepth,
    SizeField::RootFillet,
    SizeField::Bore,
];

fn last(app: &App) -> (&FeatureInstance, &FeatureDefinition) {
    let instance = app.project().instances.last().expect("a shape was drawn");
    (instance, &app.project().definitions[&instance.definition])
}

fn outline_problems(app: &App) -> usize {
    dc_project::validate(app.project())
        .iter()
        .filter(|p| p.code() == "shape_outline_differs")
        .count()
}

/// The choices of the bar: each one's label, its options' labels and
/// which is chosen.
fn choices(app: &App) -> Vec<(String, Vec<String>, usize)> {
    bar(app)
        .choices
        .iter()
        .map(|choice| {
            (
                choice.label.clone(),
                choice.options.iter().map(|o| o.label.clone()).collect(),
                choice.selected,
            )
        })
        .collect()
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|&n| n.to_owned()).collect()
}

/// Capability 86 and `testGearWithoutBoreIsOneCannedFeature`: the
/// gear's options are in the bar from the moment the tool is armed; a
/// click at the centre, the gear previewed with them as the pointer
/// moves, and a click on the outside circle makes one shape named
/// *Gear 1*, placed by its centre, in one undo step.
#[test]
fn gear_previews_and_commits() {
    let mut app = armed();
    let armed_bar = bar(&app);
    assert_eq!(armed_bar.prompt, "Click the centre");
    let mut expected_fields = vec![SizeField::X, SizeField::Y];
    expected_fields.extend(OPTIONS);
    assert_eq!(fields(&app), expected_fields, "a flat crest has no radius");
    assert!(
        armed_bar.fields[2..].iter().all(|row| row.option),
        "the gear's sizes are the tool's options: {:?}",
        armed_bar.fields
    );
    assert_eq!(text_of(&app, SizeField::Teeth), "24");
    assert_eq!(SizeField::Teeth.quantity(), Quantity::Count);
    assert_eq!(text_of(&app, SizeField::PressureAngle), "20");
    assert_eq!(SizeField::PressureAngle.quantity(), Quantity::Angle);
    // The depth and the fillet follow the module, which needs a diameter.
    assert_eq!(text_of(&app, SizeField::WholeDepth), "");
    assert_eq!(text_of(&app, SizeField::RootFillet), "");
    assert_eq!(text_of(&app, SizeField::Bore), "", "no bore");
    assert_eq!(armed_bar.note, None, "no module before a diameter");
    assert!(!armed_bar.can_finish);
    assert_eq!(
        choices(&app),
        [
            ("Flanks".to_owned(), names(&["Involute", "Straight"]), 0),
            ("Root".to_owned(), names(&["Rounded", "Flat", "Sharp"]), 0),
            ("Crest".to_owned(), names(&["Flat", "Rounded"]), 0),
            ("Construction".to_owned(), names(&["Off", "On"]), 0),
        ]
    );
    assert_eq!(
        armed_bar.choices[1].options[1].option,
        ToolOption::Root(GearRoot::Flat)
    );

    click(&mut app, pt(60.0, 60.0));
    assert_eq!(
        bar(&app).prompt,
        "Click a point on the outside circle, or type its diameter"
    );
    let mut expected_fields = vec![SizeField::Diameter];
    expected_fields.extend(OPTIONS);
    assert_eq!(fields(&app), expected_fields);
    assert_eq!(bar(&app).fields[0].label, "Outside diameter");

    // The gear is previewed with its options as the pointer moves.
    move_to(&mut app, pt(80.0, 60.0));
    assert_eq!(text_of(&app, SizeField::Diameter), "40");
    // 2.25 modules of 40 ÷ 26, and a fillet of 0.15.
    assert_eq!(text_of(&app, SizeField::WholeDepth), "3.4615");
    assert_eq!(text_of(&app, SizeField::RootFillet), "0.2308");
    assert_eq!(bar(&app).note.as_deref(), Some("Module 1.54"));
    let default_gear = Gear::with_defaults(20.0);
    let at_centre = Transform::translate(60.0, 60.0);
    let expected: Vec<_> = default_gear
        .outline()
        .unwrap()
        .iter()
        .map(|outline| at_centre.apply_polyline(outline).unwrap())
        .collect();
    assert_eq!(app.draft().outlines, expected);
    assert_eq!(app.draft().labels[0].text, "Ø 40");
    assert!(bar(&app).can_finish, "Done places the gear as it reads");

    assert_eq!(
        click(&mut app, pt(80.0, 60.0)).as_deref(),
        Some("Draw “Gear 1”"),
        "the second click places the gear"
    );
    let (instance, definition) = last(&app);
    assert_eq!(instance.name, "Gear 1");
    assert_eq!(instance.transform, at_centre, "placed by its centre");
    assert_eq!(definition.shape, Some(Shape::from_gear(&default_gear)));
    assert_eq!(definition.profiles, default_gear.outline().unwrap());
    assert_eq!(definition.profiles.len(), 1, "no bore, one outline");
    assert_eq!(outline_problems(&app), 0);
    assert_eq!(app.undo_label(), Some("Draw “Gear 1”"));
    let saved = app.serialize().unwrap();
    assert_eq!(
        &dc_project::load(saved.as_bytes()).unwrap().project,
        app.project()
    );
    // The tool arms again, with nothing begun.
    assert_eq!(app.tool(), Tool::Draw(Drawing::Gear));
    assert_eq!(&fields(&app)[..2], [SizeField::X, SizeField::Y]);
    app.tool_event(Event::Leave);
    assert!(app.draft().outlines.is_empty());
    app.undo();
    assert!(app.project().instances.is_empty() && app.project().definitions.is_empty());
}

/// The maintainer's request of 2026-11-30: a gear's teeth, flanks,
/// root, crest, depth and bore are set before it is placed, as a
/// polygon's sides are, previewed as the pointer moves, and given to
/// the gear the second click places. They are kept for the gears that
/// follow; a typed depth, fillet or crest radius is held until its
/// field is emptied, which gives it back to the module.
#[test]
fn gear_options_are_set_before_placing() {
    let mut app = armed();
    type_size(&mut app, SizeField::Teeth, "30");
    type_size(&mut app, SizeField::PressureAngle, "25");
    type_size(&mut app, SizeField::Bore, "6");
    // The forms: a field shows only while its form reads it.
    app.tool_event(Event::Option(ToolOption::Crest(GearCrest::Rounded)));
    assert!(fields(&app).contains(&SizeField::CrestRadius));
    assert_eq!(bar(&app).choices[2].selected, 1);
    type_size(&mut app, SizeField::CrestRadius, "0.1");
    type_size(&mut app, SizeField::WholeDepth, "2.8");
    app.tool_event(Event::Option(ToolOption::Root(GearRoot::Sharp)));
    assert!(!fields(&app).contains(&SizeField::RootFillet));
    app.tool_event(Event::Option(ToolOption::Flanks(GearFlanks::Straight)));
    assert!(!fields(&app).contains(&SizeField::PressureAngle));
    app.tool_event(Event::Option(ToolOption::Flanks(GearFlanks::Involute)));
    assert_eq!(text_of(&app, SizeField::PressureAngle), "25");
    assert_eq!(text_of(&app, SizeField::Teeth), "30");
    assert_eq!(text_of(&app, SizeField::WholeDepth), "2.8");
    assert!(row_of(&app, SizeField::WholeDepth).pinned, "typed, so held");
    assert!(!row_of(&app, SizeField::Teeth).pinned);
    assert_eq!(text_of(&app, SizeField::Bore), "6");
    // None of it took a point.
    assert_eq!(bar(&app).prompt, "Click the centre");
    assert!(app.project().instances.is_empty());

    click(&mut app, pt(60.0, 60.0));
    move_to(&mut app, pt(80.0, 60.0));
    assert_eq!(app.draft().outlines.len(), 2, "the gear and its bore");
    assert_eq!(bar(&app).note.as_deref(), Some("Module 1.25"));
    assert_eq!(text_of(&app, SizeField::WholeDepth), "2.8", "as typed");
    assert_eq!(
        click(&mut app, pt(80.0, 60.0)).as_deref(),
        Some("Draw “Gear 1”")
    );
    let mut gear = Gear {
        teeth: 30,
        outside_radius_mm: 20.0,
        whole_depth_mm: 2.8,
        flanks: GearFlanks::Involute,
        pressure_angle_deg: 25.0,
        root: GearRoot::Sharp,
        root_fillet_mm: 0.0,
        crest: GearCrest::Rounded,
        crest_radius_mm: 0.1,
        bore_diameter_mm: Some(6.0),
    };
    // The fillet was never typed: it follows the module, 40 ÷ 32.
    gear.root_fillet_mm = gear.module_mm() * ROOT_FILLET_MODULES;
    let (instance, definition) = last(&app);
    assert_eq!(definition.shape, Some(Shape::from_gear(&gear)));
    assert_eq!(instance.transform, Transform::translate(60.0, 60.0));
    assert_eq!(definition.profiles.len(), 2);
    let bore = definition.profiles[1].bounds().unwrap();
    assert!((bore.width_mm() - 6.0).abs() < 1e-9 && (bore.height_mm() - 6.0).abs() < 1e-9);
    assert!((bore.min.x + 3.0).abs() < 1e-9, "about the centre");
    assert!(definition.profiles[0].signed_area_mm2() > 0.0);
    assert!(definition.profiles[1].signed_area_mm2() < 0.0, "a hole");
    assert_eq!(outline_problems(&app), 0);
    assert_eq!(
        app.history().undo_labels().collect::<Vec<_>>(),
        ["Draw “Gear 1”"],
        "one undo step"
    );

    // Kept for the next gear, and when the tool is armed again.
    app.arm(Tool::Select);
    app.arm(Tool::Draw(Drawing::Gear));
    assert_eq!(text_of(&app, SizeField::Teeth), "30");
    assert_eq!(text_of(&app, SizeField::PressureAngle), "25");
    assert_eq!(text_of(&app, SizeField::WholeDepth), "2.8");
    assert_eq!(text_of(&app, SizeField::CrestRadius), "0.1");
    assert_eq!(text_of(&app, SizeField::Bore), "6");
    assert_eq!(
        choices(&app)
            .iter()
            .map(|(_, _, selected)| *selected)
            .collect::<Vec<_>>(),
        [0, 2, 1, 0]
    );
    let kept = app.prefs().drawing.gear;
    assert_eq!(kept.teeth, 30);
    assert_eq!(kept.root, GearRoot::Sharp);
    assert_eq!(kept.whole_depth_mm, Some(2.8));
    assert_eq!(kept.bore_diameter_mm, Some(6.0));

    // Emptied, the depth follows the module again; a bore of 0, or of
    // nothing, is no bore.
    type_size(&mut app, SizeField::WholeDepth, "");
    assert_eq!(app.prefs().drawing.gear.whole_depth_mm, None);
    assert!(!row_of(&app, SizeField::WholeDepth).pinned);
    click(&mut app, pt(60.0, 60.0));
    move_to(&mut app, pt(80.0, 60.0));
    // 2.25 modules of 40 ÷ 32.
    assert_eq!(text_of(&app, SizeField::WholeDepth), "2.8125");
    type_size(&mut app, SizeField::Bore, "0");
    assert_eq!(text_of(&app, SizeField::Bore), "");
    assert_eq!(app.draft().outlines.len(), 1);
    type_size(&mut app, SizeField::Bore, "6");
    type_size(&mut app, SizeField::Bore, " ");
    assert_eq!(app.draft().outlines.len(), 1);
    assert_eq!(app.prefs().drawing.gear.bore_diameter_mm, None);
    // An empty field elsewhere leaves the option as it was.
    type_size(&mut app, SizeField::Teeth, "");
    assert_eq!(text_of(&app, SizeField::Teeth), "30");
    // Typing an option keeps the step: the centre is still taken.
    assert_eq!(fields(&app)[0], SizeField::Diameter);
}

/// The depth, the fillet and the crest radius follow the module of the
/// gear being drawn until one is typed: a new tooth count or diameter
/// gives them again (upstream's ratios, `defaultGearCreationParams`).
#[test]
fn a_gears_depth_follows_its_module_until_typed() {
    let mut app = armed();
    app.tool_event(Event::Option(ToolOption::Crest(GearCrest::Rounded)));
    click(&mut app, pt(60.0, 60.0));
    move_to(&mut app, pt(80.0, 60.0));
    let module = 40.0 / 26.0;
    let shown = |app: &App, field: SizeField| text_of(app, field).parse::<f64>().unwrap();
    assert!((shown(&app, SizeField::WholeDepth) - module * WHOLE_DEPTH_MODULES).abs() < 1e-4);
    assert!((shown(&app, SizeField::CrestRadius) - module * CREST_RADIUS_MODULES).abs() < 1e-4);
    type_size(&mut app, SizeField::Teeth, "30");
    assert_eq!(bar(&app).note.as_deref(), Some("Module 1.25"));
    assert_eq!(text_of(&app, SizeField::WholeDepth), "2.8125");
    assert_eq!(text_of(&app, SizeField::RootFillet), "0.1875");
    assert_eq!(text_of(&app, SizeField::CrestRadius), "0.25");
    move_to(&mut app, pt(60.0, 100.0));
    assert_eq!(bar(&app).note.as_deref(), Some("Module 2.5"));
    assert_eq!(text_of(&app, SizeField::WholeDepth), "5.625");
    type_size(&mut app, SizeField::RootFillet, "0.3");
    move_to(&mut app, pt(80.0, 60.0));
    assert_eq!(text_of(&app, SizeField::RootFillet), "0.3", "typed, held");
    assert_eq!(text_of(&app, SizeField::WholeDepth), "2.8125");
}

/// `testAddGearHasSubtractBoreInTheSameFeature`'s placing, typed: the
/// centre as X and Y from the origin, the diameter, and `Enter` places
/// the gear; an inch project reads and shows inches.
#[test]
fn gear_sizes_are_typed() {
    let mut app = armed();
    let origin = {
        let project = app.project();
        project.origin.xy.point_mm(&project.stock)
    };
    type_size(&mut app, SizeField::X, "25");
    type_size(&mut app, SizeField::Y, "30");
    app.tool_event(Event::Key(Key::Enter));
    assert_eq!(fields(&app)[0], SizeField::Diameter);
    type_size(&mut app, SizeField::Diameter, "40");
    assert_eq!(bar(&app).note.as_deref(), Some("Module 1.54"));
    let reply = app.tool_event(Event::Key(Key::Enter));
    assert_eq!(reply.ran.as_deref(), Some("Draw “Gear 1”"));
    let (instance, definition) = last(&app);
    assert_eq!(
        definition.shape,
        Some(Shape::from_gear(&Gear::with_defaults(20.0)))
    );
    assert_eq!(
        instance.transform,
        Transform::translate(origin.x + 25.0, origin.y + 30.0)
    );
    // Done is Enter.
    click(&mut app, pt(60.0, 60.0));
    type_size(&mut app, SizeField::Diameter, "30");
    assert_eq!(
        app.tool_event(Event::Done).ran.as_deref(),
        Some("Draw “Gear 2”")
    );

    // An inch project reads and shows inches.
    let mut project = App::new_project().unwrap();
    project.display_units = Units::Inch;
    let mut app = Harness::from_project(project).app;
    app.prefs_mut().snap.enabled = false;
    app.arm(Tool::Draw(Drawing::Gear));
    type_size(&mut app, SizeField::Bore, "1/4");
    assert_eq!(text_of(&app, SizeField::Bore), "0.25");
    click(&mut app, pt(50.0, 50.0));
    type_size(&mut app, SizeField::Diameter, "2");
    assert_eq!(text_of(&app, SizeField::Diameter), "2");
    app.tool_event(Event::Done);
    let Some(Shape::Gear {
        outside_diameter_mm,
        bore_diameter_mm,
        ..
    }) = last(&app).1.shape
    else {
        panic!("a gear");
    };
    assert!((outside_diameter_mm - 50.8).abs() < 1e-9);
    assert_eq!(bore_diameter_mm, Some(6.35));
}

/// Capability 86: a size the gear cannot have is refused at its field
/// with PureCutCNC's reason. A size out of its own range is refused as
/// it is typed and the option keeps what it was; one that does not fit
/// the gear's diameter is said as the gear is previewed, and the gear is
/// not placed while it stands.
#[test]
fn a_size_the_gear_cannot_have_is_refused_at_its_field() {
    let mut app = armed();
    type_size(&mut app, SizeField::Teeth, "4");
    assert_eq!(
        problem_of(&app, SizeField::Teeth).as_deref(),
        Some("the tooth count must be 6 to 200")
    );
    assert_eq!(text_of(&app, SizeField::Teeth), "24", "the option is kept");
    assert_eq!(app.prefs().drawing.gear.teeth, 24);
    // Text that is no number leaves the option, and says so.
    type_size(&mut app, SizeField::Teeth, "many");
    assert_eq!(
        problem_of(&app, SizeField::Teeth).as_deref(),
        Some("`many` is not a whole number")
    );
    type_size(&mut app, SizeField::Teeth, "24");
    assert_eq!(problem_of(&app, SizeField::Teeth), None);
    type_size(&mut app, SizeField::PressureAngle, "50");
    assert_eq!(
        problem_of(&app, SizeField::PressureAngle).as_deref(),
        Some("the pressure angle must be 10 to 35 degrees")
    );
    type_size(&mut app, SizeField::PressureAngle, "steep");
    assert!(
        problem_of(&app, SizeField::PressureAngle)
            .is_some_and(|why| why.contains("is not an angle"))
    );
    type_size(&mut app, SizeField::PressureAngle, "20");
    assert_eq!(problem_of(&app, SizeField::PressureAngle), None);
    type_size(&mut app, SizeField::WholeDepth, "0");
    assert_eq!(
        problem_of(&app, SizeField::WholeDepth).as_deref(),
        Some("the whole depth must be greater than 0")
    );
    assert_eq!(app.prefs().drawing.gear.whole_depth_mm, None);
    type_size(&mut app, SizeField::WholeDepth, "");
    assert_eq!(problem_of(&app, SizeField::WholeDepth), None);

    // A bore larger than the root circle: taken, and said once the gear
    // has a diameter; the root circle is 40 − 2 × 3.4615 across.
    type_size(&mut app, SizeField::Bore, "35");
    assert_eq!(problem_of(&app, SizeField::Bore), None);
    click(&mut app, pt(60.0, 60.0));
    move_to(&mut app, pt(80.0, 60.0));
    assert_eq!(
        problem_of(&app, SizeField::Bore).as_deref(),
        Some("the bore diameter must be smaller than the root diameter, 33.07")
    );
    assert!(!bar(&app).can_finish);
    // No gear to preview: the outside circle marks where it is.
    assert_eq!(app.draft().outlines.len(), 1);
    assert_eq!(app.draft().outlines[0].vertices().len(), 2);
    let pointer = Pointer::at(pt(80.0, 60.0));
    let reply = app.tool_event(Event::Press(pointer));
    app.tool_event(Event::Release(pointer));
    assert_eq!(reply.ran, None);
    assert_eq!(
        reply.refused.as_deref(),
        Some("the bore diameter must be smaller than the root diameter, 33.07")
    );
    assert!(app.project().instances.is_empty());
    assert_eq!(fields(&app)[0], SizeField::Diameter, "the centre is kept");
    let reply = app.tool_event(Event::Done);
    assert!(reply.ran.is_none() && reply.refused.is_some());

    type_size(&mut app, SizeField::Bore, "");
    assert!(bar(&app).can_finish);
    type_size(&mut app, SizeField::RootFillet, "3");
    assert!(problem_of(&app, SizeField::RootFillet).is_some_and(|why| {
        why.starts_with(
            "the root fillet is too large for the tooth spacing; the largest that fits is ",
        )
    }),);
    // A flat root does not read the fillet: nothing is wrong any more.
    app.tool_event(Event::Option(ToolOption::Root(GearRoot::Flat)));
    assert!(bar(&app).can_finish);
    type_size(&mut app, SizeField::WholeDepth, "25");
    assert_eq!(
        problem_of(&app, SizeField::WholeDepth).as_deref(),
        Some("the whole depth must be smaller than the outside radius")
    );
    type_size(&mut app, SizeField::WholeDepth, "3");
    type_size(&mut app, SizeField::Diameter, "-4");
    assert!(problem_of(&app, SizeField::Diameter).is_some());
    type_size(&mut app, SizeField::Diameter, "40");
    assert!(app.tool_event(Event::Done).ran.is_some());
}

/// The steps back: `Backspace` one step, `Escape` out of the draft and
/// then out of the tool; a gear of no size is not placed; a drag from
/// the centre places the gear as a second click does.
#[test]
fn gear_steps_back() {
    let mut app = armed();
    click(&mut app, pt(60.0, 60.0));
    assert_eq!(fields(&app)[0], SizeField::Diameter);
    app.tool_event(Event::Key(Key::Backspace));
    assert_eq!(&fields(&app)[..2], [SizeField::X, SizeField::Y]);

    click(&mut app, pt(60.0, 60.0));
    assert_eq!(click(&mut app, pt(60.0, 60.0)), None);
    assert_eq!(fields(&app)[0], SizeField::Diameter, "no radius, no gear");
    move_to(&mut app, pt(80.0, 60.0));
    app.tool_event(Event::Key(Key::Escape));
    assert_eq!(app.tool(), Tool::Draw(Drawing::Gear));
    assert_eq!(&fields(&app)[..2], [SizeField::X, SizeField::Y]);
    app.tool_event(Event::Leave);
    assert!(app.draft().outlines.is_empty());
    app.tool_event(Event::Key(Key::Escape));
    assert_eq!(app.tool(), Tool::Select);
    assert!(app.project().instances.is_empty());

    app.arm(Tool::Draw(Drawing::Gear));
    // The Construction switch marks a gear as it does any shape.
    app.tool_event(Event::Option(ToolOption::Construction(true)));
    app.tool_event(Event::Press(Pointer::at(pt(60.0, 60.0))));
    app.tool_event(Event::Move(Pointer::at(pt(60.0, 85.0))));
    let released = app.tool_event(Event::Release(Pointer::at(pt(60.0, 85.0))));
    assert_eq!(released.ran.as_deref(), Some("Draw “Gear 1”"));
    let Some(Shape::Gear {
        outside_diameter_mm,
        ..
    }) = last(&app).1.shape
    else {
        panic!("a gear");
    };
    assert!((outside_diameter_mm - 50.0).abs() < 1e-9);
    assert!(last(&app).0.construction);
}
