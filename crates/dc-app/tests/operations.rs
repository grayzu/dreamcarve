// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Slice 10 of phase 4 (#539): the Operations list (functional spec,
//! capability 65; acceptance 72 and 74; `docs/specs/phase-4/design.md`,
//! "Test plan → Operations and editors"). *Add* is partitioned by what the
//! selection can take, as PureCutCNC's `OperationAddMenu.tsx` partitions
//! it (behaviour only); a new operation targets the selection, takes the
//! first project tool that fits and the CLI's defaults; reorder, enable,
//! duplicate and delete are one step each, and delete keeps placed tabs
//! (ADR-0005).

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_app::editor::fields;
use dc_app::operations::{self, Kind, Status};
use dc_app::test_support::Harness;
use dc_app::{Command, Selection, StrKey, Strings};
use dc_project::Depth;
use dc_project::{InstanceId, Operation, OperationId, Project, Tool, ToolId, ToolKind, Units};
use serde_json::Value;

/// `ids` as instance ids.
fn ids(ids: &[&str]) -> Vec<InstanceId> {
    ids.iter().map(|id| InstanceId::new(*id)).collect()
}

/// The coaster as the app's *New from drawing* makes it (no tool, no
/// operation: `with_defaults: false`), with a 6.35 mm end mill added, and
/// the same drawing as `dreamcarve init` writes it.
fn coaster() -> (Project, Project) {
    let post = dc_project::latest_definition("grblhal")
        .unwrap()
        .default_ref();
    let drawing = || {
        let bytes = common::read(&common::repo_root().join("fixtures/coaster.svg"));
        let (import, _) =
            dc_import::import_svg(&bytes, &dc_import::SvgImportOptions::default()).unwrap();
        dc_job::Drawing::Svg(import)
    };
    let app = dc_job::project_from::drawing("coaster", drawing(), post.clone(), Units::Mm, false)
        .unwrap();
    let init = dc_job::project_from::drawing("coaster", drawing(), post, Units::Mm, true).unwrap();
    (app, init)
}

/// An end mill, as the Tool Library would add it.
fn end_mill(id: &str) -> Tool {
    Tool {
        id: ToolId::new(id),
        name: "1/4 end mill".into(),
        vendor: None,
        product_id: None,
        number: None,
        cutter: ToolKind::EndMill,
        diameter_mm: 6.35,
        flutes: 2,
        feed_mm_min: None,
        plunge_mm_min: None,
        rpm: None,
        step_down_mm: None,
        step_over_fraction: None,
    }
}

/// The operation `id` of `harness`'s project.
fn op<'a>(harness: &'a Harness, id: &str) -> &'a Operation {
    harness
        .app
        .project()
        .operations
        .iter()
        .find(|o| o.id().as_str() == id)
        .unwrap_or_else(|| panic!("no operation {id}"))
}

/// Acceptance 72 (capability 65): with the coaster selected, *Add ▸
/// Profile* appends a Profile targeting it with `init`'s Profile defaults
/// (the same record `dreamcarve init` writes, but for its id, name, tool
/// and targets), the project's end mill and the name `Profile 1`, as one
/// undo step that selects it for the editor; a second is `Profile 2`. With
/// nothing selected the menu says to select shapes and offers nothing;
/// with an open path selected, Pocket is below the divider with its
/// reason. A new operation of every kind takes its kind's fitting tool,
/// or none, and no depth of the app's own (S20).
#[test]
fn add_targets_the_selection_with_cli_defaults() {
    let strings = Strings::english();
    let (project, init) = coaster();
    let mut harness = Harness::from_project(project);
    harness
        .run(Command::AddTools(vec![end_mill("t1")]))
        .unwrap();
    let coaster: Vec<InstanceId> = harness
        .app
        .project()
        .instances
        .iter()
        .map(|i| i.id.clone())
        .collect();
    harness.app.select(Selection::Instances(coaster.clone()));

    let menu = operations::add_menu(harness.app.project(), &strings, &coaster, &[]);
    assert_eq!(menu.prompt, None);
    assert!(menu.available.contains(&Kind::Profile), "{menu:?}");
    let command = operations::add(
        harness.app.project(),
        &strings,
        Kind::Profile,
        &coaster,
        &[],
    )
    .expect("the coaster can take a Profile");
    let label = harness.run(command).unwrap();
    assert_eq!(label, "Add “Profile 1”");
    assert_eq!(
        harness.app.history().undo_labels().count(),
        2,
        "one step for the add"
    );

    let Operation::Profile(added) = harness.app.project().operations[0].clone() else {
        panic!("a Profile");
    };
    let Operation::Profile(mut expected) = init.operations[0].clone() else {
        panic!("init writes a Profile");
    };
    expected.name = "Profile 1".into();
    expected.targets.clone_from(&coaster);
    expected.tool = ToolId::new("t1");
    assert_eq!(
        added, expected,
        "init's Profile, the selection, the end mill"
    );
    assert_eq!(
        added.depth.and_then(Depth::mm),
        None,
        "no depth of the app's own (S20)"
    );
    assert_eq!(
        harness.app.editing(),
        Some(&added.id),
        "the new operation is the editor's"
    );

    let again = operations::add(
        harness.app.project(),
        &strings,
        Kind::Profile,
        &coaster,
        &[],
    )
    .unwrap();
    harness.run(again).unwrap();
    assert_eq!(harness.app.project().operations[1].name(), "Profile 2");
    assert_ne!(
        harness.app.project().operations[1].id(),
        harness.app.project().operations[0].id()
    );

    // Nothing selected: one sentence, nothing offered.
    let empty = operations::add_menu(harness.app.project(), &strings, &[], &[]);
    assert_eq!(
        empty.prompt.as_deref(),
        Some(strings.get(StrKey::OperationsAddSelectShapes))
    );
    assert!(empty.available.is_empty());
    assert_eq!(empty.unavailable.len(), Kind::ALL.len());
    assert!(operations::add(harness.app.project(), &strings, Kind::Profile, &[], &[]).is_none());

    // An open path: Pocket is below the divider, with its reason.
    let plaque = common::plaque();
    let squiggle = ids(&["i10"]);
    let menu = operations::add_menu(&plaque, &strings, &squiggle, &[]);
    let (_, reason) = menu
        .unavailable
        .iter()
        .find(|(kind, _)| *kind == Kind::Pocket)
        .expect("an open path cannot take a Pocket");
    assert_eq!(reason.as_deref(), Some("An open path cannot take a Pocket"));
    assert!(operations::add(&plaque, &strings, Kind::Pocket, &squiggle, &[]).is_none());

    // Each kind's tool: the sign has end mills, a V-bit; no drill.
    let sign = common::load_dcv(&common::fixture("sign.dcv"));
    let letters = ids(&["i6"]);
    let tool_of = |kind| {
        operations::new_operation(&sign, &strings, kind, &letters)
            .map(|op| op.tool().as_str().to_owned())
    };
    assert_eq!(tool_of(Kind::VCarve).as_deref(), Some("t4"), "the V-bit");
    assert_eq!(tool_of(Kind::Inlay).as_deref(), Some("t4"), "the V-bit");
    assert_eq!(
        tool_of(Kind::Drill).as_deref(),
        Some("t1"),
        "the first end mill"
    );
    assert_eq!(
        tool_of(Kind::Pocket).as_deref(),
        Some("t1"),
        "the first end mill"
    );
    assert_eq!(
        tool_of(Kind::PhotoVCarve),
        None,
        "the sign has no picture to carve"
    );
    // The plaque has no V-bit: a V-Carve takes none, and validation says so.
    let carve = operations::new_operation(&plaque, &strings, Kind::VCarve, &ids(&["i4"])).unwrap();
    assert_eq!(carve.tool().as_str(), "");
    assert_eq!(operations::fitting_tool(&plaque, Kind::VCarve), None);

    // No kind's new operation has a depth of the app's own (S20).
    for kind in Kind::ALL {
        let Some(new) = operations::new_operation(&sign, &strings, kind, &letters) else {
            continue;
        };
        assert!(new.enabled(), "{kind:?} starts enabled");
        if matches!(kind, Kind::SurfaceRough | Kind::SurfaceFinish) {
            // A surface operation cuts models, and the sign has none
            // (`a_surface_operation_needs_a_model_and_takes_no_tool`).
            assert!(new.targets().is_empty(), "{kind:?} targets models alone");
        } else {
            assert_eq!(
                new.targets(),
                letters.as_slice(),
                "{kind:?} targets the selection"
            );
        }
        let record = fields::record(&new).unwrap();
        for depth in ["depth_mm", "flat_depth_mm", "glue_gap_mm", "plug_depth_mm"] {
            if let Some(value) = fields::get(&record, depth) {
                assert_eq!(value, &Value::Null, "{kind:?}'s {depth} is the user's");
            }
        }
        assert_eq!(new.depth(), None, "{kind:?} has no depth of its own");
    }
}

/// Capability 65 (PureCutCNC's `OperationAddMenu.tsx`, behaviour only):
/// the kinds the selection can take come first, in the list's order, and
/// the rest below the divider each with the reason it cannot: an open path
/// takes no Pocket, V-Carve or Inlay; a shape that is not a circle takes
/// no Drill or Bore; a Photo V-Carve needs a picture. A kind is offered
/// when every selected shape can take it.
#[test]
fn add_menu_partitions_by_eligibility() {
    let strings = Strings::english();
    let plaque = common::plaque();
    let available = |selected: &[&str]| {
        let mut menu = operations::add_menu(&plaque, &strings, &ids(selected), &[]);
        // The plaque has no model, so the two surface kinds are listed
        // last with that reason whatever is selected
        // (`a_surface_operation_needs_a_model_and_takes_no_tool`).
        let surface = |kind: &Kind| matches!(kind, Kind::SurfaceRough | Kind::SurfaceFinish);
        assert!(!menu.available.iter().any(surface));
        assert_eq!(
            menu.unavailable.iter().filter(|(k, _)| surface(k)).count(),
            2
        );
        menu.unavailable.retain(|(kind, _)| !surface(kind));
        menu
    };

    // Circles take every kind with a record.
    let holes = available(&["i5", "i6"]);
    assert_eq!(
        holes.available,
        [
            Kind::Profile,
            Kind::Pocket,
            Kind::Drill,
            Kind::Bore,
            Kind::Engrave,
            Kind::VCarve,
            Kind::Inlay,
        ]
    );
    assert_eq!(
        holes.unavailable,
        [(
            Kind::PhotoVCarve,
            Some("A Photo V-Carve needs a picture".to_owned())
        )]
    );

    // A square is closed but no circle.
    let square = available(&["i4"]);
    assert_eq!(
        square.available,
        [
            Kind::Profile,
            Kind::Pocket,
            Kind::Engrave,
            Kind::VCarve,
            Kind::Inlay,
        ]
    );
    let reasons: Vec<(Kind, Option<String>)> = square.unavailable.clone();
    assert_eq!(
        reasons[..2],
        [
            (Kind::Drill, Some("A Drill needs circles".to_owned())),
            (Kind::Bore, Some("A Bore needs circles".to_owned())),
        ]
    );

    // An open path takes a Profile and an Engrave only.
    let squiggle = available(&["i10"]);
    assert_eq!(squiggle.available, [Kind::Profile, Kind::Engrave]);
    let below: Vec<Kind> = squiggle.unavailable.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        below,
        [
            Kind::Pocket,
            Kind::Drill,
            Kind::Bore,
            Kind::VCarve,
            Kind::Inlay,
            Kind::PhotoVCarve,
        ]
    );
    assert!(squiggle.unavailable.iter().all(|(_, r)| r.is_some()));

    // Mixed: one open path among circles is enough to refuse a Pocket.
    let mixed = available(&["i5", "i10"]);
    assert!(!mixed.available.contains(&Kind::Pocket));
    assert!(!mixed.available.contains(&Kind::Drill));
    assert!(mixed.available.contains(&Kind::Engrave));
}

/// Acceptance 74 (capability 65): dragging the plaque's Bore below its
/// Panel pocket reorders the file's list, one undo step labelled *Reorder
/// operations*, and the programs follow it; dropping a row where it is is
/// no step. Unticking an operation writes `enabled: false`, takes its
/// toolpath off the Viewport's Scene and its runs out of the programs;
/// *Duplicate* copies it below itself with its targets and `(2)` in its
/// name. The list's rows say each operation's kind, tool and state; the
/// eye is view state, not an undo step (acceptance 81).
#[test]
fn reorder_enable_duplicate() {
    let mut harness = Harness::open(&common::plaque_bytes()).unwrap();
    let order = |h: &Harness| -> Vec<String> {
        h.app
            .project()
            .operations
            .iter()
            .map(|o| o.id().as_str().to_owned())
            .collect()
    };
    assert_eq!(order(&harness), ["op3", "op5", "op1", "op2", "op4"]);

    let rows = operations::rows(&harness.app);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].name, "Screw holes");
    assert_eq!(rows[0].kind, Kind::Bore);
    assert_eq!(rows[0].detail, "Bore · 1/8 end mill");
    assert!(
        rows.iter().all(|r| r.status == Status::Generating),
        "{rows:?}"
    );

    let bore = OperationId::new("op3");
    assert!(operations::reorder(harness.app.project(), &bore, 0).is_none());
    let steps = harness.app.history().undo_labels().count();
    harness
        .run(operations::reorder(harness.app.project(), &bore, 2).unwrap())
        .unwrap();
    assert_eq!(order(&harness), ["op5", "op1", "op3", "op2", "op4"]);
    assert_eq!(harness.app.undo_label(), Some("Reorder operations"));
    assert_eq!(harness.app.history().undo_labels().count(), steps + 1);
    let saved = dc_project::load(harness.save().unwrap().as_bytes()).unwrap();
    let file_order: Vec<&str> = saved
        .project
        .operations
        .iter()
        .map(|o| o.id().as_str())
        .collect();
    assert_eq!(file_order, ["op5", "op1", "op3", "op2", "op4"]);
    harness.generate();
    let program_order: Vec<String> = harness
        .programs()
        .iter()
        .flat_map(|p| p.operations.iter().map(|o| o.as_str().to_owned()))
        .collect();
    let at = |id: &str| program_order.iter().position(|o| o == id);
    assert!(
        at("op1").is_some() && at("op3").is_some(),
        "{program_order:?}"
    );
    assert!(
        at("op1") < at("op3"),
        "the programs follow the list: {program_order:?}"
    );

    // Untick: the file holds `enabled: false`; the Scene and the programs drop it.
    harness
        .run(Command::SetOperationEnabled {
            id: OperationId::new("op5"),
            enabled: false,
        })
        .unwrap();
    assert_eq!(
        harness.app.undo_label(),
        Some("Disable “Border and squiggle”")
    );
    assert!(!op(&harness, "op5").enabled());
    let record = fields::record(op(&harness, "op5")).unwrap();
    assert_eq!(fields::get(&record, "enabled"), Some(&Value::Bool(false)));
    assert!(
        !harness
            .app
            .scene()
            .operations()
            .iter()
            .any(|o| o.id.as_str() == "op5"),
        "a disabled operation draws nothing"
    );
    harness.generate();
    assert!(
        harness
            .programs()
            .iter()
            .all(|p| p.operations.iter().all(|o| o.as_str() != "op5")),
        "and is in no program"
    );
    let row = operations::rows(&harness.app)
        .into_iter()
        .find(|r| r.id.as_str() == "op5")
        .unwrap();
    assert!(!row.enabled);

    // Duplicate: below itself, its targets, `(2)`.
    harness
        .run(Command::DuplicateOperation(OperationId::new("op1")))
        .unwrap();
    let ops = &harness.app.project().operations;
    let at = ops.iter().position(|o| o.id().as_str() == "op1").unwrap();
    let copy = &ops[at + 1];
    assert_eq!(copy.name(), "Panel (2)");
    assert_eq!(copy.targets(), op(&harness, "op1").targets());
    assert_eq!(copy.kind(), "pocket");

    // The eye hides a toolpath as view state: no step, not in the file.
    let steps = harness.app.history().undo_labels().count();
    let before = harness.save().unwrap();
    harness.app.toggle_hidden(&OperationId::new("op1"));
    assert!(
        harness
            .app
            .view()
            .hidden_ops
            .contains(&OperationId::new("op1"))
    );
    assert!(
        operations::rows(&harness.app)
            .iter()
            .find(|r| r.id.as_str() == "op1")
            .unwrap()
            .hidden
    );
    assert_eq!(harness.app.history().undo_labels().count(), steps);
    assert_eq!(harness.save().unwrap(), before);
    harness.app.toggle_hidden(&OperationId::new("op1"));
    assert!(harness.app.view().hidden_ops.is_empty());
}

/// Capability 65 and ADR-0005: deleting a Profile removes it and keeps
/// the tabs placed for it, which are the part's; the step undoes. A
/// deleted operation leaves the editor.
#[test]
fn delete_keeps_placed_tabs() {
    let mut harness = Harness::open(&common::plaque_bytes()).unwrap();
    let cut_out = OperationId::new("op4");
    harness
        .run(Command::PlaceTabs {
            op: cut_out.clone(),
        })
        .unwrap();
    let tabs = harness.app.project().tabs.clone();
    assert_eq!(tabs.len(), 4, "the request places four tabs");
    harness.app.edit(Some(cut_out.clone()));
    assert_eq!(harness.app.editing(), Some(&cut_out));

    let label = harness
        .run(Command::DeleteOperation(cut_out.clone()))
        .unwrap();
    assert_eq!(label, "Delete “Cut out”");
    assert!(
        !harness
            .app
            .project()
            .operations
            .iter()
            .any(|o| *o.id() == cut_out)
    );
    assert_eq!(harness.app.project().tabs, tabs, "the placed tabs stay");
    assert_eq!(harness.app.editing(), None, "the editor lets it go");

    harness.app.undo();
    assert!(
        harness
            .app
            .project()
            .operations
            .iter()
            .any(|o| *o.id() == cut_out)
    );
}

/// #685 (functional 68, "The carving kinds' tool pickers"): a new carve
/// takes the first tool its Tool row's picker offers
/// (`editor::offered_tools`, which asks validation), so the two cannot
/// differ. The tapered ball nose test part has no V-bit: a new V-Carve and
/// a new Inlay take its first tapered ball nose, `t2`, where they used to
/// take none; a Photo V-Carve, whose depth follows a V-bit's angle, still
/// finds no tool. With a V-bit ahead of the tapered ball noses, every
/// carve takes the V-bit, and never the end mill before it.
#[test]
fn a_new_carve_takes_the_first_tool_its_picker_offers() {
    let strings = Strings::english();
    let tapered = common::load_dcv(&common::fixture("dc-tbn.dcv"));
    assert!(
        !tapered
            .tools
            .iter()
            .any(|t| matches!(t.cutter, ToolKind::VBit { .. })),
        "the fixture has no V-bit"
    );
    let shapes: Vec<InstanceId> = tapered.instances.iter().map(|i| i.id.clone()).collect();
    for kind in [Kind::VCarve, Kind::Inlay] {
        let new = operations::new_operation(&tapered, &strings, kind, &shapes)
            .expect("a carve of shapes");
        let offered = dc_app::editor::offered_tools(&tapered, &new);
        let first = offered.first().expect("a tapered ball nose is offered");
        assert!(
            matches!(first.cutter, ToolKind::TaperedBallNose { .. }),
            "{kind:?} is offered {first:?} first"
        );
        assert_eq!(new.tool(), &first.id, "{kind:?} takes the first offered");
        assert_eq!(new.tool().as_str(), "t2");
        assert_eq!(
            operations::fitting_tool(&tapered, kind).as_ref(),
            Some(&first.id)
        );
    }
    assert_eq!(
        operations::fitting_tool(&tapered, Kind::PhotoVCarve),
        None,
        "a Photo V-Carve carves with a V-bit alone"
    );

    let mut both = tapered.clone();
    both.tools.insert(
        1,
        Tool {
            id: ToolId::new("t9"),
            ..dc_project::test_support::tool_v_bit_90()
        },
    );
    for kind in [Kind::VCarve, Kind::Inlay, Kind::PhotoVCarve] {
        assert_eq!(
            operations::fitting_tool(&both, kind),
            Some(ToolId::new("t9")),
            "{kind:?}"
        );
    }
}

/// Review feedback, 2026-11-23: an operation whose tool leaves it with
/// nothing to cut says so where it is listed, not only as a warning among
/// the others. Its row reads *Cuts nothing*, carries a warning mark, and
/// leads its messages with the fact; an operation that still cuts some of
/// its shapes, one that is switched off, and one that is still being
/// generated are not marked.
#[test]
fn an_operation_that_cuts_nothing_says_so() {
    use dc_app::operations::{self, Status};
    let mut harness = Harness::open(&common::plaque_bytes()).expect("the plaque opens");
    harness.generate();
    let row = |harness: &Harness, name: &str| {
        operations::rows(&harness.app)
            .into_iter()
            .find(|row| row.name == name)
            .unwrap_or_else(|| panic!("no operation {name}"))
    };
    let recess = row(&harness, "Square recess");
    assert!(!recess.cuts_nothing, "it cuts as the plaque is");
    assert_eq!(recess.detail, "Pocket · 1/4 end mill");

    // A bit far wider than the recess, for the recess alone: the pocket
    // has no room at all.
    let (wide, widened) = {
        let project = harness.app.project();
        let op = project
            .operations
            .iter()
            .find(|op| op.name() == "Square recess")
            .unwrap();
        let tool = project.tools.iter().find(|t| t.id == *op.tool()).unwrap();
        let wide = Tool {
            id: ToolId::new("t9"),
            name: "wide".to_owned(),
            number: Some(9),
            diameter_mm: 40.0,
            ..tool.clone()
        };
        let Operation::Pocket(pocket) = op else {
            panic!("a pocket");
        };
        let mut pocket = pocket.clone();
        pocket.tool = wide.id.clone();
        (wide, Operation::Pocket(pocket))
    };
    harness
        .run(Command::AddTools(vec![wide]))
        .expect("the tool");
    harness
        .run(Command::UpdateOperation(widened))
        .expect("the recess takes it");
    // Until it is generated again nothing is known of it.
    assert!(!row(&harness, "Square recess").cuts_nothing);
    harness.generate();
    let recess = row(&harness, "Square recess");
    assert!(recess.cuts_nothing, "{:?}", harness.warnings());
    assert_eq!(recess.detail, "Cuts nothing · wide");
    assert!(matches!(recess.status, Status::Warnings(n) if n >= 1));
    assert_eq!(
        recess.messages.first().map(String::as_str),
        Some("This operation cuts nothing with this tool.")
    );
    assert!(
        recess.messages.len() >= 2,
        "then why: {:?}",
        recess.messages
    );
    assert!(operations::cuts_nothing(&harness.app, &recess.id));
    // The outline is cut all the same, wide bit or not.
    assert!(!row(&harness, "Cut out").cuts_nothing);

    // Switched off, it is not cut at all, which is not the same thing.
    harness
        .run(Command::SetOperationEnabled {
            id: recess.id.clone(),
            enabled: false,
        })
        .expect("switched off");
    harness.generate();
    assert!(!row(&harness, "Square recess").cuts_nothing);
}

/// From the testers of 0.6.0-alpha.1 (phase 5 design, "cuts nothing"): an
/// operation that an error stops while it is generated is marked with
/// the error, never as cutting nothing with its tool. The sign's
/// Background V-Carve without its flat depth and clearing would carve
/// deeper than its V-bit's cone (the Countersinks that start on its
/// floor switched off): generation refuses it, its result has
/// no runs, and an empty list of runs is no proof that the tool cuts
/// nothing.
#[test]
fn an_operation_an_error_stops_is_not_said_to_cut_nothing() {
    let bytes = std::fs::read(common::fixture("sign.dcv")).unwrap();
    let mut harness = Harness::open(&bytes).expect("the sign opens");
    let id = OperationId::new("op2");
    let Some(Operation::VCarve(carve)) = harness
        .app
        .project()
        .operations
        .iter()
        .find(|op| *op.id() == id)
        .cloned()
    else {
        panic!("the sign's Background is a V-Carve");
    };
    let mut carve = carve.clone();
    carve.flat_depth_mm = None;
    carve.clearing.clear();
    harness
        .run(Command::UpdateOperation(Operation::VCarve(carve)))
        .expect("the Background takes it");
    // The Countersinks start on the Background's flat floor: switched
    // off, so validation passes and the Background is generated.
    harness
        .run(Command::SetOperationEnabled {
            id: OperationId::new("op5"),
            enabled: false,
        })
        .expect("switched off");
    harness.generate();
    let result = harness.app.generation().result(&id).expect("generated");
    assert!(result.findings.has_errors(), "generation refused it");
    assert!(result.runs.is_empty());
    let row = operations::rows(&harness.app)
        .into_iter()
        .find(|row| row.id == id)
        .unwrap();
    assert_eq!(row.status, Status::Error);
    assert!(!row.cuts_nothing, "{:?}", row.messages);
    assert!(!operations::cuts_nothing(&harness.app, &id));
    assert_ne!(
        row.messages.first().map(String::as_str),
        Some("This operation cuts nothing with this tool.")
    );
}

/// From the testers of 0.6.0-alpha.1: a new V-Carve whose V-bit has no
/// stepover starts with a Floor stepover of 10 %, in the field, where it
/// used to be unset and an error until typed; one whose V-bit has a
/// stepover leaves the field empty, so it takes the tool's as before.
#[test]
fn a_new_v_carve_starts_with_a_floor_stepover_when_its_bit_has_none() {
    let bytes = std::fs::read(common::fixture("sign.dcv")).unwrap();
    let mut project = dc_project::load(&bytes).unwrap().project;
    let strings = Strings::default();
    let targets = [InstanceId::new("i2")];
    let floor = |project: &Project| match operations::new_operation(
        project,
        &strings,
        Kind::VCarve,
        &targets,
    ) {
        Some(Operation::VCarve(carve)) => carve.step_over_fraction,
        other => panic!("a V-Carve: {other:?}"),
    };
    let bit = |project: &mut Project| {
        project
            .tools
            .iter_mut()
            .find(|t| t.id == ToolId::new("t4"))
            .expect("the sign's V-bit")
            .step_over_fraction
            .take()
    };
    assert_eq!(bit(&mut project.clone()), Some(0.4));
    assert_eq!(floor(&project), None, "the V-bit's 40 % stands");
    bit(&mut project);
    assert_eq!(floor(&project), Some(operations::V_CARVE_FLOOR_STEP_OVER));
    assert!((operations::V_CARVE_FLOOR_STEP_OVER - 0.1).abs() < 1e-12);
}

/// From the testers of 0.6.0-alpha.1: a shape clicked on the Operations
/// step brings the editor to an operation that cuts it. The one open
/// stays when it cuts the shape; else the first in cut order that does;
/// and none, the editor closed, when nothing cuts it.
#[test]
fn a_shape_clicked_shows_an_operation_that_cuts_it() {
    let project = dc_project::load(&common::plaque_bytes()).unwrap().project;
    let square = InstanceId::new("i4");
    let cutting: Vec<OperationId> = project
        .operations
        .iter()
        .filter(|op| op.targets().contains(&square))
        .map(|op| op.id().clone())
        .collect();
    let first = cutting.first().expect("the plaque cuts its square").clone();
    let other = project
        .operations
        .iter()
        .find(|op| !op.targets().contains(&square))
        .expect("an operation that leaves the square alone")
        .id()
        .clone();
    assert_eq!(
        operations::shown_for_shape(&project, Some(&other), &square),
        Some(first.clone()),
        "away from the open operation that does not cut it"
    );
    assert_eq!(
        operations::shown_for_shape(&project, None, &square),
        Some(first.clone())
    );
    for open in &cutting {
        assert_eq!(
            operations::shown_for_shape(&project, Some(open), &square),
            Some(open.clone()),
            "the open one stays when it cuts the shape"
        );
    }
    let mut uncut = project.clone();
    for op in &mut uncut.operations {
        let targets: Vec<InstanceId> = op
            .targets()
            .iter()
            .filter(|t| **t != square)
            .cloned()
            .collect();
        if let Operation::Profile(p) = op {
            p.targets = targets;
        } else if let Operation::Pocket(p) = op {
            p.targets = targets;
        } else if let Operation::Drill(p) = op {
            p.targets = targets;
        } else if let Operation::Engrave(p) = op {
            p.targets = targets;
        }
    }
    assert_eq!(
        operations::shown_for_shape(&uncut, Some(&first), &square),
        None,
        "nothing cuts it: the editor closes"
    );
}

/// Phase 7, slice 12 (capabilities 143, 144 and 150): the two surface
/// kinds are in the Add menu after the others. A project with no model
/// lists each with that reason, whatever is selected; a project with a
/// model offers both, with nothing selected too. A new one has the
/// settings of its capability's table, targets the selected models (not
/// the shapes selected with them), or the project's only model, or none
/// when there are several to choose from, and takes **no tool**, though
/// the project has tools it could cut with: its feeds and its spacing
/// follow from the tool, so the user picks it.
#[test]
fn a_surface_operation_needs_a_model_and_takes_no_tool() {
    use dc_project::test_support::relief_project;
    use dc_project::{Boundary, FinishStrategy};
    let strings = Strings::english();
    assert_eq!(
        Kind::ALL[8..],
        [Kind::SurfaceRough, Kind::SurfaceFinish],
        "the last two of the menu"
    );

    let plaque = common::plaque();
    for selected in [ids(&[]), ids(&["i4"])] {
        let menu = operations::add_menu(&plaque, &strings, &selected, &[]);
        let reasons: Vec<(Kind, Option<&str>)> = menu
            .unavailable
            .iter()
            .filter(|(kind, _)| matches!(kind, Kind::SurfaceRough | Kind::SurfaceFinish))
            .map(|(kind, reason)| (*kind, reason.as_deref()))
            .collect();
        assert_eq!(
            reasons,
            [
                (Kind::SurfaceRough, Some("A Surface Rough needs a model")),
                (Kind::SurfaceFinish, Some("A Surface Finish needs a model")),
            ]
        );
        assert!(operations::add(&plaque, &strings, Kind::SurfaceRough, &selected, &[]).is_none());
    }

    // The relief: a rectangle `i1` and two models, `i2` and `i3`.
    let mut relief = relief_project();
    relief.operations.clear();
    for selected in [ids(&[]), ids(&["i1"]), ids(&["i2"])] {
        let menu = operations::add_menu(&relief, &strings, &selected, &[]);
        for kind in [Kind::SurfaceRough, Kind::SurfaceFinish] {
            assert!(menu.available.contains(&kind), "{kind:?} with {selected:?}");
        }
    }
    let new = |project: &Project, kind, selected: &[&str]| {
        let command = operations::add(project, &strings, kind, &ids(selected), &[])
            .expect("offered with a model");
        let Command::AddOperation(op) = command else {
            panic!("an AddOperation");
        };
        op
    };
    // The selected models, and not the shape selected with them.
    let rough = new(&relief, Kind::SurfaceRough, &["i1", "i3"]);
    assert_eq!(rough.targets(), ids(&["i3"]).as_slice());
    assert_eq!(rough.name(), "Surface Rough 1");
    // Two models and none selected: the user says which.
    assert!(new(&relief, Kind::SurfaceFinish, &[]).targets().is_empty());
    assert!(
        new(&relief, Kind::SurfaceFinish, &["i1"])
            .targets()
            .is_empty()
    );
    // One model: that one.
    let mut one = relief.clone();
    one.instances
        .retain(|instance| instance.id.as_str() != "i3");
    assert_eq!(
        new(&one, Kind::SurfaceFinish, &[]).targets(),
        ids(&["i2"]).as_slice()
    );

    // No tool, with an end mill and a ball nose in the project.
    assert_eq!(operations::fitting_tool(&relief, Kind::SurfaceRough), None);
    assert_eq!(operations::fitting_tool(&relief, Kind::SurfaceFinish), None);
    let Operation::SurfaceRough(rough) = rough else {
        panic!("a Surface Rough");
    };
    assert_eq!(rough.tool.as_str(), "");
    assert_eq!(rough.boundary, Boundary::ToModelEdge);
    assert_eq!((rough.leave_radial_mm, rough.leave_axial_mm), (0.0, 0.0));
    let Operation::SurfaceFinish(finish) = new(&relief, Kind::SurfaceFinish, &["i2"]) else {
        panic!("a Surface Finish");
    };
    assert_eq!(finish.tool.as_str(), "");
    assert_eq!(finish.strategy, FinishStrategy::Parallel);
    assert_eq!(finish.boundary, Boundary::ToModelEdge);
    assert_eq!(finish.cleanup, None);
    assert!(finish.adaptive, "on by default, for Waterline");
    // Its picker lists what it cuts with, and nothing else.
    let offered = |op: &Operation| -> Vec<String> {
        dc_app::editor::offered_tools(&relief, op)
            .iter()
            .map(|tool| tool.id.as_str().to_owned())
            .collect()
    };
    assert_eq!(
        offered(&Operation::SurfaceRough(rough.clone())),
        ["t1", "t2"]
    );
    assert_eq!(offered(&Operation::SurfaceFinish(finish)), ["t1", "t2"]);

    // The Design Tree's *Add to* takes a model for it, and passes a
    // drawn shape by, as it passes construction geometry by.
    let rough = Operation::SurfaceRough(rough);
    let add_to = |selected: &[&str]| {
        dc_app::tree::target_command(
            &relief,
            &rough,
            dc_app::tree::MenuItem::AddTo,
            &ids(selected),
        )
        .unwrap()
    };
    assert_eq!(add_to(&["i1"]), None, "a rectangle is no model");
    let Some(Command::UpdateOperation(with)) = add_to(&["i1", "i2"]) else {
        panic!("the model is added");
    };
    assert_eq!(with.targets(), ids(&["i3", "i2"]).as_slice());
    // And the model is the gate for every other way in.
    let refused = dc_app::editor::surface::accepts(&relief, &strings, &rough, &ids(&["i2", "i1"]))
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "`targets` cannot be set: “Rectangle 1” is not a model: a surface operation cuts models. Name a shape in its Boundary instead."
    );
    assert!(dc_app::editor::surface::accepts(&relief, &strings, &rough, &ids(&["i2"])).is_ok());
}

/// The maintainer's testing (2026-11-29): an outline that crosses itself
/// says where, not only in words. The error is about the shape, so its
/// row selects it, and it is at the crossing, which the Viewport marks
/// (`warnings::fault_points`) and the row frames when clicked.
#[test]
fn a_crossing_outline_is_located_where_it_crosses() {
    let mut harness = Harness::open(&common::plaque_bytes()).expect("the plaque opens");
    let tie = dc_app::command::NewShape {
        name: "bow tie".to_owned(),
        shape: None,
        profiles: vec![dc_geometry::Polyline::new(
            // Lopsided, so it encloses some area: the two sides cross at
            // (44, 32).
            [(20.0, 20.0), (60.0, 40.0), (60.0, 20.0), (20.0, 50.0)]
                .into_iter()
                .map(|(x, y)| dc_geometry::Vertex::line(x, y))
                .collect(),
            true,
        )],
        transform: dc_geometry::Transform::IDENTITY,
        construction: false,
        group: None,
    };
    harness.run(Command::AddShapes(vec![tie])).expect("added");
    let tie = harness.app.project().instances.last().unwrap().id.clone();
    let strings = Strings::default();
    let profile = operations::new_operation(
        harness.app.project(),
        &strings,
        Kind::Profile,
        std::slice::from_ref(&tie),
    )
    .expect("a Profile");
    let mut profile = profile;
    if let Operation::Profile(p) = &mut profile {
        p.depth = Some(Depth::Mm(3.0));
        // The plaque's 1/4 end mill: its `Set me` would stop the job.
        p.tool = ToolId::new("t2");
    }
    harness
        .run(Command::AddOperation(profile))
        .expect("its Profile");
    harness.generate();
    let error = harness
        .app
        .findings()
        .errors
        .iter()
        .find(|f| f.message.contains("crosses itself"))
        .unwrap_or_else(|| panic!("the crossing is an error: {:?}", harness.warnings()))
        .clone();
    assert_eq!(error.shape.map(|s| s.instance), Some(tie));
    let at = error.at_mm.expect("at a point");
    assert!(
        (at.x - 44.0).abs() < 1e-6 && (at.y - 32.0).abs() < 1e-6,
        "{at:?}"
    );
    assert!(
        error.message.contains("Shape ▸ Repair Outline"),
        "the message names the fix: {}",
        error.message
    );
    assert_eq!(dc_app::warnings::fault_points(&harness.app), [at]);
}

/// Capability 145 (the maintainer's decision of 2026-12-06): both
/// surface operations offer the four boundaries, *To the model's edge*
/// first, and the old default under the name that says what it does.
/// Each is the file's own word, and the help says of each how deep it
/// cuts outside the model's outline.
#[test]
fn the_boundary_offers_four_choices_the_models_edge_first() {
    let strings = Strings::english();
    for kind in [Kind::SurfaceRough, Kind::SurfaceFinish] {
        let row = fields::table(kind)
            .iter()
            .find(|row| row.key == "boundary")
            .expect("a Boundary row");
        let dc_app::editor::FieldKind::Choice(options) = row.kind else {
            panic!("the Boundary is a choice");
        };
        let offered: Vec<(&str, &str)> = options
            .iter()
            .map(|option| (strings.get(option.label), option.tag))
            .collect();
        assert_eq!(
            offered,
            [
                ("To the model's edge", "to_model_edge"),
                ("Around the model, down to its base", "around_model"),
                ("The whole stock", "whole_stock"),
                ("Inside shapes", "shapes"),
            ]
        );
        let help = strings.get(row.help);
        for said in [
            "To the model's edge:",
            "no lower than the model's rim",
            "Around the model, down to its base:",
            "The whole stock:",
            "Inside shapes:",
        ] {
            assert!(help.contains(said), "the help lacks {said:?}: {help}");
        }
    }
    // The file's word for each is one the project reads.
    for tag in ["to_model_edge", "around_model", "whole_stock"] {
        let boundary: dc_project::Boundary = serde_json::from_value(Value::from(tag)).expect(tag);
        assert_eq!(serde_json::to_value(&boundary).unwrap(), Value::from(tag));
    }
}

/// Rest roughing (`docs/specs/phase-7/rest-rough.md`, capability 225):
/// *Add rest rough* offers the end mills and ball noses, those smaller
/// than the rough's first, and makes the rest rough in one step: right
/// after the rough, named after it, every setting copied, resting on it,
/// by area, with the tool chosen. Undo removes it.
#[test]
fn add_rest_rough_is_one_step_after_the_rough() {
    let relief = dc_project::test_support::relief_project();
    let Some(Operation::SurfaceRough(rough)) = relief
        .operations
        .iter()
        .find(|o| o.id().as_str() == "o2")
        .cloned()
    else {
        panic!("the relief has its rough o2");
    };
    // The relief's 6.35 mm end mill roughs; its 3.175 mm ball nose is
    // smaller, and listed first.
    let offered: Vec<String> = operations::rest_rough_tools(&relief, &rough.id)
        .into_iter()
        .map(|(id, _)| id.as_str().to_owned())
        .collect();
    assert_eq!(offered, ["t2", "t1"]);
    assert!(operations::rest_rough_tools(&relief, &OperationId::new("o1")).is_empty());
    let mut h = Harness::from_project(relief.clone());
    h.run(Command::AddRestRough {
        of: rough.id.clone(),
        tool: ToolId::new("t2"),
    })
    .unwrap();
    assert_eq!(h.app.undo_label(), Some("Add rest rough of “Rough”"));
    let project = h.app.project();
    let at = project
        .operations
        .iter()
        .position(|o| o.id() == &rough.id)
        .unwrap();
    let Some(Operation::SurfaceRough(rest)) = project.operations.get(at + 1) else {
        panic!("the rest rough is right after the rough");
    };
    assert_eq!(rest.name, "Rough rest");
    assert_eq!(rest.rest_of, Some(rough.id.clone()));
    assert_eq!(rest.tool, ToolId::new("t2"));
    assert_eq!(rest.order, dc_project::SurfaceOrder::ByArea);
    assert_eq!(rest.twin, None);
    assert_ne!(rest.id, rough.id);
    assert_eq!(
        dc_project::SurfaceRoughOp {
            id: rough.id.clone(),
            name: rough.name.clone(),
            tool: rough.tool.clone(),
            rest_of: None,
            order: rough.order,
            ..rest.clone()
        },
        rough,
        "every other setting copied"
    );
    assert_eq!(project.operations.len(), relief.operations.len() + 1);
    h.app.undo();
    assert_eq!(h.app.project(), &relief, "one step");
}

/// Rest roughing meets two sides and model tabs (rest-rough spec,
/// capabilities 225 and 230; twins-and-through, capabilities 233–237):
/// *Add rest rough* on a rough that has a twin makes the rest on the
/// rough's side, with no twin, and leaves the twin, the model's tabs,
/// its Tabs group and the Design Tree's tab rows as they were; the
/// tree's hover lists the rest with the rough. Copied across, the rest's
/// twin rests on the rough's twin.
#[test]
fn add_rest_rough_in_a_two_sided_project_with_twins_and_tabs() {
    let base = dc_project::test_support::two_sided_project();
    let mut h = Harness::from_project(base);
    h.run(Command::CopyToOtherSide {
        id: OperationId::new("o2"),
        linked: true,
    })
    .unwrap();
    let before = h.app.project().clone();
    let rough_twin = before
        .operations
        .iter()
        .find_map(|o| match o {
            Operation::SurfaceRough(r)
                if r.twin.as_ref().map(OperationId::as_str) == Some("o2") =>
            {
                Some(r.id.clone())
            }
            _ => None,
        })
        .expect("o2's twin on the bottom");
    let ball = InstanceId::new("i1");
    let group_before = dc_app::model_tabs::group(&h.app, &ball).expect("a Tabs group");
    let tree_before = dc_app::tree::Tree::build(&before);

    h.run(Command::AddRestRough {
        of: OperationId::new("o2"),
        tool: ToolId::new("t2"),
    })
    .unwrap();
    let project = h.app.project().clone();
    let at = project
        .operations
        .iter()
        .position(|o| o.id().as_str() == "o2")
        .unwrap();
    let Some(Operation::SurfaceRough(rest)) = project.operations.get(at + 1).cloned() else {
        panic!("the rest rough is right after the rough");
    };
    assert_eq!(rest.face, dc_project::Face::Top);
    assert_eq!(rest.twin, None);
    assert_eq!(rest.rest_of, Some(OperationId::new("o2")));
    let twin_of = |p: &Project, id: &OperationId| {
        p.operations
            .iter()
            .find(|o| o.id() == id)
            .cloned()
            .expect("present")
    };
    assert_eq!(
        twin_of(&project, &rough_twin),
        twin_of(&before, &rough_twin),
        "the rough's twin is not changed"
    );
    assert_eq!(project.model_tabs, before.model_tabs);
    assert_eq!(
        dc_app::model_tabs::group(&h.app, &ball).expect("a Tabs group"),
        group_before
    );
    let tree = dc_app::tree::Tree::build(&project);
    assert_eq!(tree.tabs, tree_before.tabs);
    let hover: Vec<&str> = tree
        .shape(&ball)
        .expect("the ball's row")
        .operations
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    assert!(hover.contains(&rest.id.as_str()), "{hover:?}");
    assert!(hover.contains(&"o2"), "{hover:?}");
    assert!(
        dc_project::validate(&project)
            .iter()
            .all(|p| p.severity() != dc_project::Severity::Error),
        "{:?}",
        dc_project::validate(&project)
    );

    h.run(Command::CopyToOtherSide {
        id: rest.id.clone(),
        linked: true,
    })
    .unwrap();
    let copied = h.app.project();
    let Some(Operation::SurfaceRough(rest_twin)) = copied
        .operations
        .iter()
        .find(|o| matches!(o, Operation::SurfaceRough(r) if r.twin.as_ref() == Some(&rest.id)))
        .cloned()
    else {
        panic!("the rest's twin");
    };
    assert_eq!(rest_twin.face, dc_project::Face::Bottom);
    assert_eq!(rest_twin.rest_of, Some(rough_twin));
}
