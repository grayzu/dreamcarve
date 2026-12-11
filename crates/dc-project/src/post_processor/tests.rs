// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Tests of the post-processor model: the bundled definitions, what a
//! definition file may hold, and switching a project's post-processor.

use super::*;

fn sample() -> PostProcessor {
    PostProcessor {
        id: "sample".into(),
        name: "Sample".into(),
        description: "Every optional part filled".into(),
        vendor: None,
        builtin: false,
        file_extension: "nc".into(),
        coordinate_system: CoordinateSystem {
            x_axis: Axis::X,
            y_axis: Axis::NegY,
            z_axis: Axis::Z,
        },
        number_format: NumberFormat {
            decimal_places: DecimalPlaces { mm: 3, inch: 4 },
            trailing_zeros: false,
            leading_zero: true,
        },
        units: UnitCommands {
            mm_command: Some("G21".into()),
            inch_command: None,
        },
        program: ProgramFormat {
            header: vec!["( {programName} )".into(), "G90".into()],
            operation_header: vec![],
            footer: vec!["M5".into()],
            comment_prefix: "(".into(),
            comment_suffix: ")".into(),
            line_numbers: true,
            line_number_increment: 10,
        },
        work_coordinates: WorkCoordinates {
            select_command: Some("G54".into()),
            machine_command: None,
        },
        motion: Motion {
            rapid_command: "G0".into(),
            linear_command: "G1".into(),
            cw_arc_command: "G2".into(),
            ccw_arc_command: "G3".into(),
            arc_format: ArcFormat::R,
            modal_motion: true,
            arc_interpolation: false,
        },
        feed_speed: FeedSpeed {
            feed_command: "F".into(),
            rpm_command: "S".into(),
            spindle_on_cw: "M3".into(),
            spindle_on_ccw: "M4".into(),
            spindle_off: "M5".into(),
            inline_with_motion: true,
            modal_feed_speed: true,
            spindle_on_dwell: SpindleDwell {
                command: "G4 P{seconds}".into(),
                duration_s: 3.0,
                units: DwellUnits::Seconds,
            },
            spindle_control: SpindleControl::Automatic,
        },
        tool_change: ToolChange {
            commands: vec!["M6 T{toolNumber}".into()],
            stop_spindle_first: true,
            pause_after_change: false,
            pause_command: "M0".into(),
            mode: ToolChangeMode::M6,
            first_tool: FirstToolMode::ToolChange,
            tool_numbers: ToolNumbering::AsNumbered,
            max_tool_number: Some(8),
        },
        use_canned_cycles: false,
        canned_cycles: Some(CannedCycles {
            drill_command: Some("G81".into()),
            drill_with_dwell_command: None,
            peck_drill_command: Some("G83".into()),
            chip_break_drill_command: None,
            peck_step_word: "Q".into(),
            retract_mode: Some(RetractMode::G98),
            cancel_command: "G80".into(),
            reentry_gap_mm: None,
        }),
        coolant: Some(Coolant {
            flood_on_command: "M8".into(),
            mist_on_command: "M7".into(),
            coolant_off_command: "M9".into(),
        }),
        stop: Stop {
            program_end_command: "M30".into(),
        },
    }
}

#[test]
fn spindle_dwell_round_trips() {
    let post = sample();
    let json = serde_json::to_value(&post).unwrap();
    assert_eq!(
        json["feed_speed"]["spindle_on_dwell"],
        serde_json::json!({ "command": "G4 P{seconds}", "duration_s": 3.0, "units": "seconds" })
    );
    let back: PostProcessor = serde_json::from_value(json).unwrap();
    assert_eq!(back, post);
}

/// #117, design spec "Post-processor definitions": the dwell's `P`
/// word is seconds on GRBL, grblHAL and LinuxCNC and milliseconds on
/// UCCNC, so the definition says which. A definition without it is
/// rejected like any missing field (#65).
#[test]
fn dwell_units_round_trip_as_snake_case() {
    let mut post = sample();
    for (units, text) in [
        (DwellUnits::Seconds, "seconds"),
        (DwellUnits::Milliseconds, "milliseconds"),
    ] {
        post.feed_speed.spindle_on_dwell.units = units;
        let json = serde_json::to_value(&post).unwrap();
        assert_eq!(
            json["feed_speed"]["spindle_on_dwell"]["units"], text,
            "{units:?}"
        );
        let back: PostProcessor = serde_json::from_value(json).unwrap();
        assert_eq!(back, post, "{units:?}");
    }
    let mut value = serde_json::to_value(&post).unwrap();
    value["feed_speed"]["spindle_on_dwell"]
        .as_object_mut()
        .unwrap()
        .remove("units");
    let err = serde_json::from_value::<PostProcessor>(value).unwrap_err();
    assert!(err.to_string().contains("units"), "{err}");
}

/// Design spec "Canned cycles": the re-entry gap of a chip-break
/// cycle is a definition fact, `null` where the controller retracts
/// fully, and required like every `Option` field.
#[test]
fn reentry_gap_is_required_and_null_when_unset() {
    let post = sample();
    let json = serde_json::to_value(&post).unwrap();
    assert!(json["canned_cycles"]["reentry_gap_mm"].is_null());
    let mut value = json.clone();
    value["canned_cycles"]["reentry_gap_mm"] = serde_json::json!(0.5);
    let back: PostProcessor = serde_json::from_value(value).unwrap();
    assert!(
        matches!(back.canned_cycles, Some(CannedCycles { reentry_gap_mm: Some(gap), .. })
            if (gap - 0.5).abs() < 1e-12)
    );
    let mut value = json;
    value["canned_cycles"]
        .as_object_mut()
        .unwrap()
        .remove("reentry_gap_mm");
    let err = serde_json::from_value::<PostProcessor>(value).unwrap_err();
    assert!(err.to_string().contains("reentry_gap_mm"), "{err}");
}

/// Whether Drill writes canned cycles is the user's choice per
/// project (functional spec, open question 2: off everywhere), so it
/// is a setting in the reference block and in `default_settings`, and
/// `resolve` carries it onto the definition.
#[test]
fn use_canned_cycles_is_a_project_setting() {
    for definition in bundled_definitions().unwrap() {
        let mut reference = definition.default_ref();
        assert!(!reference.use_canned_cycles, "{}", definition.path);
        assert!(!definition.post_processor().use_canned_cycles);
        reference.use_canned_cycles = true;
        assert!(reference.resolve().unwrap().use_canned_cycles);
        let json = serde_json::to_value(&reference).unwrap();
        assert_eq!(json["use_canned_cycles"], serde_json::json!(true));
    }
    let (_, dialect) = parse_definition(include_str!("../definitions/grblhal/v1.json")).unwrap();
    assert!(
        dialect.get("use_canned_cycles").is_none(),
        "a setting is not part of the dialect"
    );
}

/// How one program with tool changes starts with its first tool is the
/// user's choice per project (format 32), so it is a setting in the
/// reference block and in every version's `default_settings`, where it
/// is `"set_current"`: every program a released version wrote set the
/// first tool with `M61`. `resolve` carries it onto the definition's
/// tool change, and the file writes it in `snake_case`.
#[test]
fn first_tool_is_a_project_setting() {
    for definition in bundled_definitions().unwrap() {
        let mut reference = definition.default_ref();
        assert_eq!(
            reference.first_tool,
            FirstToolMode::SetCurrent,
            "{}",
            definition.path
        );
        assert_eq!(
            definition.post_processor().tool_change.first_tool,
            FirstToolMode::SetCurrent
        );
        reference.first_tool = FirstToolMode::ToolChange;
        assert_eq!(
            reference.resolve().unwrap().tool_change.first_tool,
            FirstToolMode::ToolChange
        );
        let json = serde_json::to_value(&reference).unwrap();
        assert_eq!(json["first_tool"], serde_json::json!("tool_change"));
        let keys: Vec<&String> = json.as_object().unwrap().keys().collect();
        assert_eq!(
            keys[keys.len() - 3..],
            ["first_tool", "tool_numbers", "max_tool_number"],
            "written last, where the migration puts them"
        );
        let back: PostProcessorRef = serde_json::from_value(json).unwrap();
        assert_eq!(back, reference);
    }
    let mut post = sample();
    for (mode, text) in [
        (FirstToolMode::SetCurrent, "set_current"),
        (FirstToolMode::ToolChange, "tool_change"),
    ] {
        post.tool_change.first_tool = mode;
        let json = serde_json::to_value(&post).unwrap();
        assert_eq!(json["tool_change"]["first_tool"], text, "{mode:?}");
        let back: PostProcessor = serde_json::from_value(json).unwrap();
        assert_eq!(back, post, "{mode:?}");
    }
    let (_, dialect) = parse_definition(include_str!("../definitions/grblhal/v4.json")).unwrap();
    assert!(
        dialect["tool_change"].get("first_tool").is_none(),
        "a setting is not part of the dialect"
    );
    // A reference without it, as a version 31 file wrote one, does not
    // read: the migration adds it, never a serde default.
    let mut json = serde_json::to_value(definition_default("grblhal")).unwrap();
    json.as_object_mut().unwrap().shift_remove("first_tool");
    let err = serde_json::from_value::<PostProcessorRef>(json).unwrap_err();
    assert!(err.to_string().contains("first_tool"), "{err}");
}

/// Which `T` numbers a program writes is the user's choice per project
/// (format 32): in cut order for a new project, on every bundled
/// definition, and a limit of none. Both are settings `resolve` carries
/// onto the tool change, written in `snake_case` and `null`, and a
/// switch keeps a changed value on every definition, since all can use
/// it.
#[test]
fn tool_numbers_are_a_project_setting() {
    for definition in bundled_definitions().unwrap() {
        let mut reference = definition.default_ref();
        assert_eq!(reference.tool_numbers, ToolNumbering::InCutOrder);
        assert_eq!(reference.max_tool_number, None);
        let json = serde_json::to_value(&reference).unwrap();
        assert_eq!(json["tool_numbers"], serde_json::json!("in_cut_order"));
        assert_eq!(json["max_tool_number"], Value::Null);
        reference.tool_numbers = ToolNumbering::AsNumbered;
        reference.max_tool_number = Some(8);
        let post = reference.resolve().unwrap();
        assert_eq!(post.tool_change.tool_numbers, ToolNumbering::AsNumbered);
        assert_eq!(post.tool_change.max_tool_number, Some(8));
        let json = serde_json::to_value(&reference).unwrap();
        assert_eq!(json["tool_numbers"], serde_json::json!("as_numbered"));
        assert_eq!(json["max_tool_number"], serde_json::json!(8));
        for id in ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"] {
            let (new, resets) = switch_post(&reference, id).unwrap();
            assert_eq!(new.tool_numbers, ToolNumbering::AsNumbered, "{id}");
            assert_eq!(new.max_tool_number, Some(8), "{id}");
            assert!(
                !resets
                    .iter()
                    .any(|r| r.setting == "tool_numbers" || r.setting == "max_tool_number"),
                "{id}: {resets:?}"
            );
        }
    }
    let mut json = serde_json::to_value(definition_default("grblhal")).unwrap();
    json.as_object_mut()
        .unwrap()
        .shift_remove("max_tool_number");
    let err = serde_json::from_value::<PostProcessorRef>(json).unwrap_err();
    assert!(err.to_string().contains("max_tool_number"), "{err}");
}

/// In cut order, a program with more than one tool numbers them 1, 2, …
/// in the order it first cuts with each, whatever their own numbers, and
/// a tool used again keeps its number; one tool, or each tool's own
/// number, is the tool's `number`, else its place in the list. A tool
/// the project lacks is left out.
#[test]
fn program_tool_numbers_follow_the_setting() {
    let mut project = crate::test_support::sample_project();
    let mut t2 = project.tools[0].clone();
    t2.id = crate::ToolId::new("t2");
    t2.number = Some(55);
    let mut t3 = project.tools[0].clone();
    t3.id = crate::ToolId::new("t3");
    t3.number = None;
    project.tools.push(t2);
    project.tools.push(t3);
    let id = |s: &str| crate::ToolId::new(s);
    let order = [id("t2"), id("t3"), id("t2"), id("t1"), id("nope")];
    assert_eq!(
        program_tool_numbers(&project, ToolNumbering::InCutOrder, &order),
        [(id("t2"), 1), (id("t3"), 2), (id("t1"), 3)]
    );
    assert_eq!(
        program_tool_numbers(&project, ToolNumbering::AsNumbered, &order),
        [(id("t2"), 55), (id("t3"), 3), (id("t1"), 1)]
    );
    for numbering in [ToolNumbering::InCutOrder, ToolNumbering::AsNumbered] {
        assert_eq!(
            program_tool_numbers(&project, numbering, &[id("t2"), id("t2")]),
            [(id("t2"), 55)],
            "{numbering:?}: one tool keeps its own number"
        );
    }
    assert_eq!(own_tool_number(&project, &id("t3")), Some(3));
    assert_eq!(own_tool_number(&project, &id("nope")), None);
}

/// The latest grblHAL reference with its default settings.
fn definition_default(id: &str) -> PostProcessorRef {
    latest_definition(id).unwrap().default_ref()
}

#[test]
fn spindle_control_round_trips_as_snake_case() {
    let mut post = sample();
    for (control, text) in [
        (SpindleControl::Automatic, "automatic"),
        (SpindleControl::Manual, "manual"),
    ] {
        post.feed_speed.spindle_control = control;
        let json = serde_json::to_value(&post).unwrap();
        assert_eq!(json["feed_speed"]["spindle_control"], text, "{control:?}");
        let back: PostProcessor = serde_json::from_value(json).unwrap();
        assert_eq!(back, post, "{control:?}");
    }
}

/// The tool-change mode is a snake_case string in the file.
#[test]
fn tool_change_mode_round_trips_as_snake_case() {
    let mut post = sample();
    for (mode, text) in [
        (ToolChangeMode::SeparatePrograms, "separate_programs"),
        (ToolChangeMode::M6, "m6"),
    ] {
        post.tool_change.mode = mode;
        let json = serde_json::to_value(&post).unwrap();
        assert_eq!(json["tool_change"]["mode"], text, "{mode:?}");
        let back: PostProcessor = serde_json::from_value(json).unwrap();
        assert_eq!(back, post, "{mode:?}");
    }
}

/// A definition without `tool_change.mode` is rejected, like
/// any other missing field.
#[test]
fn missing_tool_change_mode_is_rejected() {
    let mut value = serde_json::to_value(sample()).unwrap();
    value["tool_change"].as_object_mut().unwrap().remove("mode");
    let err = serde_json::from_value::<PostProcessor>(value).unwrap_err();
    assert!(err.to_string().contains("mode"), "{err}");
}

#[test]
fn post_processor_round_trips_through_json() {
    let post = sample();
    let text = serde_json::to_string_pretty(&post).unwrap();
    let back: PostProcessor = serde_json::from_str(&text).unwrap();
    assert_eq!(back, post);
}

#[test]
fn keys_are_snake_case_and_none_serializes_as_null() {
    let value = serde_json::to_value(sample()).unwrap();
    assert_eq!(value["file_extension"], "nc");
    assert_eq!(value["feed_speed"]["spindle_on_cw"], "M3");
    assert_eq!(value["coordinate_system"]["y_axis"], "-Y");
    assert_eq!(value["motion"]["arc_format"], "r");
    assert!(value["vendor"].is_null());
    assert!(value["units"]["inch_command"].is_null());
}

#[test]
fn unknown_field_is_rejected() {
    let mut value = serde_json::to_value(sample()).unwrap();
    value["motion"]["arcInterpolation"] = serde_json::Value::Bool(true);
    let err = serde_json::from_value::<PostProcessor>(value).unwrap_err();
    assert!(err.to_string().contains("arcInterpolation"), "{err}");
}

#[test]
fn missing_field_is_rejected() {
    let mut value = serde_json::to_value(sample()).unwrap();
    value.as_object_mut().unwrap().remove("builtin");
    assert!(serde_json::from_value::<PostProcessor>(value).is_err());
}

#[test]
fn m6_is_found_in_code_not_comments() {
    let mut change = sample().tool_change;
    for (commands, has) in [
        (vec!["M5", "T{toolNumber} M6"], true),
        (vec!["m06 t{toolNumber}"], true),
        (vec!["M5", "M0 ; Tool change: M6"], false),
        (vec!["M0 (M6)"], false),
        (vec!["M61 Q1"], false),
        (vec![], false),
    ] {
        change.commands = commands.iter().map(|&c| c.to_owned()).collect();
        assert_eq!(change.has_m6(), has, "{commands:?}");
    }
}

#[test]
fn decimal_places_accepts_one_number_for_both_units() {
    let places: DecimalPlaces = serde_json::from_str("3").unwrap();
    assert_eq!(places, DecimalPlaces { mm: 3, inch: 3 });
    let text = serde_json::to_string(&places).unwrap();
    assert_eq!(text, r#"{"mm":3,"inch":3}"#);
}

/// One unit in the last place, mm: 0.001 mm at 3 places, 0.0001 in
/// (0.00254 mm) at 4.
#[test]
fn quantum_is_one_unit_in_the_last_place_in_mm() {
    let places = DecimalPlaces { mm: 3, inch: 4 };
    assert!((places.quantum_mm(Units::Mm) - 0.001).abs() < 1e-15);
    assert!((places.quantum_mm(Units::Inch) - 0.002_54).abs() < 1e-15);
}

// A project stores a reference to a bundled definition version
// and the user's settings, not the definition.

/// A current-version project whose `post_processor` is the GRBL
/// reference with the default settings.
const CURRENT_FIXTURE: &str = include_str!("../../tests/fixtures/dcv/v33/sample.dcv");

/// The reference block as the project writes it, keys in order.
const REFERENCE_BLOCK: &str = r#"{
  "id": "grbl",
  "definition_version": 1,
  "file_extension": "nc",
  "spindle_control": "automatic",
  "spindle_on_dwell_s": 3.0,
  "tool_change_mode": "separate_programs",
  "decimal_places": {
    "mm": 3,
    "inch": 4
  },
  "use_canned_cycles": false,
  "first_tool": "set_current",
  "tool_numbers": "as_numbered",
  "max_tool_number": null
}"#;

#[test]
fn project_post_processor_round_trips() {
    let loaded = crate::load(CURRENT_FIXTURE.as_bytes()).unwrap();
    let block = serde_json::to_string_pretty(&loaded.project.post_processor).unwrap();
    assert_eq!(block, REFERENCE_BLOCK);
    assert_eq!(
        crate::save(&loaded.project).unwrap(),
        crate::test_support::at_current_version(CURRENT_FIXTURE)
    );
}

/// `CURRENT_FIXTURE` with `from` replaced by `to`, loaded.
fn load_edited(from: &str, to: &str) -> Result<crate::Loaded, crate::LoadError> {
    assert!(CURRENT_FIXTURE.contains(from), "the fixture has `{from}`");
    crate::load(CURRENT_FIXTURE.replacen(from, to, 1).as_bytes())
}

/// The line and column of the first `needle` in `CURRENT_FIXTURE`.
fn position_of(needle: &str) -> crate::TextPosition {
    let (line, text) = CURRENT_FIXTURE
        .lines()
        .enumerate()
        .find(|(_, text)| text.contains(needle))
        .unwrap();
    let column = text.find(needle).unwrap() + 1;
    crate::TextPosition {
        line: line + 1,
        column,
    }
}

#[test]
fn missing_post_processor_setting_fails_to_load() {
    let err = load_edited("    \"spindle_on_dwell_s\": 3.0,\n", "").unwrap_err();
    let crate::LoadError::Schema { path, at, message } = &err else {
        panic!("a schema error: {err:?}");
    };
    assert_eq!(path, "post_processor", "{err}");
    // Located at the object it is missing from.
    let mut object = position_of("\"post_processor\": {");
    object.column += "\"post_processor\": ".len();
    assert_eq!(*at, Some(object), "{err}");
    assert!(message.contains("spindle_on_dwell_s"), "{err}");
}

#[test]
fn unknown_post_id_fails_to_load() {
    let err = load_edited("\"id\": \"grbl\"", "\"id\": \"fanuc\"").unwrap_err();
    let crate::LoadError::Schema { path, at, message } = &err else {
        panic!("a schema error: {err:?}");
    };
    assert_eq!(path, "post_processor.id", "{err}");
    let value = position_of("\"grbl\",");
    assert_eq!(*at, Some(value), "{err}");
    assert!(message.contains("`fanuc`"), "{err}");
    assert!(
        message.contains("generic, grbl, grblhal, linuxcnc, mach3, uccnc"),
        "{err}"
    );
}

#[test]
fn unknown_definition_version_fails_to_load() {
    let err = load_edited("\"definition_version\": 1", "\"definition_version\": 99").unwrap_err();
    let crate::LoadError::Schema { path, at, message } = &err else {
        panic!("a schema error: {err:?}");
    };
    assert_eq!(path, "post_processor.definition_version", "{err}");
    let mut value = position_of("\"definition_version\": 1");
    value.column += "\"definition_version\": ".len();
    assert_eq!(*at, Some(value), "{err}");
    assert!(message.contains("99"), "{err}");
    assert!(message.contains("`grbl`"), "{err}");
    assert!(message.ends_with("available: 1, 2, 3"), "{err}");
}

/// The definition that `id`.json on main parsed to, before #106, kept as
/// a fixture, plus the fields the schema has gained since with the
/// values the migration gives a file of that time: the dwell
/// in seconds, canned cycles off, no re-entry gap, the first tool set
/// with `M61`.
fn old_embedded(id: &str) -> PostProcessor {
    let text = match id {
        "grblhal" => include_str!("../../tests/fixtures/post/grblhal.json"),
        "grbl" => include_str!("../../tests/fixtures/post/grbl.json"),
        _ => panic!("no fixture for {id}"),
    };
    let mut value: Value = serde_json::from_str(text).unwrap();
    value["feed_speed"]["spindle_on_dwell"]["units"] = Value::from("seconds");
    value["use_canned_cycles"] = Value::from(false);
    value["tool_change"]["first_tool"] = Value::from("set_current");
    // The new-project defaults of format 32; a version 6 file itself
    // migrates to `"as_numbered"`.
    value["tool_change"]["tool_numbers"] = Value::from("in_cut_order");
    value["tool_change"]["max_tool_number"] = Value::Null;
    // Both document `G53` (`definitions/README.md`,
    // "Machine-coordinate moves"); nothing writes it unless a project
    // sets the height.
    value["work_coordinates"]["machine_command"] = Value::from("G53");
    if let Some(cycles) = value["canned_cycles"].as_object_mut() {
        cycles.insert("reentry_gap_mm".into(), Value::Null);
    }
    serde_json::from_value(value).unwrap()
}

/// Version 1 of each definition is today's file with the settings moved
/// out, so it must resolve, with the default settings, to exactly what
/// the file parsed to before: no controller-facing value changed.
#[test]
fn resolve_matches_old_embedded_definition() {
    for id in ["grblhal", "grbl"] {
        let definition = bundled_definition(id, 1).unwrap();
        let resolved = definition.default_ref().resolve().unwrap();
        assert_eq!(resolved, old_embedded(id), "{id}");
    }
}

/// Every bundled version parses, and has the id and path it is listed
/// under.
#[test]
fn bundled_definitions_parse() {
    let bundled = bundled_definitions().unwrap();
    assert_eq!(bundled.len(), SOURCES.len());
    for d in bundled {
        assert_eq!(d.post_processor().id, d.id, "{}", d.path);
        assert_eq!(d.path, format!("{}/v{}.json", d.id, d.version));
    }
}

/// The grblHAL version 1 file with `from` replaced by `to`, parsed.
fn parse_edited(from: &str, to: &str) -> Result<(PostProcessor, Value), String> {
    let text = include_str!("../definitions/grblhal/v1.json");
    assert!(text.contains(from), "the file has `{from}`");
    parse_definition(&text.replacen(from, to, 1))
}

/// A definition leaves the project's settings to `default_settings`:
/// one that sets one itself is invalid, rather than overridden.
#[test]
fn definition_setting_a_project_setting_is_invalid() {
    let err = parse_edited("{\n", "{\n  \"file_extension\": \"tap\",\n").unwrap_err();
    assert!(
        err.contains("`file_extension` is a project setting"),
        "{err}"
    );
}

#[test]
fn definition_default_settings_are_strict() {
    let err = parse_edited("\"tool_change_mode\": \"separate_programs\",\n", "").unwrap_err();
    assert!(err.contains("default_settings.tool_change_mode"), "{err}");
    let err = parse_edited(
        "\"default_settings\": {\n",
        "\"default_settings\": {\n    \"line_numbers\": true,\n",
    )
    .unwrap_err();
    assert!(err.contains("default_settings.line_numbers"), "{err}");
}

// Functional capability 27: `export --post` keeps the settings
// the user changed.

/// The default reference of `id` at `version`.
fn default_at(id: &str, version: u32) -> PostProcessorRef {
    bundled_definition(id, version).unwrap().default_ref()
}

/// The latest version of `id`.
fn latest_version(id: &str) -> u32 {
    latest_definition(id).unwrap().version
}

/// A raised spin-up dwell, the #73 case, survives an upgrade of grblHAL
/// v1 to its latest version, and nothing is reported reset.
#[test]
fn switch_keeps_changed_dwell() {
    let mut old = default_at("grblhal", 1);
    old.spindle_on_dwell_s = 6.0;
    let (new, resets) = switch_post(&old, "grblhal").unwrap();
    assert_eq!(new.definition_version, latest_version("grblhal"));
    assert!(
        (new.spindle_on_dwell_s - 6.0).abs() < 1e-12,
        "{}",
        new.spindle_on_dwell_s
    );
    assert_eq!(resets, []);
}

/// A setting still at the old definition's default follows the new
/// one: grblHAL's `nc` becomes LinuxCNC's `ngc`.
#[test]
fn switch_takes_new_default_for_default_extension() {
    let old = latest_definition("grblhal").unwrap().default_ref();
    assert_eq!(old.file_extension, "nc");
    let (new, resets) = switch_post(&old, "linuxcnc").unwrap();
    assert_eq!(new, latest_definition("linuxcnc").unwrap().default_ref());
    assert_eq!(new.file_extension, "ngc");
    assert_eq!(resets, []);
}

/// An extension the user chose is theirs, whatever the new
/// definition's default.
#[test]
fn switch_keeps_changed_extension() {
    let mut old = latest_definition("grblhal").unwrap().default_ref();
    old.file_extension = "gcode".into();
    for id in ["grblhal", "grbl", "linuxcnc", "mach3", "uccnc", "generic"] {
        let (new, resets) = switch_post(&old, id).unwrap();
        assert_eq!(new.id, id);
        assert_eq!(new.file_extension, "gcode", "{id}");
        assert_eq!(resets, [], "{id}");
    }
}

/// GRBL's tool change has no `M6` (#57), so a grblHAL project's `"m6"`
/// cannot move with it: it is reset to GRBL's default and reported,
/// never kept to fail validation.
#[test]
fn switch_resets_m6_without_m6_line() {
    let mut old = latest_definition("grblhal").unwrap().default_ref();
    old.tool_change_mode = ToolChangeMode::M6;
    let (new, resets) = switch_post(&old, "grbl").unwrap();
    assert_eq!(new.tool_change_mode, ToolChangeMode::SeparatePrograms);
    assert_eq!(
        resets,
        [SettingReset {
            setting: "tool_change_mode",
            from: "\"m6\"".into(),
            to: "\"separate_programs\"".into(),
            reason: ResetReason::NoM6,
        }]
    );
    // grblHAL has M6, so the mode stays on an upgrade.
    let (same, resets) = switch_post(&old, "grblhal").unwrap();
    assert_eq!(same.tool_change_mode, ToolChangeMode::M6);
    assert_eq!(resets, []);
}

/// A first tool started with a tool change needs a tool change, which
/// GRBL, LinuxCNC, Mach3, UCCNC and generic do not have: switching there
/// resets it to `"set_current"` and reports it, as `"m6"` is, never kept
/// to fail validation. On grblHAL it stays, with the mode or without it.
#[test]
fn switch_resets_first_tool_change_without_m6_line() {
    for mode in [ToolChangeMode::M6, ToolChangeMode::SeparatePrograms] {
        let mut old = definition_default("grblhal");
        old.tool_change_mode = mode;
        old.first_tool = FirstToolMode::ToolChange;
        for id in ["grbl", "linuxcnc", "mach3", "uccnc", "generic"] {
            let (new, resets) = switch_post(&old, id).unwrap();
            assert_eq!(new.first_tool, FirstToolMode::SetCurrent, "{id}");
            let first_tool: Vec<&SettingReset> = resets
                .iter()
                .filter(|r| r.setting == "first_tool")
                .collect();
            assert_eq!(
                first_tool,
                [&SettingReset {
                    setting: "first_tool",
                    from: "\"tool_change\"".into(),
                    to: "\"set_current\"".into(),
                    reason: ResetReason::NoM6,
                }],
                "{id} {mode:?}"
            );
        }
        let (same, resets) = switch_post(&old, "grblhal").unwrap();
        assert_eq!(same.first_tool, FirstToolMode::ToolChange, "{mode:?}");
        assert_eq!(same.tool_change_mode, mode);
        assert_eq!(resets, []);
    }
}

/// grblHAL's definition has no canned cycles (#117), so LinuxCNC's
/// `use_canned_cycles: true` is reset to `false` and reported.
#[test]
fn switch_resets_canned_cycles_without_them() {
    let mut old = latest_definition("linuxcnc").unwrap().default_ref();
    old.use_canned_cycles = true;
    let (new, resets) = switch_post(&old, "grblhal").unwrap();
    assert!(!new.use_canned_cycles);
    assert_eq!(
        resets,
        [SettingReset {
            setting: "use_canned_cycles",
            from: "true".into(),
            to: "false".into(),
            reason: ResetReason::NoCannedCycles,
        }]
    );
    // Mach3 has them, so the setting moves there.
    let (mach3, resets) = switch_post(&old, "mach3").unwrap();
    assert!(mach3.use_canned_cycles);
    assert_eq!(resets, []);
}

/// `export --post` with the project's own id, to upgrade the version,
/// changes only the version: from every bundled version, with every
/// setting changed to a value that definition accepts, and with every
/// setting at its default.
#[test]
fn switch_same_id_changes_only_version() {
    for definition in bundled_definitions().unwrap() {
        let post = definition.post_processor();
        let mut changed = definition.default_ref();
        changed.file_extension = "gcode".into();
        changed.spindle_control = SpindleControl::Manual;
        changed.spindle_on_dwell_s = 6.5;
        changed.decimal_places = DecimalPlaces { mm: 2, inch: 3 };
        changed.tool_change_mode = if post.tool_change.has_m6() {
            ToolChangeMode::M6
        } else {
            ToolChangeMode::SeparatePrograms
        };
        changed.use_canned_cycles = post.canned_cycles.is_some();
        changed.first_tool = if post.tool_change.has_m6() {
            FirstToolMode::ToolChange
        } else {
            FirstToolMode::SetCurrent
        };
        changed.tool_numbers = ToolNumbering::AsNumbered;
        changed.max_tool_number = Some(16);
        for old in [definition.default_ref(), changed] {
            let (new, resets) = switch_post(&old, definition.id).unwrap();
            let mut expected = old.clone();
            expected.definition_version = latest_version(definition.id);
            assert_eq!(new, expected, "{}", definition.path);
            assert_eq!(resets, [], "{}", definition.path);
        }
    }
}

/// FNV-1a, 64 bit: enough to notice an edit, which is all the pin is
/// for. It is not a security measure.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// A released definition version never changes: a project that names it
/// must export the same bytes after any upgrade. A change that would
/// change emitted bytes is a new version file (`definitions/README.md`,
/// "Versions"); pin it here when it is added.
#[test]
fn released_definition_versions_are_unchanged() {
    // Re-pinned in #117 when `spindle_on_dwell.units` and
    // `default_settings.use_canned_cycles` reached every version, and
    // in #283 when `work_coordinates.machine_command` did (schema-wide
    // fields; see `definitions/README.md`, "Versions"), and when
    // `default_settings.first_tool` did (format 32). LinuxCNC's
    // were re-pinned in #306, when its `machine_command` became
    // `"G53"`: that writes nothing unless a project sets the machine
    // Z, which both versions refused before.
    const PINNED: [(&str, u64); 16] = [
        ("grblhal/v1.json", 0x057a_2247_af79_0512),
        // The project name no longer opens a comment.
        ("grblhal/v2.json", 0x2129_4fe3_1426_aa2b),
        // The header cancels canned-cycle motion and cutter
        // compensation (`G80`, `G40`).
        ("grblhal/v3.json", 0x070f_4445_11ca_6491),
        // The header cancels scaling (`G50`).
        ("grblhal/v4.json", 0xa829_174a_3bee_d3df),
        ("grbl/v1.json", 0xf200_30ad_7bb1_10b0),
        ("grbl/v2.json", 0xb51b_f133_06fb_14bf),
        ("grbl/v3.json", 0x3a94_ea54_414d_f7e1),
        // Slice 17.
        ("linuxcnc/v1.json", 0x6f34_e3e2_fc7f_f58a),
        // No `G49` in the header.
        ("linuxcnc/v2.json", 0x361e_8dfe_cd32_6b00),
        ("mach3/v1.json", 0x7fe5_34bb_d9e9_0680),
        ("mach3/v2.json", 0x6d81_eb19_3a73_3ade),
        // The header cancels scaling and rotation (`G50`, `G69`).
        ("mach3/v3.json", 0xe774_59e1_d988_858a),
        ("uccnc/v1.json", 0x02bc_92d5_5eb5_9379),
        ("uccnc/v2.json", 0xe2df_692d_6e70_8647),
        ("uccnc/v3.json", 0x9138_df2e_8e8b_74e7),
        ("generic/v1.json", 0x03a8_b4bc_cb62_e767),
    ];
    let bundled = bundled_definitions().unwrap();
    let paths: Vec<&str> = bundled.iter().map(|d| d.path).collect();
    let pinned: Vec<&str> = PINNED.iter().map(|&(path, _)| path).collect();
    assert_eq!(paths, pinned, "every bundled version is pinned");
    for (definition, (path, hash)) in bundled.iter().zip(PINNED) {
        assert_eq!(
            fnv1a(definition.source.as_bytes()),
            hash,
            "{path} changed; add a new version instead"
        );
    }
}
