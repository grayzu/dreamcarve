// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/components/cam/operationFields.test.ts

//! Slice 10 of phase 4 (#539): the operation editor's table
//! (`docs/specs/phase-4/design.md`, "Architecture → The editors"; functional
//! spec, capabilities 66 and 68, acceptance 73). The shape is upstream's
//! `operationFields.test.ts`: the table is the only place a field's group
//! and order are decided, so these tests check the structural claims that
//! rest on it (every row in a declared group, the groups in one fixed
//! order, every row reachable, no kind without a group), and then the
//! claim upstream could not make, since its table names fields rather than
//! file paths: the table is the record. Every leaf of every record a kind
//! can hold has a row, every row is a path of some record, and each row
//! set through the editor's own path survives a save and a load as the CLI
//! reads it.
//!
//! What changed in the port: upstream's kinds, passes and trochoidal
//! fields do not exist here, and its `appliesTo` predicates become "the
//! row's key path is in the record" (with a predicate only where the file
//! keeps a value the generator ignores). Its exhaustive enumeration of
//! operation shapes becomes a closure over the table's own choices and
//! switches, from each kind's new operation and every committed fixture's
//! operations.
//!
//! Slice 11 (#540) completes the Profile, Pocket and Engrave rows: the tab
//! request's settings, `rest_of` (earlier Pockets only), and the start
//! point clicked on the Viewport.
//!
//! Slice 12 (#541) completes the Drill and the Bore: the Drill's cycle and
//! each cycle's rows (a peck's retract is a variant inside a variant, so
//! the closure of records follows a choice's own choices), the
//! countersink's depth, derived and shown, never typed (S18), and the
//! generator's warnings about a target the kind cannot cut, under the
//! Targets group.
//!
//! Slice 14 (#543) completes the Inlay: its values once, the Male board
//! and Cut-out groups (capability 68a, which add two groups to capability
//! 66's nine for the Inlay alone), the derived line under Depth and the
//! base under the band, both computed from `dc-project`'s own rules.
//!
//! Slice 26 (#618, the review redesign): the name is the editor's header
//! and *enabled* the list's, so no row edits either; each kind's Setup
//! rows lead its table; every other group is closed by default with a
//! one-line summary of its values, and a group holding a located error or
//! warning opens. The tests named `fields::…` and `summary::…` are the
//! issue's.
//!
//! Slice 15 (#544) completes the Photo V-Carve: its picture, chosen from
//! the project's pictures in the targets' place, and its own rows
//! (capability 68's last line). Its record has no targets, so *Add ▸ Photo
//! V-Carve* needs a picture, not shapes.

#![allow(
    clippy::panic,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "test code reports failure by panicking"
)]

mod common;

use dc_project::Depth;
use std::collections::BTreeSet;

use dc_app::editor::{self, FieldKind, Group, clearing};
use dc_app::operations::{self, Kind};
use dc_app::{Command, StrKey, Strings};
use dc_job::Tier;
use dc_project::{
    DrillCycle, DrillOp, Entry, Operation, OperationId, PeckRetract, Project, ToolKind, Units,
};
use serde_json::Value;

/// The leaves of each kind's records that have no row yet (an entry holds
/// the paths under it too), with the slice that adds them. A slice adding a kind's rows deletes its entries here,
/// which turns its kind's check on: from then on every leaf of that kind
/// must have a row. An entry that gains a row fails the test until it is
/// deleted, so the list can only shrink.
fn still_to_come(kind: Kind) -> &'static [&'static str] {
    match kind {
        // Complete in slice 10 (#539) and slice 11 (#540).
        Kind::Profile | Kind::Pocket | Kind::Engrave => &[],
        // Complete in slice 12 (#541).
        Kind::Drill | Kind::Bore => &[],
        // Complete in slice 13 (#542); *On the model's surface* (format
        // 34) has its row since the carved-inlay addendum's slice 58.
        Kind::VCarve => &[],
        // Complete in slice 14 (#543); its drawn boundary (format 26,
        // #449, #602) has its row since the phase's audit (worklog E6),
        // and *On the model's surface* (format 34) since slice 58.
        Kind::Inlay => &[],
        // Complete in slice 15 (#544).
        Kind::PhotoVCarve => &[],
        // Complete in phase 7's slice 12.
        Kind::SurfaceRough | Kind::SurfaceFinish => &[],
    }
}

/// The rows of a Surface Finish that no record reaches yet, because the
/// cutting they set is not built (`editor::surface::BUILT`): Waterline's
/// Step-down and Adaptive, the slope range, the cleanup after roughing.
/// Their rows are in the table, behind the flags; the slice that sets a
/// flag takes its rows out of this list by doing so, and from then on
/// each must be reached like any other.
fn not_built(kind: Kind) -> Vec<&'static str> {
    let built = editor::surface::BUILT;
    let mut rows = Vec::new();
    if kind == Kind::SurfaceFinish {
        if !built.waterline {
            rows.extend(["step_down_mm", "adaptive"]);
        }
        if !built.slope_range {
            rows.extend(["slope_min_deg", "slope_max_deg"]);
        }
        if !built.cleanup {
            rows.extend(["cleanup", "cleanup.walls", "cleanup.floors"]);
        }
    }
    rows
}

/// A project with every kind's tools and targets: the phase 3 sign (end
/// mills, a V-bit, circles, letters) with an open path of the plaque's.
fn project() -> Project {
    common::load_dcv(&common::fixture("sign.dcv"))
}

/// [`project`] with one picture, `b1`: what *Add ▸ Photo V-Carve* needs
/// before it offers one.
fn pictured() -> Project {
    let mut project = project();
    project
        .bitmaps
        .push(dc_project::test_support::sample_bitmap());
    project
}

/// Every committed project's operations, and each kind's new operation on
/// [`pictured`]: the records the table is checked against.
fn seeds() -> Vec<Operation> {
    let strings = Strings::english();
    let base = pictured();
    let targets: Vec<_> = base.instances.iter().map(|i| i.id.clone()).collect();
    let mut seeds: Vec<Operation> = Kind::ALL
        .into_iter()
        .filter_map(|kind| operations::new_operation(&base, &strings, kind, &targets))
        .collect();
    assert_eq!(
        seeds.len(),
        Kind::ALL.len(),
        "every kind has a new operation"
    );
    for (_, path) in common::quick_start_projects()
        .into_iter()
        .chain(common::golden_projects())
    {
        seeds.extend(common::load_dcv(&path).operations);
    }
    // A rest rough (rest-rough functional spec, capability 225), whose
    // Rest of row no committed project reaches.
    if let Some(Operation::SurfaceRough(rough)) = seeds
        .iter()
        .find(|s| matches!(s, Operation::SurfaceRough(_)))
        .cloned()
    {
        seeds.push(Operation::SurfaceRough(dc_project::SurfaceRoughOp {
            rest_of: Some(rough.id.clone()),
            ..rough
        }));
    }
    seeds
}

/// `seed` and each record the table's own choices and switches make of
/// it: every option of every choice row and both states of every switch,
/// one at a time; then, in each record so made, the same for the rows it
/// has that its parent had not (a variant's own choice, as a peck's
/// retract under a Drill's cycle), and so on down. That reaches every row,
/// since a row is reached through the variants and features above it.
fn reachable(project: &Project, seed: &Operation) -> Vec<Operation> {
    let mut found = vec![seed.clone()];
    explore(project, seed, &[], &mut found);
    found
}

/// [`reachable`] from `op`, through its rows whose keys are not in
/// `known`, its parent's.
fn explore(project: &Project, op: &Operation, known: &[&str], found: &mut Vec<Operation>) {
    let rows = fields::rows(op);
    let keys: Vec<&str> = rows.iter().map(|r| r.key).collect();
    for row in rows {
        if known.contains(&row.key) {
            continue;
        }
        for next in one_step(project, op, row) {
            if !found.contains(&next) {
                found.push(next.clone());
                explore(project, &next, &keys, found);
            }
        }
    }
}

/// The records one of `row`'s choices or switches makes of `op`.
fn one_step(project: &Project, op: &Operation, row: &fields::Row) -> Vec<Operation> {
    match row.kind {
        // A strategy that is not built is refused, and so not reached.
        FieldKind::Choice(options) | FieldKind::Strategy(options) => (0..options.len())
            .filter_map(|i| editor::choose(project, op, row, i).ok().flatten())
            .filter_map(updated)
            .collect(),
        FieldKind::Toggle(_) | FieldKind::TabRequest => [true, false]
            .into_iter()
            .filter_map(|on| editor::switch(project, op, row, on).ok().flatten())
            .filter_map(updated)
            .collect(),
        // None, or a Pocket to rest on: the file reads any id, and
        // validation says whether it is an earlier one.
        FieldKind::EarlierPocket => [None, Some(dc_project::OperationId::new("op1"))]
            .iter()
            .filter_map(|id| {
                editor::set_earlier_pocket(op, row, id.as_ref())
                    .ok()
                    .flatten()
            })
            .filter_map(updated)
            .collect(),
        _ => Vec::new(),
    }
}

/// The record a command writes, when it is an operation's update.
fn updated(command: Command) -> Option<Operation> {
    match command {
        Command::UpdateOperation(op) => Some(op),
        _ => None,
    }
}

/// The leaves of `value` under `prefix`: every scalar, `null` and array
/// (an array is one field: the targets, the clearing list, the tab
/// distances), and every one-key object's key (a variant's tag), as dotted
/// key paths. An internally tagged variant's `kind` (a tab request's
/// `placement`) is its tag, so its leaf is the variant's own path, the
/// path of the row that chooses it.
fn leaves(value: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                if key == "kind" && !prefix.is_empty() && value.is_string() {
                    out.insert(prefix.to_owned());
                    continue;
                }
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                leaves(value, &path, out);
            }
        }
        _ => {
            out.insert(prefix.to_owned());
        }
    }
}

/// Whether `row` edits the leaf at `path`: the row's own key, or a path
/// inside a block row's value (the tab request, a clearing list).
fn covers(row: &fields::Row, path: &str) -> bool {
    path == row.key
        || (row.kind.is_block()
            && path
                .strip_prefix(row.key)
                .is_some_and(|rest| rest.starts_with('.')))
}

/// Acceptance 73 (capabilities 66 and 68), table-driven over every kind:
/// the editor exposes exactly the record. For each kind, over every record
/// the table's choices reach from its new operation and the committed
/// fixtures, every leaf of the record has a row or is listed as still to
/// come ([`still_to_come`]); every row is a path of some record; nothing
/// still to come already has a row; and each value-holding row, set to a
/// value other than the record's through the editor's own path, is that
/// value after `dc_project::save` and `dc_project::load` (the CLI's reader),
/// and set back is the record again. `kind` and `id` are the record's
/// identity, not settings; `name` is edited in the editor's header and
/// `enabled` by the list's checkbox (slice 26, #618), not by a row.
#[test]
fn fields_table_matches_the_records() {
    let project = project();
    let seeds = seeds();
    for kind in Kind::ALL {
        let table = fields::table(kind);
        let mut records = Vec::new();
        for seed in seeds.iter().filter(|s| Kind::of(s) == kind) {
            for op in reachable(&project, seed) {
                if !records.contains(&op) {
                    records.push(op);
                }
            }
        }
        // Round-tripped: the new operation and every record one step from
        // it, and each fixture's own record.
        let mut round_trip: Vec<Operation> = Vec::new();
        for (n, seed) in seeds.iter().filter(|s| Kind::of(s) == kind).enumerate() {
            let near = if n == 0 {
                reachable(&project, seed)
            } else {
                vec![seed.clone()]
            };
            for op in near {
                if !round_trip.contains(&op) {
                    round_trip.push(op);
                }
            }
        }
        if kind == Kind::PhotoVCarve {
            // The committed projects hold Photo V-Carves from 3.5 (the
            // RasterCarve goldens, #647): the table is checked against
            // them and against a new one (slice 15, #544).
            assert!(
                seeds.iter().filter(|s| Kind::of(s) == kind).count() > 1,
                "a committed project's Photo V-Carve is among the seeds"
            );
        }
        assert!(!records.is_empty(), "{kind:?} has a new operation");
        let pending = still_to_come(kind);
        let mut reached: BTreeSet<&str> = BTreeSet::new();
        for op in &records {
            let record = fields::record(op).expect("a record serializes");
            let mut found = BTreeSet::new();
            leaves(&record, "", &mut found);
            for leaf in found {
                if matches!(leaf.as_str(), "kind" | "id" | "name" | "enabled") {
                    continue;
                }
                // A row whose rule hides it here still covers the leaf: the
                // file keeps a value the generator ignores (a countersink's
                // depth).
                let covered = table.iter().any(|row| covers(row, &leaf));
                let to_come = pending
                    .iter()
                    .any(|p| leaf == *p || leaf.starts_with(&format!("{p}.")));
                assert!(
                    covered || to_come,
                    "{kind:?}: `{leaf}` of {} has no row and is not listed as to come",
                    op.name()
                );
            }
            for row in fields::rows(op) {
                reached.insert(row.key);
                assert!(
                    fields::get(&record, row.key).is_some(),
                    "{kind:?}: row `{}` is applicable but not in the record",
                    row.key
                );
            }
        }
        let waiting = not_built(kind);
        for row in table {
            assert!(
                reached.contains(row.key) != waiting.contains(&row.key),
                "{kind:?}: row `{}` applies to no record the table reaches, or is listed as not built and is reached",
                row.key
            );
            assert!(
                !pending.contains(&row.key),
                "{kind:?}: `{}` has a row; delete it from still_to_come",
                row.key
            );
        }
        let slim = Project {
            definitions: std::collections::BTreeMap::new(),
            instances: Vec::new(),
            ..project.clone()
        };
        for op in &round_trip {
            round_trip_every_row(&slim, op);
        }
    }
}

/// Each value-holding row of `op`: a different value through the editor,
/// saved and loaded in `project` (its tools, no shapes: a target the file
/// lacks is validation's problem, not the loader's), reads back; set back,
/// the record is `op` again.
fn round_trip_every_row(project: &Project, op: &Operation) {
    for row in fields::rows(op) {
        let record = fields::record(op).unwrap();
        let before = fields::get(&record, row.key).cloned().unwrap();
        let Some(other) = other_value(project, op, row, &before) else {
            continue;
        };
        let edited = fields::set(op, row.key, other.clone())
            .unwrap_or_else(|e| panic!("{}: `{}` = {other}: {e}", op.name(), row.key));
        let mut saved = project.clone();
        saved.operations = vec![edited.clone()];
        let text = dc_project::save(&saved).expect("the project saves");
        let loaded = dc_project::load(text.as_bytes()).expect("and loads");
        let reread = fields::record(&loaded.project.operations[0]).unwrap();
        // A key the file leaves out when unset (a Surface Rough's
        // `rest_of`) reads back absent, which is its null.
        let absent_null = other.is_null() && fields::get(&reread, row.key).is_none();
        assert!(
            absent_null || fields::get(&reread, row.key) == Some(&other),
            "{}: `{}` set to {other} reads back from the file",
            op.name(),
            row.key
        );
        let back = fields::set(&edited, row.key, before.clone()).unwrap();
        assert_eq!(
            &back,
            op,
            "{}: `{}` set back to {before} is the record",
            op.name(),
            row.key
        );
    }
}

/// A value for `row` other than `current`, of the kind the record holds;
/// `None` for the rows whose values are other rows' (a choice, a switch,
/// a block).
fn other_value(
    project: &Project,
    op: &Operation,
    row: &fields::Row,
    current: &Value,
) -> Option<Value> {
    let number = current.as_f64();
    // A Photo V-Carve's picture: the file reads any id; validation says
    // whether the project has that bitmap.
    if row.picks_picture() {
        return Some(Value::from(if current == "b2" { "b1" } else { "b2" }));
    }
    Some(match row.kind {
        FieldKind::Length | FieldKind::Rate | FieldKind::Seconds => {
            Value::from(number.map_or(2.5, |n| n + 1.25))
        }
        FieldKind::Angle => Value::from(if number == Some(10.0) { 20.0 } else { 10.0 }),
        FieldKind::Percentage => Value::from(if number == Some(0.3) { 0.35 } else { 0.3 }),
        FieldKind::Count => Value::from(current.as_u64().map_or(1, |n| n + 1)),
        FieldKind::Checkbox => Value::from(!current.as_bool().unwrap_or(false)),
        FieldKind::ToolPicker => {
            let other = project
                .tools
                .iter()
                .find(|t| t.id != *op.tool())
                .expect("the sign has several tools");
            Value::from(other.id.as_str())
        }
        FieldKind::InstanceList => Value::from(vec!["i1", "i2"]),
        // An Inlay's drawn boundary: the file reads any ids; validation
        // says whether each is a closed shape of the project.
        FieldKind::BoundaryPicker => {
            if current.as_array().is_some_and(Vec::is_empty) {
                Value::from(vec!["i3"])
            } else {
                Value::Array(Vec::new())
            }
        }
        FieldKind::LengthList => {
            if current.as_array().is_some_and(Vec::is_empty) {
                Value::from(vec![12.5, 60.0])
            } else {
                Value::Array(Vec::new())
            }
        }
        // The file reads any id; validation says whether it is an earlier
        // Pocket.
        FieldKind::EarlierPocket => {
            if current.is_null() {
                Value::from("op1")
            } else {
                Value::Null
            }
        }
        // A length whose switch is off at `null` (a V-Carve's flat depth):
        // a length when off, off when on.
        FieldKind::SwitchedLength => number.map_or(Value::from(2.5), |_| Value::Null),
        // A clearing list: one pass of the project's first end mill when
        // empty, empty otherwise.
        FieldKind::ClearingList => {
            if current.as_array().is_some_and(Vec::is_empty) {
                let end_mill = project
                    .tools
                    .iter()
                    .find(|t| t.cutter == ToolKind::EndMill)
                    .expect("the sign has end mills");
                serde_json::json!([{
                    "tool": end_mill.id.as_str(),
                    "strategy": { "raster": { "angle_deg": 30.0 } },
                    "direction": "conventional",
                    "entry": "plunge",
                }])
            } else {
                Value::Array(Vec::new())
            }
        }
        FieldKind::Choice(_) | FieldKind::Toggle(_) => return None,
        _ => return None,
    })
}

/// Upstream's `testEveryFieldNamesADeclaredGroup` and
/// `testEveryKindRendersAtLeastOneGroup`: the groups render once each, in
/// capability 66's order, every row names one of them, and every kind
/// with a record shows Setup and Heights; a group with no row for the
/// operation is not shown.
#[test]
fn groups_render_in_the_fixed_order() {
    assert_eq!(
        Group::ALL,
        [
            Group::Setup,
            Group::Depth,
            Group::Surface,
            Group::MaleBoard,
            Group::Strategy,
            Group::Boundary,
            Group::EntryAndLeads,
            Group::CornersAndTabs,
            Group::CutOut,
            Group::Order,
            Group::Heights,
        ]
    );
    let strings = Strings::english();
    let base = pictured();
    for kind in Kind::ALL {
        let op = operations::new_operation(&base, &strings, kind, &[])
            .unwrap_or_else(|| panic!("{kind:?} has a new operation"));
        let shown: Vec<Group> = fields::groups(&op).into_iter().map(|(g, _)| g).collect();
        let mut sorted = shown.clone();
        sorted.sort_by_key(|g| Group::ALL.iter().position(|a| a == g));
        assert_eq!(shown, sorted, "{kind:?}: groups in the fixed order");
        for group in [Group::Setup, Group::Heights] {
            assert!(shown.contains(&group), "{kind:?} shows {group:?}");
        }
        for (group, rows) in fields::groups(&op) {
            assert!(!rows.is_empty(), "{kind:?}: {group:?} is shown with no row");
            assert!(rows.iter().all(|r| r.group == group));
        }
    }
    // The Engrave has no entry, lead or corner: those groups are absent.
    let engrave = operations::new_operation(&base, &strings, Kind::Engrave, &[]).unwrap();
    let shown: Vec<Group> = fields::groups(&engrave)
        .into_iter()
        .map(|(g, _)| g)
        .collect();
    assert!(!shown.contains(&Group::EntryAndLeads), "{shown:?}");
    assert!(!shown.contains(&Group::CornersAndTabs), "{shown:?}");
}

/// Upstream's golden render order, for the one kind complete in this
/// slice: reordering the table or retagging a row into another group shows
/// here as a diff, not as a control that moved. A new Profile (`init`'s:
/// a ramp entry, no lead, no last pass, an automatic start).
#[test]
fn profile_golden_render_order() {
    let strings = Strings::english();
    let base = project();
    let profile = operations::new_operation(&base, &strings, Kind::Profile, &[]).unwrap();
    let keys: Vec<&str> = fields::rows(&profile).iter().map(|r| r.key).collect();
    assert_eq!(
        keys,
        [
            "targets",
            "tool",
            "side",
            "depth_mm",
            "tabs",
            "tabs.placement",
            "tabs.placement.count",
            "step_down_mm",
            "depth_passes",
            "through_cut_allowance_mm",
            "direction",
            "start",
            "last_pass",
            "entry",
            "entry.ramp.angle_deg",
            "lead",
            "corner_relief",
            "tabs.width_mm",
            "tabs.height_mm",
            "tabs.shape",
            "tabs.on_holes",
            "tabs.avoid_corners",
            "machining_order",
            "safe_z_mm",
            "stop_after",
        ]
    );
}

/// The golden render order of the other two kinds this slice completes
/// (capability 68's Pocket and Engrave lines): a new Pocket (offset, a
/// last wall pass, `init`'s ramp) and a new Engrave. A raster's angle
/// follows its strategy; the stepover is the tool's while `null` and shows
/// as a percentage.
#[test]
fn pocket_and_engrave_golden_render_order() {
    let strings = Strings::english();
    let base = project();
    let pocket = operations::new_operation(&base, &strings, Kind::Pocket, &[]).unwrap();
    let keys: Vec<&str> = fields::rows(&pocket).iter().map(|r| r.key).collect();
    assert_eq!(
        keys,
        [
            "targets",
            "tool",
            "depth_mm",
            "strategy",
            "step_down_mm",
            "depth_passes",
            "stock_to_leave_mm",
            "through_cut_allowance_mm",
            "direction",
            "wall_pass",
            "step_over_fraction",
            "rest_of",
            "entry",
            "entry.ramp.angle_deg",
            "corner_relief",
            "machining_order",
            "safe_z_mm",
            "stop_after",
        ]
    );
    let raster = fields::set(
        &pocket,
        "strategy",
        serde_json::json!({ "raster": { "angle_deg": 0.0 } }),
    )
    .unwrap();
    let keys: Vec<&str> = fields::rows(&raster).iter().map(|r| r.key).collect();
    assert_eq!(
        keys.get(3..9),
        Some(
            [
                "strategy",
                "step_down_mm",
                "depth_passes",
                "stock_to_leave_mm",
                "through_cut_allowance_mm",
                "strategy.raster.angle_deg"
            ]
            .as_slice()
        ),
        "the raster angle leads Strategy, its strategy chosen in Setup"
    );
    let stepover = fields::rows(&pocket)
        .into_iter()
        .find(|r| r.key == "step_over_fraction")
        .unwrap();
    assert_eq!(stepover.tool_default, Some(fields::ToolDefault::StepOver));
    assert_eq!(stepover.unit(), fields::Unit::Percent);

    let engrave = operations::new_operation(&base, &strings, Kind::Engrave, &[]).unwrap();
    let keys: Vec<&str> = fields::rows(&engrave).iter().map(|r| r.key).collect();
    assert_eq!(
        keys,
        [
            "targets",
            "tool",
            "depth_mm",
            "step_down_mm",
            "depth_passes",
            "through_cut_allowance_mm",
            "alternate_direction",
            "enter",
            "leave",
            "machining_order",
            "safe_z_mm",
            "stop_after",
        ]
    );
}

/// Depth passes (format 32; the maintainer's request, 2026-11-29): a new
/// Profile, Pocket, Engrave, V-Carve and Inlay start on Even, and the
/// Depth group's two-option row under the step-down switches each to
/// Full steps first and back, one undoable step that writes the file's
/// spelling. A V-Carve shows the row only with a clearing pass, and an
/// Inlay only with a clearing pass or a cut-out: without either it
/// divides nothing.
#[test]
fn depth_passes_row_switches_even_and_full_steps() {
    let strings = Strings::english();
    let mut h = dc_app::test_support::Harness::from_project(project());
    for kind in [
        Kind::Profile,
        Kind::Pocket,
        Kind::Engrave,
        Kind::VCarve,
        Kind::Inlay,
    ] {
        let new = operations::new_operation(h.app.project(), &strings, kind, &[]).unwrap();
        let record = fields::record(&new).unwrap();
        assert_eq!(record["depth_passes"], "even", "{kind:?}");
        let shown = keys(&new).contains(&"depth_passes");
        assert_eq!(
            shown,
            matches!(kind, Kind::Profile | Kind::Pocket | Kind::Engrave),
            "{kind:?}"
        );
    }

    // The row, on a new Profile: in Depth, under the step-down, its help
    // the maintainer's words.
    let new = operations::new_operation(h.app.project(), &strings, Kind::Profile, &[]).unwrap();
    h.run(Command::AddOperation(new)).unwrap();
    let id = h
        .app
        .project()
        .operations
        .last()
        .unwrap()
        .id()
        .as_str()
        .to_owned();
    let profile = op_of(&h, &id);
    let row = row_of(&profile, "depth_passes");
    assert_eq!(row.group, Group::Depth);
    let order = keys(&profile);
    let at = order.iter().position(|k| *k == "depth_passes").unwrap();
    assert_eq!(order[at - 1], "step_down_mm");
    assert_eq!(
        strings.get(row.help),
        "Even: every pass the same depth, no deeper than the step-down. \
         Full steps first: full step-downs, the remainder last."
    );
    assert_eq!(strings.get(row.label), "Depth passes");
    assert_eq!(editor::choice(&profile, row), Some(option(row, "even")));
    let passes = |h: &dc_app::test_support::Harness| match op_of(h, &id) {
        Operation::Profile(op) => op.depth_passes,
        other => panic!("still a Profile: {other:?}"),
    };
    assert_eq!(passes(&h), dc_project::DepthPasses::Even);
    let label = {
        let edit = editor::choose(
            h.app.project(),
            &profile,
            row,
            option(row, "full_steps_first"),
        );
        run_edit(&mut h, edit)
    };
    assert!(label.starts_with("Set depth passes of"), "{label}");
    assert_eq!(passes(&h), dc_project::DepthPasses::FullStepsFirst);
    let saved = dc_project::save(h.app.project()).unwrap();
    assert!(saved.contains("\"depth_passes\": \"full_steps_first\""));
    h.app.undo();
    assert_eq!(passes(&h), dc_project::DepthPasses::Even);

    // A V-Carve with a clearing pass, and an Inlay with a cut-out.
    let carve = operations::new_operation(h.app.project(), &strings, Kind::VCarve, &[]).unwrap();
    let cleared = fields::set(&carve, "clearing", serde_json::json!([pass("t3")])).unwrap();
    assert!(keys(&cleared).contains(&"depth_passes"));
    let inlay = operations::new_operation(h.app.project(), &strings, Kind::Inlay, &[]).unwrap();
    let cut_out = fields::set(
        &inlay,
        "cut_out",
        serde_json::json!({ "tool": "t3", "tabs": null, "through_cut_allowance_mm": 0.0 }),
    )
    .unwrap();
    assert!(keys(&cut_out).contains(&"depth_passes"));
    let full = fields::set(&cut_out, "depth_passes", Value::from("full_steps_first")).unwrap();
    match full {
        Operation::Inlay(op) => {
            assert_eq!(op.depth_passes, dc_project::DepthPasses::FullStepsFirst)
        }
        other => panic!("an Inlay: {other:?}"),
    }
}

/// Runs the edit `command` makes of the harness's project, as
/// [`run_edit`].
fn edit(
    h: &mut dc_app::test_support::Harness,
    command: impl FnOnce(&Project) -> Result<Option<Command>, dc_app::CommandError>,
) -> String {
    let command = command(h.app.project());
    run_edit(h, command)
}

/// The plaque's Engrave, the harness over it and its id.
fn plaque_engrave() -> (dc_app::test_support::Harness, dc_project::OperationId) {
    let h = dc_app::test_support::Harness::from_project(common::plaque());
    let id = h
        .app
        .project()
        .operations
        .iter()
        .find(|o| matches!(o, Operation::Engrave(_)))
        .unwrap()
        .id()
        .clone();
    (h, id)
}

/// The Engrave of `op`.
fn engrave_of(op: &Operation) -> &dc_project::EngraveOp {
    let Operation::Engrave(engrave) = op else {
        panic!("an Engrave: {op:?}");
    };
    engrave
}

/// The maintainer's requests of 2026-11-25: an Engrave says where the bit
/// enters and leaves each path, **Enter at** and **Leave at**, each a
/// choice, Auto at first. *Percentage along* opens its Percentage row at
/// 0 % for Enter at and 100 % for Leave at, the path's own ends, and a
/// formula does for the percentage. While either is other than Auto
/// **Alternate direction** is not offered, since every pass then enters
/// and leaves at those points. A percentage past the path is refused at
/// its row by validation; Auto again drops the row.
#[test]
fn an_engrave_says_where_it_enters_and_leaves() {
    use dc_project::PathPoint;
    let (mut h, id) = plaque_engrave();
    let engrave = |h: &dc_app::test_support::Harness| op_of(h, id.as_str());
    let op = engrave(&h);
    assert_eq!(
        (engrave_of(&op).enter, engrave_of(&op).leave),
        (PathPoint::Auto, PathPoint::Auto)
    );
    assert_eq!(strings_of(&h, &op, "enter").0, "Enter at");
    assert_eq!(strings_of(&h, &op, "leave").0, "Leave at");
    assert!(keys(&op).contains(&"alternate_direction"));
    assert!(
        keys(&op).iter().all(|k| !k.starts_with("enter.")),
        "Auto has no value: {:?}",
        keys(&op)
    );

    let enter = row_of(&op, "enter");
    assert_eq!(enter.group, Group::Strategy);
    let label = edit(&mut h, |p| {
        editor::choose(p, &op, enter, option(enter, "fraction"))
    });
    // An edit is named for the file's word for its field, as every edit is.
    assert_eq!(label, "Set enter of “Border and squiggle”");
    let op = engrave(&h);
    assert_eq!(
        engrave_of(&op).enter,
        PathPoint::Fraction {
            length_fraction: 0.0
        }
    );
    let percentage = row_of(&op, "enter.fraction.length_fraction");
    assert_eq!(percentage.unit(), fields::Unit::Percent);
    assert_eq!(
        strings_of(&h, &op, percentage.key),
        ("Percentage".to_owned(), "0".to_owned())
    );
    edit(&mut h, |p| {
        editor::commit_text(p, &op, percentage, "100 / 4")
    });
    let op = engrave(&h);
    let leave = row_of(&op, "leave");
    edit(&mut h, |p| {
        editor::choose(p, &op, leave, option(leave, "fraction"))
    });
    let op = engrave(&h);
    assert_eq!(
        strings_of(&h, &op, "leave.fraction.length_fraction").1,
        "100",
        "Leave at starts at the path's end"
    );
    edit(&mut h, |p| {
        editor::commit_text(
            p,
            &op,
            row_of(&op, "leave.fraction.length_fraction"),
            "75 %",
        )
    });
    let op = engrave(&h);
    assert_eq!(
        (engrave_of(&op).enter, engrave_of(&op).leave),
        (
            PathPoint::Fraction {
                length_fraction: 0.25
            },
            PathPoint::Fraction {
                length_fraction: 0.75
            }
        )
    );
    assert_eq!(
        strings_of(&h, &op, "enter.fraction.length_fraction").1,
        "25"
    );
    assert!(
        !keys(&op).contains(&"alternate_direction"),
        "not offered while a point is set"
    );
    assert!(h.app.validation().errors.is_empty());

    // Past the path, it is refused at its row by validation.
    edit(&mut h, |p| {
        editor::commit_text(p, &op, row_of(&op, "leave.fraction.length_fraction"), "150")
    });
    let op = engrave(&h);
    let located = editor::Located::of(h.warnings(), &op)
        .status(row_of(&op, "leave.fraction.length_fraction"))
        .expect("the point off the path is reported at its row");
    assert_eq!(located.tier, Tier::Error);

    // Auto again: the value's row goes with it.
    let enter = row_of(&op, "enter");
    edit(&mut h, |p| {
        editor::choose(p, &op, enter, option(enter, "auto"))
    });
    let op = engrave(&h);
    assert_eq!(engrave_of(&op).enter, PathPoint::Auto);
    assert!(keys(&op).iter().all(|k| !k.starts_with("enter.")));
}

/// *From the start* and *From the end* (format 31) each open a Distance
/// row at 0, the end itself, a length in the display units with the
/// file in millimetres. A negative distance is refused at its row by
/// validation; one longer than a path is that path's far end, and the
/// generator's `engrave_point_past_end` warning is located on the row.
#[test]
fn an_engrave_enters_and_leaves_a_distance_from_an_end() {
    use dc_project::PathPoint;
    let (mut h, id) = plaque_engrave();
    let engrave = |h: &dc_app::test_support::Harness| op_of(h, id.as_str());
    let op = engrave(&h);
    let (enter, leave) = (row_of(&op, "enter"), row_of(&op, "leave"));
    edit(&mut h, |p| {
        editor::choose(p, &op, enter, option(enter, "from_start"))
    });
    let op = engrave(&h);
    edit(&mut h, |p| {
        editor::choose(p, &op, leave, option(leave, "from_end"))
    });
    let op = engrave(&h);
    assert_eq!(
        (engrave_of(&op).enter, engrave_of(&op).leave),
        (
            PathPoint::FromStart { distance_mm: 0.0 },
            PathPoint::FromEnd { distance_mm: 0.0 }
        )
    );
    let from_start = row_of(&op, "enter.from_start.distance_mm");
    assert_eq!(from_start.unit(), fields::Unit::Length);
    assert_eq!(strings_of(&h, &op, from_start.key).0, "Distance");
    edit(&mut h, |p| editor::commit_text(p, &op, from_start, "10"));
    let op = engrave(&h);
    edit(&mut h, |p| {
        editor::commit_text(p, &op, row_of(&op, "leave.from_end.distance_mm"), "5 + 5")
    });
    let op = engrave(&h);
    assert_eq!(
        (engrave_of(&op).enter, engrave_of(&op).leave),
        (
            PathPoint::FromStart { distance_mm: 10.0 },
            PathPoint::FromEnd { distance_mm: 10.0 }
        )
    );
    assert!(h.app.validation().errors.is_empty());
    // In an inch project the field reads inches and the file millimetres.
    let mut inch = h.app.project().clone();
    inch.display_units = Units::Inch;
    let mut tenth = op.clone();
    if let Operation::Engrave(e) = &mut tenth {
        e.enter = PathPoint::FromStart { distance_mm: 25.4 };
    }
    assert_eq!(
        editor::value_text(
            &inch,
            &tenth,
            row_of(&tenth, "enter.from_start.distance_mm")
        ),
        "1"
    );

    // Negative: refused at the row.
    edit(&mut h, |p| {
        editor::commit_text(p, &op, row_of(&op, "enter.from_start.distance_mm"), "-1")
    });
    let op = engrave(&h);
    let located = editor::Located::of(h.warnings(), &op)
        .status(row_of(&op, "enter.from_start.distance_mm"))
        .expect("a negative distance is reported at its row");
    assert_eq!(located.tier, Tier::Error);

    // Longer than the paths: the far end, and a warning at the row.
    edit(&mut h, |p| {
        editor::commit_text(p, &op, row_of(&op, "enter.from_start.distance_mm"), "5000")
    });
    h.generate();
    let op = engrave(&h);
    assert!(h.app.validation().errors.is_empty());
    let located = editor::Located::of(h.warnings(), &op)
        .status(row_of(&op, "enter.from_start.distance_mm"))
        .unwrap_or_else(|| {
            panic!(
                "a distance past the path is warned at its row: {:?}",
                h.warnings()
            )
        });
    assert_eq!(located.tier, Tier::Warning);
    assert!(
        located.message.contains("shorter than the 5000 mm"),
        "{}",
        located.message
    );
}

/// *Near a point* (format 31) writes the stock's centre and offers its
/// pick row, **Enter on the view**, which takes a click on the Viewport:
/// the click writes `enter.near` as the project point under it, one undo
/// step, read back in the typed rows. **Leave at** has its own pick, and
/// a row that is not a pick refuses a click.
#[test]
fn an_engrave_point_can_be_clicked_on_the_viewport() {
    use dc_project::PathPoint;
    let (mut h, id) = plaque_engrave();
    let engrave = |h: &dc_app::test_support::Harness| op_of(h, id.as_str());
    for (choice, pick, x, label) in [
        (
            "enter",
            "enter.near",
            "enter.near.x_mm",
            "Set enter of “Border and squiggle”",
        ),
        (
            "leave",
            "leave.near",
            "leave.near.x_mm",
            "Set leave of “Border and squiggle”",
        ),
    ] {
        let op = engrave(&h);
        let row = row_of(&op, choice);
        edit(&mut h, |p| editor::choose(p, &op, row, option(row, "near")));
        let near = engrave(&h);
        let point = |op: &Operation| match choice {
            "enter" => engrave_of(op).enter,
            _ => engrave_of(op).leave,
        };
        // The plaque's stock is 170 × 120 mm.
        assert_eq!(
            point(&near),
            PathPoint::Near {
                x_mm: 85.0,
                y_mm: 60.0
            },
            "{choice}: Near starts at the stock's centre"
        );
        let pick_row = row_of(&near, pick);
        assert!(matches!(pick_row.kind, FieldKind::PointPick));
        assert_eq!(pick_row.group, Group::Strategy);
        let clicked = dc_geometry::Point::new(40.0, 22.5);
        assert_eq!(
            run_edit(&mut h, editor::pick_point(&near, pick_row, clicked)),
            label
        );
        let picked = engrave(&h);
        assert_eq!(
            point(&picked),
            PathPoint::Near {
                x_mm: 40.0,
                y_mm: 22.5
            },
            "{choice}"
        );
        assert_eq!(
            editor::value_text(h.app.project(), &picked, row_of(&picked, x)),
            dc_app::units::field_text(40.0, Units::Mm)
        );
        assert_eq!(
            editor::pick_point(&picked, pick_row, clicked).unwrap(),
            None,
            "the same point again is no step"
        );
        assert!(editor::pick_point(&picked, row_of(&picked, choice), clicked).is_err());
    }
    assert_eq!(
        strings_of(&h, &engrave(&h), "enter.near").0,
        "Enter on the view"
    );
    assert_eq!(
        strings_of(&h, &engrave(&h), "leave.near").0,
        "Leave on the view"
    );
}

/// A row's label and the text its field shows.
fn strings_of(h: &dc_app::test_support::Harness, op: &Operation, key: &str) -> (String, String) {
    let row = row_of(op, key);
    (
        h.app.strings().get(row.label).to_owned(),
        editor::value_text(h.app.project(), op, row),
    )
}

/// `fields::get` and `fields::set` by key path on the record, through
/// `serde_json::Value`, round-trip exactly: for every operation of every
/// committed project, setting each applicable row to what `get` reads is
/// the operation unchanged. A nested path sets inside a variant
/// (`entry.ramp.angle_deg`); a path the record does not have, a value the
/// file refuses and an unknown key are refused, and nothing changes.
#[test]
fn set_and_get_by_key_path_round_trip() {
    for (name, path) in common::quick_start_projects()
        .into_iter()
        .chain(common::golden_projects())
    {
        for op in common::load_dcv(&path).operations {
            let record = fields::record(&op).unwrap();
            for row in fields::rows(&op) {
                let value = fields::get(&record, row.key).cloned().unwrap();
                let same = fields::set(&op, row.key, value)
                    .unwrap_or_else(|e| panic!("{name} {}: `{}`: {e}", op.name(), row.key));
                assert_eq!(same, op, "{name} {}: `{}` round-trips", op.name(), row.key);
            }
        }
    }

    let plaque = common::plaque();
    let cut_out = plaque
        .operations
        .iter()
        .find(|o| o.id().as_str() == "op4")
        .unwrap();
    let steeper = fields::set(cut_out, "entry.ramp.angle_deg", Value::from(20.0)).unwrap();
    let Operation::Profile(profile) = &steeper else {
        panic!("still a Profile");
    };
    assert_eq!(profile.entry, Entry::Ramp { angle_deg: 20.0 });
    let record = fields::record(&steeper).unwrap();
    assert_eq!(
        fields::get(&record, "entry.ramp.angle_deg"),
        Some(&Value::from(20.0))
    );
    assert_eq!(fields::get(&record, "depth_mm"), Some(&Value::from(12.0)));
    assert_eq!(fields::get(&record, "step_down_mm"), Some(&Value::Null));
    assert_eq!(fields::get(&record, "entry.helix.angle_deg"), None);

    assert!(fields::set(cut_out, "entry.helix.angle_deg", Value::from(5.0)).is_err());
    assert!(fields::set(cut_out, "depth_mm", Value::from("deep")).is_err());
    assert!(fields::set(cut_out, "depht_mm", Value::from(3.0)).is_err());
    assert!(fields::set(cut_out, "side", Value::from("upside")).is_err());
}

/// Capability 66: a field whose file value is `null` and whose default is
/// the tool's (step-down) shows the tool's value as a grey placeholder,
/// `tool's: 4 mm`, in the project's units; typing a value writes it, ⟲
/// writes `null` again, and leaving the empty field unchanged is no step.
/// A tool without the value says so. Only tool-derived rows reset.
#[test]
fn tool_derived_defaults_show_the_tools_value_and_write_null() {
    let strings = Strings::english();
    let mut plaque = common::plaque();
    let cut_out = plaque.operations[4].clone();
    assert_eq!(cut_out.id().as_str(), "op4");
    let row = fields::rows(&cut_out)
        .into_iter()
        .find(|r| r.key == "step_down_mm")
        .expect("a Profile has a step-down row");
    assert_eq!(row.tool_default, Some(fields::ToolDefault::StepDown));
    assert_eq!(row.group, Group::Depth);

    // The plaque's 1/4 end mill steps 4 mm.
    assert_eq!(editor::value_text(&plaque, &cut_out, row), "");
    assert_eq!(
        editor::placeholder(&plaque, &strings, &cut_out, row).as_deref(),
        Some("tool's: 4 mm")
    );
    assert!(
        !editor::can_reset(&cut_out, row),
        "nothing to reset at null"
    );
    assert_eq!(
        editor::commit_text(&plaque, &cut_out, row, "").unwrap(),
        None
    );

    let Some(Command::UpdateOperation(stepped)) =
        editor::commit_text(&plaque, &cut_out, row, "2").unwrap()
    else {
        panic!("typing a step-down writes it");
    };
    let record = fields::record(&stepped).unwrap();
    assert_eq!(
        fields::get(&record, "step_down_mm"),
        Some(&Value::from(2.0))
    );
    assert_eq!(editor::value_text(&plaque, &stepped, row), "2");
    assert!(editor::can_reset(&stepped, row));
    let Some(Command::UpdateOperation(reset)) = editor::reset(&stepped, row).unwrap() else {
        panic!("⟲ writes null");
    };
    assert_eq!(reset, cut_out, "and the record is as before");

    // In inches the placeholder is the tool's value in inches.
    plaque.display_units = Units::Inch;
    assert_eq!(
        editor::placeholder(&plaque, &strings, &cut_out, row).as_deref(),
        Some("tool's: 0.15748 in")
    );
    // A tool without a step-down says so.
    plaque.display_units = Units::Mm;
    let set_me = plaque
        .tools
        .iter()
        .find(|t| t.id.as_str() == "t1")
        .unwrap()
        .clone();
    assert_eq!(set_me.step_down_mm, None);
    let unset = fields::set(&cut_out, "tool", Value::from("t1")).unwrap();
    assert_eq!(
        editor::placeholder(&plaque, &strings, &unset, row).as_deref(),
        Some(strings.get(StrKey::EditorToolsUnset))
    );

    // A depth is the user's: no placeholder, no reset, and the file's
    // `null` stays null until typed (S20).
    let depth = fields::rows(&cut_out)
        .into_iter()
        .find(|r| r.key == "depth_mm")
        .unwrap();
    assert_eq!(depth.tool_default, None);
    assert_eq!(
        editor::placeholder(&plaque, &strings, &cut_out, depth),
        None
    );
    assert!(editor::reset(&cut_out, depth).unwrap().is_none());
}

/// Capability 66 and the design's "located warnings matched by key
/// path": a finding whose `field` is `operations[<id>].<path>` is drawn
/// under the row whose key path is the longest that holds it, errors
/// before warnings; a tool-derived row also takes its tool's field; a
/// closed group's header counts what it holds.
#[test]
fn located_warning_matches_its_row() {
    let mut harness = dc_app::test_support::Harness::from_project(project());
    let strings = Strings::english();
    let targets = vec![harness.app.project().instances[0].id.clone()];
    let command = operations::add(
        harness.app.project(),
        &strings,
        Kind::Profile,
        &targets,
        &[],
    )
    .expect("a Profile can be added");
    harness.run(command).unwrap();
    let id = harness
        .app
        .project()
        .operations
        .last()
        .unwrap()
        .id()
        .clone();
    let op = |h: &dc_app::test_support::Harness| {
        h.app
            .project()
            .operations
            .iter()
            .find(|o| *o.id() == id)
            .unwrap()
            .clone()
    };

    // A new Profile's depth is unset (S20): validation's error is on it.
    let profile = op(&harness);
    let path = format!("operations[{id}].depth_mm");
    let finding = harness
        .warnings()
        .iter()
        .find(|f| f.field.as_deref() == Some(path.as_str()))
        .expect("validation locates the unset depth")
        .clone();
    assert_eq!(finding.tier, Tier::Error);
    let row = fields::row_for(&profile, &path).expect("the depth row");
    assert_eq!(row.key, "depth_mm");
    let project = harness.app.project().clone();
    let status = editor::status(harness.warnings(), &project, &profile, row).unwrap();
    assert_eq!(status.tier, Tier::Error);
    assert_eq!(status.message, finding.message);
    // Closed, the Depth header counts the tool's unset step-down, which
    // the step-down row takes while it is `null`; the depth itself is a
    // Setup row (slice 26, #618), and Setup counts its error.
    assert_eq!(
        editor::group_status(harness.warnings(), &project, &profile, Group::Depth),
        Some((Tier::Error, 1))
    );
    assert!(matches!(
        editor::group_status(harness.warnings(), &project, &profile, Group::Setup),
        Some((Tier::Error, _))
    ));
    let side = fields::rows(&profile)
        .into_iter()
        .find(|r| r.key == "side")
        .unwrap();
    assert_eq!(
        editor::status(harness.warnings(), &project, &profile, side),
        None
    );

    // The longest key path wins: a helix on an On line cut is the entry
    // row's; a nested value is its own row's, not its parent's.
    let mut on_line = fields::set(&profile, "side", Value::from("on_line")).unwrap();
    on_line = fields::set(
        &on_line,
        "entry",
        serde_json::json!({ "helix": { "diameter_fraction": 0.8, "angle_deg": 15.0 } }),
    )
    .unwrap();
    harness
        .run(Command::UpdateOperation(on_line.clone()))
        .unwrap();
    let entry = format!("operations[{id}].entry");
    assert!(
        harness
            .warnings()
            .iter()
            .any(|f| f.field.as_deref() == Some(entry.as_str())),
        "a helix needs a waste side"
    );
    assert_eq!(
        fields::row_for(&on_line, &entry).map(|r| r.key),
        Some("entry")
    );
    assert_eq!(
        fields::row_for(&on_line, &format!("operations[{id}].entry.helix.angle_deg"))
            .map(|r| r.key),
        Some("entry.helix.angle_deg")
    );
    assert_eq!(
        fields::row_for(
            &on_line,
            &format!("operations[{id}].last_pass.stock_to_leave_mm")
        )
        .map(|r| r.key),
        Some("last_pass"),
        "with no last pass in the record, the nearest row that holds the path"
    );
    let mut with_last = fields::set(&profile, "side", Value::from("outside")).unwrap();
    with_last = fields::set(
        &with_last,
        "last_pass",
        serde_json::json!({ "stock_to_leave_mm": 0.5, "thickness_mm": null, "reverse": false }),
    )
    .unwrap();
    assert_eq!(
        fields::row_for(
            &with_last,
            &format!("operations[{id}].last_pass.stock_to_leave_mm")
        )
        .map(|r| r.key),
        Some("last_pass.stock_to_leave_mm")
    );
    // Another operation's field is not this one's.
    assert_eq!(
        fields::row_for(&with_last, "operations[elsewhere].depth_mm").map(|r| r.key),
        None
    );

    // A tool-derived row takes its tool's field while it is null.
    let tool = profile.tool().clone();
    let step_down = fields::row_for(&profile, &format!("tools[{tool}].step_down_mm"))
        .expect("the step-down row takes the tool's step-down");
    assert_eq!(step_down.key, "step_down_mm");
    let own = fields::set(&profile, "step_down_mm", Value::from(1.0)).unwrap();
    assert_eq!(
        fields::row_for(&own, &format!("tools[{tool}].step_down_mm")).map(|r| r.key),
        None,
        "not once the operation has its own"
    );
}

/// The row of `op` at `key`, which must apply.
fn row_of(op: &Operation, key: &str) -> &'static fields::Row {
    fields::rows(op)
        .into_iter()
        .find(|r| r.key == key)
        .unwrap_or_else(|| panic!("{}: no row `{key}`", op.name()))
}

/// The operation `id` of the harness's project.
fn op_of(h: &dc_app::test_support::Harness, id: &str) -> Operation {
    h.app
        .project()
        .operations
        .iter()
        .find(|o| o.id().as_str() == id)
        .cloned()
        .unwrap_or_else(|| panic!("no operation {id}"))
}

/// Runs `command`, which must be an edit, and returns its undo label.
fn run_edit(
    h: &mut dc_app::test_support::Harness,
    command: Result<Option<Command>, dc_app::CommandError>,
) -> String {
    let command = command
        .expect("the edit is accepted")
        .expect("and changes something");
    h.run(command).expect("the edit runs")
}

/// Capability 68's Pocket line and capability 13: `rest_of` offers the
/// earlier enabled Pockets only, in list order, so a Pocket can never
/// rest on itself, a later Pocket, a disabled one or another kind
/// (validation's `rest_of_invalid` rule, `dc-project`'s `pocket`). The
/// plaque's list is Bore, Engrave, Panel (op1), Square recess (op2),
/// Profile; a disabled Pocket and a later one are added. Choosing one
/// writes its id and choosing none writes `null`, one step each; a
/// hand-edited `rest_of` naming a later Pocket still shows, with
/// validation's message under the row.
#[test]
fn rest_of_offers_earlier_pockets_only() {
    let mut plaque = common::plaque();
    let Some(Operation::Pocket(panel)) = plaque
        .operations
        .iter()
        .find(|o| o.id().as_str() == "op1")
        .cloned()
    else {
        panic!("the plaque's Panel is a Pocket");
    };
    let off = dc_project::PocketOp {
        id: dc_project::OperationId::new("op6"),
        name: "Off".into(),
        enabled: false,
        ..panel.clone()
    };
    let finish = dc_project::PocketOp {
        id: dc_project::OperationId::new("op7"),
        name: "Finish".into(),
        ..panel
    };
    let profile_at = plaque
        .operations
        .iter()
        .position(|o| o.id().as_str() == "op4")
        .unwrap();
    plaque.operations.insert(profile_at, Operation::Pocket(off));
    plaque.operations.push(Operation::Pocket(finish));
    let mut h = dc_app::test_support::Harness::from_project(plaque);
    let offered = |h: &dc_app::test_support::Harness, id: &str| -> Vec<String> {
        editor::earlier_pockets(h.app.project(), &op_of(h, id))
            .into_iter()
            .map(|(id, name)| format!("{id} {name}"))
            .collect()
    };
    assert!(offered(&h, "op1").is_empty(), "the first Pocket has none");
    assert_eq!(offered(&h, "op2"), ["op1 Panel"]);
    assert_eq!(
        offered(&h, "op7"),
        ["op1 Panel", "op2 Square recess"],
        "not itself, not the disabled Pocket"
    );
    assert!(
        offered(&h, "op4").is_empty(),
        "a Profile rests on nothing, and has no row"
    );
    assert!(
        fields::rows(&op_of(&h, "op4"))
            .iter()
            .all(|r| r.key != "rest_of")
    );

    let finish = op_of(&h, "op7");
    let row = row_of(&finish, "rest_of");
    assert!(matches!(row.kind, FieldKind::EarlierPocket));
    assert_eq!(row.group, Group::Strategy);
    let label = {
        let edit =
            editor::set_earlier_pocket(&finish, row, Some(&dc_project::OperationId::new("op1")));
        run_edit(&mut h, edit)
    };
    assert!(label.ends_with("of “Finish”"), "{label}");
    let Operation::Pocket(rest) = op_of(&h, "op7") else {
        panic!("still a Pocket");
    };
    assert_eq!(
        rest.rest_of.as_ref().map(dc_project::OperationId::as_str),
        Some("op1")
    );
    assert!(
        !h.warnings()
            .iter()
            .any(|f| f.code.as_deref() == Some("rest_of_invalid")),
        "an earlier enabled Pocket of the same shapes is valid: {:?}",
        h.warnings()
    );
    assert_eq!(
        editor::set_earlier_pocket(
            &op_of(&h, "op7"),
            row,
            Some(&dc_project::OperationId::new("op1"))
        )
        .unwrap(),
        None,
        "choosing it again is no step"
    );
    {
        let edit = editor::set_earlier_pocket(&op_of(&h, "op7"), row, None);
        run_edit(&mut h, edit)
    };
    let Operation::Pocket(cleared) = op_of(&h, "op7") else {
        panic!("still a Pocket");
    };
    assert_eq!(cleared.rest_of, None);

    // A hand-edited file's later Pocket is kept and reported under the row.
    let panel = op_of(&h, "op1");
    let later = fields::set(&panel, "rest_of", Value::from("op7")).unwrap();
    h.run(Command::UpdateOperation(later.clone())).unwrap();
    let located = editor::Located::of(h.warnings(), &later);
    let status = located
        .status(row_of(&later, "rest_of"))
        .expect("validation's message is under the row");
    assert_eq!(status.tier, Tier::Error);
}

/// Capability 68's Profile line, "Near a point: typed or clicked": with
/// the start point *Near a point*, its pick row takes a click on the
/// Viewport, and the click writes `start.near` as the project point the
/// camera puts under it (`Camera::to_world`, the one Y flip), in mm
/// whatever the display units, one undo step. Choosing Near writes the
/// stock's centre first; Auto and First vertex have no point to pick, and
/// a row that is not a pick refuses one.
#[test]
fn start_point_near_can_be_clicked_on_the_viewport() {
    let mut h = dc_app::test_support::Harness::from_project(common::plaque());
    let cut_out = op_of(&h, "op4");
    assert!(
        fields::rows(&cut_out)
            .iter()
            .all(|r| !r.key.starts_with("start.near")),
        "an automatic start has no point"
    );
    let start = row_of(&cut_out, "start");
    let near_index = match start.kind {
        FieldKind::Choice(options) => options.iter().position(|o| o.tag == "near").unwrap(),
        _ => panic!("the start point is a choice"),
    };
    {
        let edit = editor::choose(h.app.project(), &cut_out, start, near_index);
        run_edit(&mut h, edit)
    };
    let near = op_of(&h, "op4");
    let Operation::Profile(profile) = &near else {
        panic!("still a Profile");
    };
    // The plaque's stock is 170 × 120 mm.
    assert_eq!(
        profile.start,
        dc_project::StartAt::Near {
            x_mm: 85.0,
            y_mm: 60.0
        },
        "Near starts at the stock's centre"
    );
    let pick = row_of(&near, "start.near");
    assert!(matches!(pick.kind, FieldKind::PointPick));
    assert_eq!(pick.group, Group::Strategy);

    // The Viewport's camera, fitted to the plaque in an 800 × 600 pane.
    let mut camera = h.app.view().camera;
    camera.viewport_px = dc_geometry::Vec2::new(800.0, 600.0);
    camera.fit(dc_app::viewport::camera::fit_bounds(
        h.app.project(),
        h.app.scene(),
    ));
    let want = dc_geometry::Point::new(20.0, 30.0);
    let at = camera.to_screen(want);
    let clicked = camera.to_world(dc_app::Pos {
        x_px: at.x_px.round(),
        y_px: at.y_px.round(),
    });
    let label = run_edit(&mut h, editor::pick_point(&near, pick, clicked));
    assert_eq!(label, "Set start of “Cut out”");
    let picked = op_of(&h, "op4");
    let Operation::Profile(profile) = &picked else {
        panic!("still a Profile");
    };
    let dc_project::StartAt::Near { x_mm, y_mm } = profile.start else {
        panic!("still Near: {:?}", profile.start);
    };
    common::assert_near(
        dc_geometry::Point::new(x_mm, y_mm),
        clicked,
        1e-9,
        "the start is the point under the click",
    );
    common::assert_near(clicked, want, 0.5, "the camera maps the click back");
    assert_eq!(
        editor::value_text(h.app.project(), &picked, row_of(&picked, "start.near.x_mm")),
        dc_app::units::field_text(x_mm, Units::Mm),
        "the typed rows show the clicked point"
    );
    assert_eq!(
        editor::pick_point(&picked, pick, clicked).unwrap(),
        None,
        "the same point again is no step"
    );

    // In an inch project the file still holds millimetres.
    let mut inch = h.app.project().clone();
    inch.display_units = Units::Inch;
    let elsewhere = dc_geometry::Point::new(25.4, 50.8);
    let Some(Command::UpdateOperation(moved)) =
        editor::pick_point(&picked, pick, elsewhere).unwrap()
    else {
        panic!("a click elsewhere moves it");
    };
    let Operation::Profile(profile) = &moved else {
        panic!("still a Profile");
    };
    assert_eq!(
        profile.start,
        dc_project::StartAt::Near {
            x_mm: 25.4,
            y_mm: 50.8
        }
    );
    assert_eq!(
        editor::value_text(&inch, &moved, row_of(&moved, "start.near.x_mm")),
        "1"
    );

    // Only a pick row takes a click.
    assert!(editor::pick_point(&picked, start, clicked).is_err());
}

/// Capability 69 and acceptance 78's request half: the coaster's Profile
/// (`init`'s request of four 8 × 3 mm rect tabs, not on holes, off the
/// corners) edits its tab request through its rows. Off writes `null` and
/// on writes `init`'s request again; count, width, height, shape, on holes
/// and avoid corners write their fields; Distances keeps the size and
/// takes typed distances in the display units; Count again writes `init`'s
/// four. Each edit is one undo step, and the saved file read back by
/// `dc_project::load` (the CLI's reader) holds the request as edited.
/// Placing it is slice 17's (#546).
#[test]
fn profile_tab_request_round_trips() {
    let mut h = dc_app::test_support::Harness::from_project(common::coaster());
    let id = h.app.project().operations[0].id().as_str().to_owned();
    let saved_tabs = |h: &dc_app::test_support::Harness| -> Option<dc_project::TabSpec> {
        let text = h.save().expect("the project saves");
        let loaded = dc_project::load(text.as_bytes()).expect("and the CLI reads it");
        match loaded
            .project
            .operations
            .iter()
            .find(|o| o.id().as_str() == id)
        {
            Some(Operation::Profile(p)) => p.tabs.clone(),
            other => panic!("the Profile is saved: {other:?}"),
        }
    };
    let init = dc_job::project_from::default_profile(Vec::new(), dc_project::ToolId::new(""))
        .tabs
        .expect("init writes a request");
    assert_eq!(saved_tabs(&h), Some(init.clone()), "init's request");
    let profile = op_of(&h, &id);
    let tabs = row_of(&profile, "tabs");
    assert!(matches!(tabs.kind, FieldKind::TabRequest));
    assert_eq!(tabs.group, Group::Setup, "Setup holds the request (66a)");
    assert!(editor::switched(&profile, tabs));

    // Off is `null`, and its rows go.
    {
        let edit = editor::switch(h.app.project(), &profile, tabs, false);
        run_edit(&mut h, edit)
    };
    assert_eq!(saved_tabs(&h), None);
    let off = op_of(&h, &id);
    assert!(
        fields::rows(&off)
            .iter()
            .all(|r| !r.key.starts_with("tabs.")),
        "no request, no settings"
    );
    // On is `init`'s request.
    {
        let edit = editor::switch(h.app.project(), &off, tabs, true);
        run_edit(&mut h, edit)
    };
    assert_eq!(saved_tabs(&h), Some(init));

    let typed = |h: &mut dc_app::test_support::Harness, key: &str, text: &str| {
        let op = op_of(h, &id);
        let project = h.app.project().clone();
        run_edit(
            h,
            editor::commit_text(&project, &op, row_of(&op, key), text),
        )
    };
    typed(&mut h, "tabs.placement.count", "6");
    typed(&mut h, "tabs.width_mm", "10");
    typed(&mut h, "tabs.height_mm", "2.5");
    let op = op_of(&h, &id);
    let shape = row_of(&op, "tabs.shape");
    {
        let edit = editor::choose(h.app.project(), &op, shape, 1);
        run_edit(&mut h, edit)
    };
    let op = op_of(&h, &id);
    run_edit(
        &mut h,
        editor::set_checked(&op, row_of(&op, "tabs.on_holes"), true),
    );
    let op = op_of(&h, &id);
    run_edit(
        &mut h,
        editor::set_checked(&op, row_of(&op, "tabs.avoid_corners"), false),
    );
    let edited = dc_project::TabSpec {
        placement: dc_project::TabPlacement::Count { count: 6 },
        width_mm: 10.0,
        height_mm: 2.5,
        shape: dc_project::TabShape::Smooth,
        on_holes: true,
        avoid_corners: false,
    };
    assert_eq!(saved_tabs(&h), Some(edited.clone()));

    // Distances keep the size; typed in inches they are saved in mm.
    let op = op_of(&h, &id);
    let placement = row_of(&op, "tabs.placement");
    assert_eq!(editor::choice(&op, placement), Some(0), "Count");
    {
        let edit = editor::choose(h.app.project(), &op, placement, 1);
        run_edit(&mut h, edit)
    };
    let op = op_of(&h, &id);
    assert_eq!(editor::choice(&op, placement), Some(1), "Distances");
    assert!(
        fields::rows(&op)
            .iter()
            .all(|r| r.key != "tabs.placement.count"),
        "the count goes with its variant"
    );
    let distances = row_of(&op, "tabs.placement.distances_mm");
    assert!(matches!(distances.kind, FieldKind::LengthList));
    let mut inch = h.app.project().clone();
    inch.display_units = Units::Inch;
    run_edit(&mut h, editor::commit_text(&inch, &op, distances, "1, 2.5"));
    let op = op_of(&h, &id);
    assert_eq!(editor::value_text(&inch, &op, distances), "1, 2.5");
    assert_eq!(
        editor::value_text(h.app.project(), &op, distances),
        "25.4, 63.5"
    );
    assert_eq!(
        saved_tabs(&h),
        Some(dc_project::TabSpec {
            placement: dc_project::TabPlacement::AtDistances {
                distances_mm: vec![25.4, 63.5]
            },
            ..edited.clone()
        })
    );
    assert!(
        editor::commit_text(h.app.project(), &op, distances, "10, deep").is_err(),
        "every distance is a length"
    );

    // Count again is `init`'s four, the size kept: the request acceptance
    // 78 places.
    {
        let edit = editor::choose(h.app.project(), &op, placement, 0);
        run_edit(&mut h, edit)
    };
    assert_eq!(
        saved_tabs(&h),
        Some(dc_project::TabSpec {
            placement: dc_project::TabPlacement::Count { count: 4 },
            ..edited
        })
    );
    // A count of 0 is the file's, and validation's message is under it;
    // more than 255 is not.
    typed(&mut h, "tabs.placement.count", "0");
    let zero = op_of(&h, &id);
    let status = editor::Located::of(h.warnings(), &zero)
        .status(row_of(&zero, "tabs.placement.count"))
        .expect("a count of 0 is reported under the count");
    assert_eq!(status.tier, Tier::Error);
    assert!(
        editor::commit_text(
            h.app.project(),
            &zero,
            row_of(&zero, "tabs.placement.count"),
            "300"
        )
        .is_err(),
        "a count is at most 255"
    );
}

/// The keys of `op`'s rows, in render order.
fn keys(op: &Operation) -> Vec<&'static str> {
    fields::rows(op).iter().map(|r| r.key).collect()
}

/// The index of the option tagged `tag` of choice row `row`.
fn option(row: &fields::Row, tag: &str) -> usize {
    match row.kind {
        FieldKind::Choice(options) => options
            .iter()
            .position(|o| o.tag == tag)
            .unwrap_or_else(|| panic!("`{}` has no option `{tag}`", row.key)),
        _ => panic!("`{}` is not a choice", row.key),
    }
}

/// Drill `id` of the harness's project, as the saved file reads back
/// through `dc_project::load`, the CLI's reader.
fn saved_drill(h: &dc_app::test_support::Harness, id: &str) -> DrillOp {
    let text = h.save().expect("the project saves");
    let loaded = dc_project::load(text.as_bytes()).expect("and the CLI reads it");
    match loaded
        .project
        .operations
        .into_iter()
        .find(|o| o.id().as_str() == id)
    {
        Some(Operation::Drill(drill)) => drill,
        other => panic!("the Drill is saved: {other:?}"),
    }
}

/// Capability 68's Drill line (mock-up 07): depth, retract height and
/// through-cut allowance under Depth; the cycle, then dwell and *allow
/// tool wider than hole*, under Strategy; safe Z under Heights. The cycle
/// is a variant: Simple shows nothing more; Peck shows its peck depth
/// (the tool's step-down while `null`) and its retract, itself a variant,
/// Full or Chip break with a gap; Countersink shows its mouth diameter,
/// start depth and *start plane cleared externally*, and its derived depth
/// in place of the typed one. Choosing a variant writes its defaults (the
/// chapter's: a full retract, a 0.5 mm gap, a 6 mm mouth at the stock
/// top), one undo step each, and never a depth (S20); the saved file
/// reads back each choice. A countersink never offers *allow tool wider
/// than hole*, which it ignores, unless the file sets it, when the row
/// shows with validation's warning so it can be cleared. The Bore's line:
/// depth, pitch (the tool's step-down while `null`), stock to leave and
/// through-cut allowance under Depth; direction under Strategy.
#[test]
fn drill_cycle_fields_follow_the_cycle() {
    let strings = Strings::english();
    let mut h = dc_app::test_support::Harness::from_project(project());
    let hole = vec![dc_project::InstanceId::new("i4")];
    let command = operations::add(h.app.project(), &strings, Kind::Drill, &hole, &[])
        .expect("a circle takes a Drill");
    h.run(command).unwrap();
    let id = h
        .app
        .project()
        .operations
        .last()
        .unwrap()
        .id()
        .as_str()
        .to_owned();
    // The sign's 1/8 end mill steps 2 mm.
    let new = op_of(&h, &id);
    let edit = editor::set_tool(
        h.app.project(),
        &new,
        row_of(&new, "tool"),
        &dc_project::ToolId::new("t3"),
    );
    run_edit(&mut h, edit);
    let simple = op_of(&h, &id);
    let simple_keys = [
        "targets",
        "tool",
        "cycle",
        "depth_mm",
        "retract_mm",
        "through_cut_allowance_mm",
        "dwell_s",
        "allow_tool_wider_than_hole",
        "safe_z_mm",
        "stop_after",
    ];
    assert_eq!(keys(&simple), simple_keys, "a simple Drill");
    for (key, group) in [
        ("cycle", Group::Setup),
        ("depth_mm", Group::Setup),
        ("retract_mm", Group::Depth),
        ("through_cut_allowance_mm", Group::Depth),
        ("dwell_s", Group::Strategy),
        ("allow_tool_wider_than_hole", Group::Strategy),
        ("safe_z_mm", Group::Heights),
    ] {
        assert_eq!(row_of(&simple, key).group, group, "`{key}`");
    }
    assert_eq!(row_of(&simple, "dwell_s").unit(), fields::Unit::Seconds);
    assert_eq!(row_of(&simple, "retract_mm").unit(), fields::Unit::Length);
    let cycle = row_of(&simple, "cycle");
    assert_eq!(
        editor::choice(&simple, cycle),
        Some(option(cycle, "simple"))
    );
    let drill = |h: &dc_app::test_support::Harness| match op_of(h, &id) {
        Operation::Drill(drill) => drill,
        other => panic!("still a Drill: {other:?}"),
    };

    // Peck: the tool's step-down, a full retract.
    let label = {
        let edit = editor::choose(h.app.project(), &simple, cycle, option(cycle, "peck"));
        run_edit(&mut h, edit)
    };
    assert!(label.starts_with("Set cycle of"), "{label}");
    assert_eq!(
        drill(&h).cycle,
        DrillCycle::Peck {
            peck_depth_mm: None,
            retract: PeckRetract::Full
        }
    );
    assert_eq!(
        drill(&h).depth.and_then(Depth::mm),
        None,
        "no depth of the app's own (S20)"
    );
    let peck = op_of(&h, &id);
    assert_eq!(
        keys(&peck),
        [
            "targets",
            "tool",
            "cycle",
            "depth_mm",
            "retract_mm",
            "through_cut_allowance_mm",
            "cycle.peck.peck_depth_mm",
            "cycle.peck.retract",
            "dwell_s",
            "allow_tool_wider_than_hole",
            "safe_z_mm",
            "stop_after",
        ]
    );
    let peck_depth = row_of(&peck, "cycle.peck.peck_depth_mm");
    assert_eq!(peck_depth.group, Group::Strategy);
    assert_eq!(peck_depth.tool_default, Some(fields::ToolDefault::StepDown));
    assert_eq!(
        editor::placeholder(h.app.project(), &strings, &peck, peck_depth).as_deref(),
        Some("tool's: 2 mm")
    );
    {
        let edit = editor::commit_text(h.app.project(), &peck, peck_depth, "3");
        run_edit(&mut h, edit)
    };
    let pecked = op_of(&h, &id);
    assert_eq!(
        drill(&h).cycle,
        DrillCycle::Peck {
            peck_depth_mm: Some(3.0),
            retract: PeckRetract::Full
        }
    );
    run_edit(&mut h, editor::reset(&pecked, peck_depth));
    assert_eq!(op_of(&h, &id), peck, "⟲ writes null again");

    // The retract is a variant inside the cycle's: Chip break writes the
    // chapter's 0.5 mm gap, and its gap row comes with it.
    let retract = row_of(&peck, "cycle.peck.retract");
    assert_eq!(retract.group, Group::Strategy);
    assert_eq!(
        editor::choice(&peck, retract),
        Some(option(retract, "full"))
    );
    {
        let edit = editor::choose(
            h.app.project(),
            &peck,
            retract,
            option(retract, "chip_break"),
        );
        run_edit(&mut h, edit)
    };
    assert_eq!(
        drill(&h).cycle,
        DrillCycle::Peck {
            peck_depth_mm: None,
            retract: PeckRetract::ChipBreak { gap_mm: 0.5 }
        }
    );
    let chip = op_of(&h, &id);
    let gap = row_of(&chip, "cycle.peck.retract.chip_break.gap_mm");
    assert_eq!(gap.unit(), fields::Unit::Length);
    {
        let edit = editor::commit_text(h.app.project(), &chip, gap, "0.8");
        run_edit(&mut h, edit)
    };
    assert_eq!(
        saved_drill(&h, &id).cycle,
        DrillCycle::Peck {
            peck_depth_mm: None,
            retract: PeckRetract::ChipBreak { gap_mm: 0.8 }
        },
        "the CLI reads the chip break back"
    );
    let chip = op_of(&h, &id);
    {
        let edit = editor::choose(h.app.project(), &chip, retract, option(retract, "full"));
        run_edit(&mut h, edit)
    };
    assert!(
        keys(&op_of(&h, &id))
            .iter()
            .all(|k| !k.starts_with("cycle.peck.retract.")),
        "Full has no gap"
    );

    // Countersink: the chapter's 6 mm mouth at the stock top; the typed
    // depth and *allow tool wider than hole* give way to the derived depth.
    let full = op_of(&h, &id);
    {
        let edit = editor::choose(h.app.project(), &full, cycle, option(cycle, "countersink"));
        run_edit(&mut h, edit)
    };
    assert_eq!(
        drill(&h).cycle,
        DrillCycle::Countersink {
            diameter_mm: 6.0,
            start_depth_mm: 0.0,
            start_plane_cleared_externally: false
        }
    );
    assert_eq!(
        drill(&h).depth.and_then(Depth::mm),
        None,
        "no depth of the app's own (S20)"
    );
    let sink = op_of(&h, &id);
    assert_eq!(
        keys(&sink),
        [
            "targets",
            "tool",
            "cycle",
            "cycle.countersink.diameter_mm",
            "cycle.countersink",
            "retract_mm",
            "through_cut_allowance_mm",
            "cycle.countersink.start_depth_mm",
            "cycle.countersink.start_plane_cleared_externally",
            "dwell_s",
            "safe_z_mm",
            "stop_after",
        ]
    );
    assert_eq!(row_of(&sink, "cycle.countersink").group, Group::Setup);
    assert_eq!(
        row_of(&sink, "cycle.countersink.diameter_mm").group,
        Group::Setup
    );
    for key in [
        "cycle.countersink.start_depth_mm",
        "cycle.countersink.start_plane_cleared_externally",
    ] {
        assert_eq!(row_of(&sink, key).group, Group::Strategy, "`{key}`");
    }
    assert_eq!(
        saved_drill(&h, &id).cycle,
        drill(&h).cycle,
        "the CLI reads the countersink back"
    );

    // A file's `allow_tool_wider_than_hole: true` on a countersink shows,
    // with validation's warning under it, until it is cleared.
    let widened = fields::set(&sink, "allow_tool_wider_than_hole", Value::Bool(true)).unwrap();
    h.run(Command::UpdateOperation(widened.clone())).unwrap();
    let allow = row_of(&widened, "allow_tool_wider_than_hole");
    let status = editor::Located::of(h.warnings(), &widened)
        .status(allow)
        .expect("countersink_ignores_tool_width is under the row");
    assert_eq!(status.tier, Tier::Warning);
    run_edit(&mut h, editor::set_checked(&widened, allow, false));
    assert!(
        keys(&op_of(&h, &id))
            .iter()
            .all(|k| *k != "allow_tool_wider_than_hole"),
        "cleared, it is not offered again"
    );

    // Simple again: no cycle rows, the typed depth back, still unset.
    let sink = op_of(&h, &id);
    {
        let edit = editor::choose(h.app.project(), &sink, cycle, option(cycle, "simple"));
        run_edit(&mut h, edit)
    };
    assert_eq!(keys(&op_of(&h, &id)), simple_keys);
    let saved = saved_drill(&h, &id);
    assert_eq!(saved.cycle, DrillCycle::Simple);
    assert_eq!(saved.depth.and_then(Depth::mm), None);

    // The Bore's line.
    let command = operations::add(h.app.project(), &strings, Kind::Bore, &hole, &[])
        .expect("a circle takes a Bore");
    h.run(command).unwrap();
    let bore = h.app.project().operations.last().unwrap().clone();
    assert_eq!(
        keys(&bore),
        [
            "targets",
            "tool",
            "depth_mm",
            "pitch_mm",
            "stock_to_leave_mm",
            "through_cut_allowance_mm",
            "direction",
            "safe_z_mm",
            "stop_after",
        ]
    );
    for (key, group) in [
        ("depth_mm", Group::Setup),
        ("pitch_mm", Group::Depth),
        ("stock_to_leave_mm", Group::Depth),
        ("through_cut_allowance_mm", Group::Depth),
        ("direction", Group::Strategy),
        ("safe_z_mm", Group::Heights),
    ] {
        assert_eq!(row_of(&bore, key).group, group, "`{key}`");
    }
    let pitch = row_of(&bore, "pitch_mm");
    assert_eq!(pitch.tool_default, Some(fields::ToolDefault::StepDown));
    {
        let edit = editor::set_tool(
            h.app.project(),
            &bore,
            row_of(&bore, "tool"),
            &dc_project::ToolId::new("t3"),
        );
        run_edit(&mut h, edit)
    };
    let bore = h.app.project().operations.last().unwrap().clone();
    assert_eq!(
        editor::placeholder(h.app.project(), &strings, &bore, pitch).as_deref(),
        Some("tool's: 2 mm")
    );
}

/// S18 and capability 68's Drill line (mock-up 07): a countersink's depth
/// is derived from its mouth and the V-bit's angle, `start_depth_mm +
/// diameter_mm / (2 · tan(α/2))` below the stock top (the depth `export`
/// states), and shown read-only in the Depth group where the typed depth
/// would be; it is never typed and never stored, so the file's `depth_mm`
/// stays `null`. It follows the mouth, the start depth and the display
/// units. With a tool that is not a V-bit there is no depth: the row shows
/// validation's message instead of a number.
#[test]
fn countersink_depth_is_derived_and_read_only() {
    let strings = Strings::english();
    let mut h = dc_app::test_support::Harness::from_project(project());
    // The sign's Countersinks: a 6 mm mouth 2.5 mm down, the 90° V-bit.
    let sink = op_of(&h, "op5");
    let Operation::Drill(drill) = &sink else {
        panic!("op5 is a Drill");
    };
    assert!(drill.cycle.is_countersink());
    assert_eq!(drill.depth.and_then(Depth::mm), None);
    assert!(
        keys(&sink).iter().all(|k| *k != "depth_mm"),
        "the typed depth is not offered"
    );
    let derived = row_of(&sink, "cycle.countersink");
    assert!(matches!(derived.kind, FieldKind::CountersinkDepth));
    assert_eq!(derived.group, Group::Setup);
    assert_eq!(strings.get(derived.label), "Depth");
    assert_eq!(derived.unit(), fields::Unit::Length);
    let setup: Vec<&str> = fields::groups(&sink)
        .into_iter()
        .find(|(g, _)| *g == Group::Setup)
        .expect("a Setup group")
        .1
        .iter()
        .map(|r| r.key)
        .collect();
    assert_eq!(
        setup.last(),
        Some(&"cycle.countersink"),
        "in the depth's place, after the mouth (capability 66a)"
    );

    let tip = 2.5 + dc_project::countersink_depth_mm(6.0, 90.0).unwrap();
    let at = editor::countersink_depth_mm(h.app.project(), &sink).expect("a V-bit's depth");
    assert!((at - tip).abs() < 1e-9, "{at} = {tip}");
    assert_eq!(
        editor::derived(h.app.project(), &strings, h.warnings(), &sink, derived),
        Some(Ok("derived: 5.5".to_owned()))
    );
    let mut inch = h.app.project().clone();
    inch.display_units = Units::Inch;
    assert_eq!(
        editor::derived(&inch, &strings, h.warnings(), &sink, derived),
        Some(Ok(format!(
            "derived: {}",
            dc_app::units::field_text(tip, Units::Inch)
        )))
    );
    // Only the derived row is derived.
    assert_eq!(
        editor::derived(
            h.app.project(),
            &strings,
            h.warnings(),
            &sink,
            row_of(&sink, "retract_mm")
        ),
        None
    );

    // Read-only: nothing typed, no placeholder, nothing to reset.
    assert!(editor::commit_text(h.app.project(), &sink, derived, "4").is_err());
    assert_eq!(
        editor::placeholder(h.app.project(), &strings, &sink, derived),
        None
    );
    assert!(!editor::can_reset(&sink, derived));
    assert!(editor::reset(&sink, derived).unwrap().is_none());

    // It follows the mouth and the start depth.
    {
        let edit = editor::commit_text(
            h.app.project(),
            &sink,
            row_of(&sink, "cycle.countersink.diameter_mm"),
            "4",
        );
        run_edit(&mut h, edit)
    };
    let sink = op_of(&h, "op5");
    assert_eq!(
        editor::derived(h.app.project(), &strings, h.warnings(), &sink, derived),
        Some(Ok("derived: 4.5".to_owned()))
    );
    {
        let edit = editor::commit_text(
            h.app.project(),
            &sink,
            row_of(&sink, "cycle.countersink.start_depth_mm"),
            "0",
        );
        run_edit(&mut h, edit)
    };
    let sink = op_of(&h, "op5");
    assert_eq!(
        editor::derived(h.app.project(), &strings, h.warnings(), &sink, derived),
        Some(Ok("derived: 2".to_owned()))
    );
    assert_eq!(
        saved_drill(&h, "op5").depth.and_then(Depth::mm),
        None,
        "the derived depth is shown, never stored"
    );

    // Not a V-bit: validation's message in place of the number.
    let edit = editor::set_tool(
        h.app.project(),
        &sink,
        row_of(&sink, "tool"),
        &dc_project::ToolId::new("t3"),
    );
    run_edit(&mut h, edit);
    let sink = op_of(&h, "op5");
    assert_eq!(editor::countersink_depth_mm(h.app.project(), &sink), None);
    let needs = h
        .warnings()
        .iter()
        .find(|f| f.field.as_deref() == Some("operations[op5].tool") && f.tier == Tier::Error)
        .expect("validation's countersink_needs_v_bit")
        .clone();
    assert!(needs.message.contains("use a V-bit"), "{}", needs.message);
    assert_eq!(
        editor::derived(h.app.project(), &strings, h.warnings(), &sink, derived),
        Some(Err(needs.message))
    );
    // Disabled, validation says nothing of it; the row still says why.
    let off = fields::set(&sink, "enabled", Value::Bool(false)).unwrap();
    assert_eq!(
        editor::derived(h.app.project(), &strings, &[], &off, derived),
        Some(Err(strings.get(StrKey::EditorDerivedNeedsVBit).to_owned()))
    );
    assert_eq!(saved_drill(&h, "op5").depth.and_then(Depth::mm), None);
}

/// Capability 67 and the issue: the generator's warnings about a target
/// the kind cannot cut name the operation and the shape but no field, and
/// the editor draws them under the Targets group: a Drill's
/// `drill_target_not_circle` (the plaque's square) and
/// `drill_hole_too_small` (a 5 mm hole and the 1/4 end mill), and a Bore's
/// `bore_no_room` (the same hole) and `bore_leaves_core` (the 20 mm
/// island). A closed Targets group counts them.
#[test]
fn drill_and_bore_target_warnings_land_under_targets() {
    let strings = Strings::english();
    let mut plaque = common::plaque();
    let targets: Vec<dc_project::InstanceId> = ["i4", "i5"]
        .into_iter()
        .map(dc_project::InstanceId::new)
        .collect();
    let Some(Operation::Drill(mut drill)) =
        operations::new_operation(&plaque, &strings, Kind::Drill, &targets)
    else {
        panic!("a new Drill");
    };
    drill.tool = dc_project::ToolId::new("t2");
    drill.depth = Some(Depth::Mm(6.0));
    let drill_id = drill.id.as_str().to_owned();
    plaque.operations.push(Operation::Drill(drill));
    for op in &mut plaque.operations {
        if let Operation::Bore(bore) = op {
            bore.tool = dc_project::ToolId::new("t2");
            bore.targets = ["i5", "i3"]
                .into_iter()
                .map(dc_project::InstanceId::new)
                .collect();
        }
    }
    let mut h = dc_app::test_support::Harness::from_project(plaque);
    h.generate();
    for (id, codes) in [
        (
            drill_id.as_str(),
            ["drill_target_not_circle", "drill_hole_too_small"],
        ),
        ("op3", ["bore_no_room", "bore_leaves_core"]),
    ] {
        let op = op_of(&h, id);
        let mine: Vec<&dc_job::Finding> = h
            .warnings()
            .iter()
            .filter(|f| f.op.as_ref() == Some(op.id()) && f.field.is_none())
            .collect();
        for code in codes {
            assert!(
                mine.iter().any(|f| f.code.as_deref() == Some(code)),
                "{id}: generation warns {code}: {mine:?}"
            );
        }
        let located = editor::Located::of(h.warnings(), &op);
        let status = located
            .status(row_of(&op, "targets"))
            .expect("the warnings are under the Targets group");
        assert_eq!(status.tier, Tier::Warning);
        assert!(
            mine.iter().any(|f| f.message == status.message
                && f.code.as_deref().is_some_and(|c| codes.contains(&c))),
            "{id}: {}",
            status.message
        );
        let (tier, count) = located
            .group(Group::Setup)
            .expect("Setup, which holds the Targets row, counts them");
        assert_ne!(tier, Tier::Hint, "{id}");
        assert!(count >= codes.len(), "{id}: {count}");
    }
}

// ── Slice 13 (#542): the V-Carve editor and the clearing-pass list. ───

/// The tools of `op`'s clearing passes, by id.
fn pass_tools(op: &Operation, list: &fields::Row) -> Vec<String> {
    clearing::passes(op, list)
        .iter()
        .map(|p| p.tool.as_str().to_owned())
        .collect()
}

/// The findings of `h` with `code`.
fn coded(h: &dc_app::test_support::Harness, code: &str) -> Vec<dc_job::Finding> {
    h.warnings()
        .iter()
        .filter(|f| f.code.as_deref() == Some(code))
        .cloned()
        .collect()
}

/// A clearing pass of `tool`, as the chapter's first.
fn pass(tool: &str) -> dc_project::ClearingPass {
    dc_project::ClearingPass {
        tool: dc_project::ToolId::new(tool),
        strategy: dc_project::ClearanceStrategy::Offset,
        direction: dc_project::CutDirection::Climb,
        entry: Entry::Plunge,
    }
}

/// Acceptance 75 (capability 70): on the sign's Lettering (no flat depth,
/// no passes), typing a flat depth and pressing *Add pass* twice writes
/// the 6.35 mm end mill's pass and then the 3.175 mm one's, in that order
/// in the file, each with `init`'s direction and entry and an offset
/// clearance. Dragging the smaller above the larger is one step and shows
/// `clearing_not_descending` under the list, as `check` reports it; undo
/// puts the order back in one step. Dropping a pass where it was is no
/// step, and *Remove* drops one pass.
#[test]
fn clearing_list_orders_and_warns() {
    let mut h = dc_app::test_support::Harness::from_project(project());
    let lettering = op_of(&h, "op3");
    let list = row_of(&lettering, "clearing");
    assert!(matches!(list.kind, FieldKind::ClearingList));
    assert_eq!(
        list.group,
        Group::Setup,
        "a V-Carve's passes are Setup's (66a)"
    );
    assert!(clearing::passes(&lettering, list).is_empty());

    // The floor to clear: the flat depth is off at `null` until typed.
    let flat = row_of(&lettering, "flat_depth_mm");
    assert!(matches!(flat.kind, FieldKind::SwitchedLength));
    assert_eq!(flat.group, Group::Setup);
    assert!(!editor::switched(&lettering, flat));
    let typed = editor::commit_text(h.app.project(), &lettering, flat, "2.5");
    run_edit(&mut h, typed);
    assert!(editor::switched(&op_of(&h, "op3"), flat));

    for _ in 0..2 {
        let op = op_of(&h, "op3");
        let add = clearing::add(h.app.project(), &op, list);
        run_edit(&mut h, add);
    }
    let op = op_of(&h, "op3");
    assert_eq!(
        pass_tools(&op, list),
        ["t1", "t3"],
        "6.35 mm, then 3.175 mm"
    );
    let init = dc_job::project_from::default_profile(Vec::new(), dc_project::ToolId::new(""));
    for added in clearing::passes(&op, list) {
        assert_eq!(added.strategy, dc_project::ClearanceStrategy::Offset);
        assert_eq!(added.direction, init.direction);
        assert_eq!(added.entry, init.entry);
    }
    let saved = dc_project::load(h.save().unwrap().as_bytes())
        .expect("the project loads")
        .project;
    let Some(Operation::VCarve(carve)) = saved.operations.iter().find(|o| o.id().as_str() == "op3")
    else {
        panic!("the Lettering is saved");
    };
    let in_file: Vec<&str> = carve.clearing.iter().map(|p| p.tool.as_str()).collect();
    assert_eq!(in_file, ["t1", "t3"], "the file holds them in that order");
    assert!(coded(&h, "clearing_not_descending").is_empty());

    // The smaller dragged above the larger: one step, and the warning.
    let undo_before = h.app.undo_label().map(str::to_owned);
    let drag = clearing::reorder(&op, list, 1, 0);
    run_edit(&mut h, drag);
    let op = op_of(&h, "op3");
    assert_eq!(pass_tools(&op, list), ["t3", "t1"]);
    let found = coded(&h, "clearing_not_descending");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].tier, Tier::Warning);
    assert_eq!(
        found[0].field.as_deref(),
        Some("operations[op3].clearing[1].tool")
    );
    let located = editor::Located::of(h.warnings(), &op);
    assert!(
        located
            .all(list)
            .iter()
            .any(|s| s.tier == Tier::Warning && s.message == found[0].message),
        "under the list"
    );
    let built = dc_job::build(
        h.app.project(),
        dc_job::ProgramSplit::ProjectDefault,
        dc_app::test_support::DATE,
    );
    assert!(
        built
            .findings
            .warnings
            .iter()
            .any(|w| w.code.as_deref() == Some("clearing_not_descending")
                && w.message == found[0].message),
        "as check reports it"
    );
    assert_eq!(
        clearing::reorder(&op, list, 0, 0).unwrap(),
        None,
        "dropped where it was"
    );
    h.app.undo();
    assert_eq!(pass_tools(&op_of(&h, "op3"), list), ["t1", "t3"]);
    assert_eq!(
        h.app.undo_label().map(str::to_owned),
        undo_before,
        "the drag was one step"
    );
    assert!(coded(&h, "clearing_not_descending").is_empty());

    let op = op_of(&h, "op3");
    assert!(clearing::remove(&op, list, 5).is_err(), "no such pass");
    let remove = clearing::remove(&op, list, 1);
    run_edit(&mut h, remove);
    assert_eq!(pass_tools(&op_of(&h, "op3"), list), ["t1"]);
}

/// Capability 70's *Add pass*: the end mill just smaller than the
/// smallest pass's, the largest end mill for the first pass (the first
/// listed of equals), never another cutter; when none is smaller the pass
/// names no tool and validation says so under the list
/// (`clearing_dangling_tool`).
#[test]
fn add_pass_picks_the_next_smaller_end_mill() {
    let base = project();
    let id = |s: &str| Some(dc_project::ToolId::new(s));
    // The sign's end mills: t1 and t2 6.35 mm, t3 3.175 mm; t4 a 6.35 mm
    // V-bit.
    assert_eq!(clearing::next_smaller_end_mill(&base, &[]), id("t1"));
    assert_eq!(
        clearing::next_smaller_end_mill(&base, &[pass("t2")]),
        id("t3")
    );
    assert_eq!(
        clearing::next_smaller_end_mill(&base, &[pass("t2"), pass("t3")]),
        None
    );
    assert_eq!(
        clearing::next_smaller_end_mill(&base, &[pass("t3"), pass("t2")]),
        None,
        "smaller than every pass, not only the last"
    );
    assert_eq!(
        clearing::next_smaller_end_mill(&base, &[pass("t2"), pass("")]),
        id("t3"),
        "a pass with no tool does not count"
    );
    // A smaller ball nose is not an end mill.
    let mut with_ball = base.clone();
    let mut ball = with_ball.tools[2].clone();
    ball.id = dc_project::ToolId::new("t9");
    ball.cutter = ToolKind::BallNose;
    ball.diameter_mm = 1.5;
    with_ball.tools.push(ball);
    assert_eq!(
        clearing::next_smaller_end_mill(&with_ball, &[pass("t3")]),
        None
    );
    // No end mill at all: the first pass names none.
    let mut no_mills = base.clone();
    no_mills.tools.retain(|t| t.cutter != ToolKind::EndMill);
    assert_eq!(clearing::next_smaller_end_mill(&no_mills, &[]), None);

    // Through the list: the Background's 6.35 mm pass, then 3.175 mm,
    // then none.
    let mut h = dc_app::test_support::Harness::from_project(base);
    let background = op_of(&h, "op2");
    let list = row_of(&background, "clearing");
    assert_eq!(pass_tools(&background, list), ["t2"]);
    for _ in 0..2 {
        let op = op_of(&h, "op2");
        let add = clearing::add(h.app.project(), &op, list);
        run_edit(&mut h, add);
    }
    let op = op_of(&h, "op2");
    assert_eq!(pass_tools(&op, list), ["t2", "t3", ""]);
    // `clearing_dangling_tool` is an error, which carries no code.
    let dangling: Vec<dc_job::Finding> = h
        .warnings()
        .iter()
        .filter(|f| f.field.as_deref() == Some("operations[op2].clearing[2].tool"))
        .cloned()
        .collect();
    assert_eq!(dangling.len(), 1, "{dangling:?}");
    assert_eq!(dangling[0].tier, Tier::Error);
    assert!(
        dangling[0].message.contains("which does not exist"),
        "{}",
        dangling[0].message
    );
    assert!(
        editor::Located::of(h.warnings(), &op)
            .all(list)
            .iter()
            .any(|s| s.tier == Tier::Error && s.message == dangling[0].message),
        "validation says so under the list"
    );
}

/// The rows of one clearing pass (capability 70: tool, clearance strategy,
/// direction, entry) are a table of their own, edited at the pass's key
/// path (`clearing[1].strategy`) through the editor's own functions: every
/// leaf of every pass the table's choices reach has a row, each choice
/// writes only its pass, and the tool picker offers the project's end
/// mills only.
#[test]
fn clearing_pass_rows_cover_a_pass() {
    let mut h = dc_app::test_support::Harness::from_project(project());
    let background = op_of(&h, "op2");
    let list = row_of(&background, "clearing");
    let add = clearing::add(h.app.project(), &background, list);
    run_edit(&mut h, add);
    let op = op_of(&h, "op2");
    let project = h.app.project().clone();

    let offered: Vec<&str> = clearing::tools(&project)
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    assert_eq!(offered, ["t1", "t2", "t3"], "end mills only");

    // Every option of every choice, on the second pass.
    let mut records = vec![op.clone()];
    for slot in clearing::rows(&op, list, 1) {
        assert!(slot.key().starts_with("clearing[1]."), "{}", slot.key());
        if let FieldKind::Choice(options) = slot.row.kind {
            for i in 0..options.len() {
                if let Some(Command::UpdateOperation(next)) = slot.choose(&project, &op, i).unwrap()
                {
                    assert_eq!(
                        clearing::passes(&next, list)[0],
                        clearing::passes(&op, list)[0],
                        "`{}` writes only its pass",
                        slot.key()
                    );
                    records.push(next);
                }
            }
        }
    }
    let mut reached: BTreeSet<String> = BTreeSet::new();
    for record in &records {
        let passes = clearing::passes(record, list);
        for (index, each) in passes.iter().enumerate() {
            let value = serde_json::to_value(each).unwrap();
            let mut found = BTreeSet::new();
            leaves(&value, "", &mut found);
            let keys: Vec<&str> = clearing::rows(record, list, index)
                .iter()
                .map(|s| s.row.key)
                .collect();
            for leaf in found {
                assert!(
                    clearing::PASS.iter().any(|r| r.key == leaf),
                    "pass leaf `{leaf}` has no row"
                );
                assert!(keys.contains(&leaf.as_str()), "`{leaf}` applies");
                reached.insert(leaf);
            }
        }
    }
    for row in clearing::PASS {
        assert!(
            reached.contains(row.key),
            "pass row `{}` is reached",
            row.key
        );
    }

    // A raster at 30° on the second pass, typed; then the first end mill.
    let strategy = clearing::rows(&op, list, 1)
        .into_iter()
        .find(|s| s.row.key == "strategy")
        .unwrap();
    let raster = strategy.choose(&project, &op, 1);
    run_edit(&mut h, raster);
    let op = op_of(&h, "op2");
    let angle = clearing::rows(&op, list, 1)
        .into_iter()
        .find(|s| s.row.key == "strategy.raster.angle_deg")
        .expect("the raster's angle follows its strategy");
    let typed = angle.commit_text(&project, &op, "30");
    run_edit(&mut h, typed);
    let op = op_of(&h, "op2");
    assert_eq!(
        clearing::passes(&op, list)[1].strategy,
        dc_project::ClearanceStrategy::Raster { angle_deg: 30.0 }
    );
    assert_eq!(angle.value_text(&project, &op), "30");
    let tool = clearing::rows(&op, list, 1)
        .into_iter()
        .find(|s| s.row.key == "tool")
        .unwrap();
    let picked = tool.set_tool(&project, &op, &dc_project::ToolId::new("t1"));
    run_edit(&mut h, picked);
    assert_eq!(pass_tools(&op_of(&h, "op2"), list), ["t2", "t1"]);
}

/// The editor's status line is `check`'s carve summary for the edited
/// operation, from the generation results the app already holds: the
/// sign's two V-Carves' lines equal those `check` prints (deepest cut,
/// flat floor, and the ridges where no clearing pass reaches); a Drill has
/// none; and after an edit the line waits for the carve to regenerate,
/// then is `check`'s for the edited project.
#[test]
fn carve_summary_matches_check() {
    let base = project();
    let check = |project: &Project, id: &str| -> Vec<String> {
        let built = dc_job::build(
            project,
            dc_job::ProgramSplit::ProjectDefault,
            dc_app::test_support::DATE,
        );
        let generated = built.generated.expect("the sign generates");
        dc_job::describe_carves(project, &generated)
            .into_iter()
            .filter(|line| line.starts_with(&format!("V-Carve {id} ")))
            .collect()
    };
    let mut h = dc_app::test_support::Harness::from_project(base.clone());
    let summary = |h: &dc_app::test_support::Harness, id: &str| {
        editor::carve_summary(&h.app, &OperationId::new(id))
    };
    assert!(summary(&h, "op2").is_empty(), "nothing before generation");
    h.generate();
    for id in ["op2", "op3"] {
        let line = check(&base, id);
        assert_eq!(line.len(), 1, "{id}: {line:?}");
        assert_eq!(summary(&h, id), line, "{id}");
    }
    let background = &summary(&h, "op2")[0];
    assert!(background.contains("deepest cut"), "{background}");
    assert!(
        background.contains("clamped at a flat depth of"),
        "{background}"
    );
    assert!(
        background.contains("where no clearing pass reaches"),
        "{background}"
    );
    assert!(summary(&h, "op1").is_empty(), "a Drill has no carve line");

    let lettering = op_of(&h, "op3");
    let flat = row_of(&lettering, "flat_depth_mm");
    let typed = editor::commit_text(h.app.project(), &lettering, flat, "1");
    run_edit(&mut h, typed);
    assert!(summary(&h, "op3").is_empty(), "stale until it regenerates");
    h.generate();
    let edited = h.app.project().clone();
    let line = check(&edited, "op3");
    assert!(line[0].contains("clamped at a flat depth of"), "{line:?}");
    assert_eq!(summary(&h, "op3"), line);
}

/// The lettered inlay fixture: one Inlay (`op1`) cutting the letters D and
/// C into both boards from one set of values (#498): 4 mm deep, a 1 mm
/// glue gap, a 2 mm plug depth, an 8 mm margin, the 60° 6.35 mm V-bit, a
/// 12 mm male board the stock's size, and a cut-out with four tabs.
fn inlay_fixture() -> dc_app::test_support::Harness {
    dc_app::test_support::Harness::from_project(common::load_dcv(&common::fixture("dc.dcv")))
}

/// The texts of `notes`, and whether any is drawn as an alert.
fn texts(notes: &[editor::Note]) -> (Vec<String>, bool) {
    (
        notes.iter().map(|n| n.text.clone()).collect(),
        notes.iter().any(|n| n.alert),
    )
}

/// `check`'s `inlay_male_mirrored` for `project`, as the CLI prints it.
fn cli_mirrored(project: &Project) -> Vec<String> {
    let built = dc_job::build(
        project,
        dc_job::ProgramSplit::ProjectDefault,
        dc_app::test_support::DATE,
    );
    built
        .findings
        .warnings
        .iter()
        .chain(&built.findings.errors)
        .filter(|f| f.code.as_deref() == Some("inlay_male_mirrored"))
        .map(|f| f.message.clone())
        .collect()
}

/// Acceptance 76 (capabilities 68, 68a and 72), the editor's and the
/// Scene's half (the export dialog's rows are slice 18's). The fixture's
/// Inlay shows its values once (no side to choose) and a Male board
/// group. With the male board's thickness cleared, the generator's
/// `inlay_male_board_unset` sits under the thickness, the male board
/// carries no shapes and no runs, and every run is the female's. With it
/// set to 18 mm the male's runs come back tagged with their board, the
/// male board shows the design mirrored as the generator mirrors it, and
/// `inlay_male_mirrored` names the X the CLI prints (55 mm, the board's
/// middle). The derived line under Depth shows the male's start plane
/// (4 − 1 = 3 mm), its band floor (3 + 2 = 5 mm) and the flank's
/// engagement against the 60° bit's cone (5.4993 mm, shown as 5.49), red once a 3 mm plug
/// depth takes it to 6 mm; the base under the band is 18 − 5 = 13 mm,
/// red below 6 mm (`inlay_plug_base_thin`'s threshold). Width and height
/// show *same as stock* while `null` and write `null` back with ⟲.
#[test]
fn inlay_both_boards() {
    let strings = Strings::english();
    let mut h = inlay_fixture();
    let inlay = op_of(&h, "op1");

    // The values once, in capability 68's groups; no side.
    let shown: Vec<(Group, Vec<&str>)> = fields::groups(&inlay)
        .into_iter()
        .map(|(g, rows)| (g, rows.into_iter().map(|r| r.key).collect()))
        .collect();
    assert_eq!(
        shown,
        vec![
            (
                Group::Setup,
                vec![
                    "targets",
                    "tool",
                    "depth_mm",
                    "glue_gap_mm",
                    "plug_depth_mm",
                ]
            ),
            (
                Group::Depth,
                vec![
                    "boundary",
                    "margin_mm",
                    "outline_rounding_mm",
                    "through_cut_allowance_mm",
                    // Its clearing pass and cut-out have depth passes.
                    "depth_passes",
                    "male_board",
                ]
            ),
            // On the model's surface, off: its switch alone
            // (carved-inlay addendum, capability 213).
            (Group::Surface, vec!["surface"]),
            // The board's thickness is the board's, first in its group
            // (the smoke test's item 5): it was a Setup row, where it
            // read as the stock's.
            (
                Group::MaleBoard,
                vec![
                    "male_board.thickness_mm",
                    "male_board.width_mm",
                    "male_board.height_mm",
                ]
            ),
            (Group::Strategy, vec!["step_over_fraction", "clearing"]),
            (
                Group::CutOut,
                vec![
                    "cut_out",
                    "cut_out.tool",
                    "cut_out.tabs",
                    "cut_out.tabs.placement",
                    "cut_out.tabs.placement.count",
                    "cut_out.tabs.width_mm",
                    "cut_out.tabs.height_mm",
                    "cut_out.tabs.shape",
                    "cut_out.tabs.on_holes",
                    "cut_out.tabs.avoid_corners",
                    "cut_out.through_cut_allowance_mm",
                ]
            ),
            (Group::Order, vec!["machining_order", "stop_after"]),
            (Group::Heights, vec!["safe_z_mm"]),
        ]
    );
    assert!(matches!(
        row_of(&inlay, "outline_rounding_mm").kind,
        FieldKind::SwitchedLength
    ));
    assert!(matches!(
        row_of(&inlay, "clearing").kind,
        FieldKind::ClearingList
    ));
    let derived = row_of(&inlay, "male_board");
    assert!(matches!(derived.kind, FieldKind::InlayDerived));
    assert!(editor::commit_text(h.app.project(), &inlay, derived, "4").is_err());
    // Labels unique within the editor (they are the controls' names).
    let mut labels: Vec<&str> = fields::rows(&inlay)
        .iter()
        .map(|r| strings.get(r.label))
        .collect();
    labels.sort_unstable();
    let count = labels.len();
    labels.dedup();
    assert_eq!(labels.len(), count, "{labels:?}");

    // The cut-out's tool picker offers the project's end mills; the
    // Inlay's own, V-bits.
    let offered = |h: &dc_app::test_support::Harness, key: &str| -> Vec<String> {
        let op = op_of(h, "op1");
        editor::offered_for(h.app.project(), &op, row_of(&op, key))
            .iter()
            .map(|t| t.id.as_str().to_owned())
            .collect()
    };
    assert_eq!(offered(&h, "tool"), ["t3"]);
    assert_eq!(offered(&h, "cut_out.tool"), ["t1", "t2"]);
    // One bit for both boards, its cone under the picker.
    let (tool_note, _) = texts(&editor::notes(
        h.app.project(),
        &strings,
        &inlay,
        &editor::Slot::of(row_of(&inlay, "tool")),
    ));
    assert_eq!(tool_note, ["one bit for both boards · cone height 5.49 mm"]);

    // Width and height: the stock's while `null`, typed, and back.
    let width = row_of(&inlay, "male_board.width_mm");
    assert_eq!(
        editor::placeholder(h.app.project(), &strings, &inlay, width).as_deref(),
        Some("same as stock: 110")
    );
    assert_eq!(
        editor::placeholder(
            h.app.project(),
            &strings,
            &inlay,
            row_of(&inlay, "male_board.height_mm")
        )
        .as_deref(),
        Some("same as stock: 80")
    );
    assert!(!editor::can_reset(&inlay, width));
    let edit = editor::commit_text(h.app.project(), &inlay, width, "120");
    run_edit(&mut h, edit);
    let wide = op_of(&h, "op1");
    let Operation::Inlay(board) = &wide else {
        panic!("op1 is an Inlay");
    };
    assert_eq!(board.male_board.width_mm, Some(120.0));
    assert_eq!(
        editor::placeholder(h.app.project(), &strings, &wide, width),
        None
    );
    assert!(editor::can_reset(&wide, width));
    run_edit(&mut h, editor::reset(&wide, width));
    assert_eq!(op_of(&h, "op1"), inlay, "⟲ writes null again");

    // Thickness cleared: the generator's warning under the field, the
    // male board empty, every run the female's.
    let thickness = row_of(&inlay, "male_board.thickness_mm");
    assert_eq!(
        editor::placeholder(h.app.project(), &strings, &inlay, thickness),
        None,
        "required: no default"
    );
    let edit = editor::commit_text(h.app.project(), &inlay, thickness, "");
    run_edit(&mut h, edit);
    let unset = op_of(&h, "op1");
    let Operation::Inlay(cleared) = &unset else {
        panic!("op1 is an Inlay");
    };
    assert_eq!(cleared.male_board.thickness_mm, None);
    h.generate();
    let warning = coded(&h, "inlay_male_board_unset");
    assert_eq!(warning.len(), 1, "{:?}", h.warnings());
    assert_eq!(
        warning[0].field.as_deref(),
        Some("operations[op1].male_board.thickness_mm")
    );
    let located = editor::Located::of(h.warnings(), &unset);
    let under = located
        .status(row_of(&unset, "male_board.thickness_mm"))
        .expect("a message under the thickness");
    assert_eq!(under.message, warning[0].message);
    // The thickness is in the Male board group, which is closed until
    // opened: unset, the group opens by itself and its closed header
    // carries the warning, so the value the male needs is never out of
    // sight (capability 66).
    assert_eq!(
        row_of(&unset, "male_board.thickness_mm").group,
        Group::MaleBoard
    );
    assert!(
        editor::summary::opened(&unset, &located).contains(&Group::MaleBoard),
        "the Male board group opens for its unset thickness"
    );
    assert!(matches!(
        located.group(Group::MaleBoard),
        Some((Tier::Warning, 1))
    ));
    assert!(
        !editor::summary::opened(&inlay, &editor::Located::of(&[], &inlay))
            .contains(&Group::MaleBoard),
        "and stays as the user left it once the thickness is set"
    );
    let scene = h.app.scene();
    let board = scene.male_board().expect("the board is drawn");
    assert!(board.shapes.is_empty(), "the male board is empty");
    assert!(scene.runs().count() > 0);
    assert!(scene.runs().all(|r| r.board == dc_project::Board::Female));
    assert_eq!(scene.runs_on(dc_project::Board::Male).count(), 0);
    assert!(coded(&h, "inlay_male_mirrored").is_empty());
    // No base to show while the board is unmeasured.
    let (base, _) = texts(&editor::notes(
        h.app.project(),
        &strings,
        &unset,
        &editor::Slot::of(row_of(&unset, "male_board.thickness_mm")),
    ));
    assert!(base.is_empty(), "{base:?}");

    // Set to 18 mm: the male's runs, mirrored, on their board.
    let edit = editor::commit_text(h.app.project(), &unset, thickness, "18");
    run_edit(&mut h, edit);
    h.generate();
    assert!(coded(&h, "inlay_male_board_unset").is_empty());
    let both = op_of(&h, "op1");
    let project = h.app.project().clone();
    let scene = h.app.scene();
    assert!(
        scene.runs_on(dc_project::Board::Male).count() > 0,
        "the male's runs"
    );
    assert!(scene.runs_on(dc_project::Board::Female).count() > 0);
    let board = scene.male_board().expect("the male board");
    assert_eq!(board.op, OperationId::new("op1"));
    assert!(!board.shapes.is_empty(), "the design, mirrored");
    let mirrored = coded(&h, "inlay_male_mirrored");
    assert_eq!(mirrored.len(), 1, "{:?}", h.warnings());
    // `check`'s text names the operation by its id; the app shows its
    // name before it (`warnings::present`).
    let printed: Vec<String> = h
        .app
        .findings()
        .warnings
        .iter()
        .filter(|f| f.code.as_deref() == Some("inlay_male_mirrored"))
        .map(|f| f.message.clone())
        .collect();
    assert_eq!(printed, cli_mirrored(&project), "the X the CLI prints");
    assert!(
        mirrored[0]
            .message
            .starts_with("operation `DC` (`op1`) (male board)"),
        "{}",
        mirrored[0].message
    );
    assert!(
        mirrored[0].message.contains("mirrored about X = 55 mm"),
        "{}",
        mirrored[0].message
    );

    // The derived line: start plane, band floor, engagement and cone.
    let planes = editor::male_planes(&project, &both).expect("every value is set");
    assert!((planes.start_plane_mm - 3.0).abs() < 1e-9);
    assert!((planes.band_floor_mm - 5.0).abs() < 1e-9);
    assert!((planes.engagement_mm - 5.0).abs() < 1e-9);
    let cone = 6.35 / (2.0 * 30f64.to_radians().tan());
    assert!((planes.cone_height_mm.unwrap() - cone).abs() < 1e-9);
    assert!(!planes.exceeds_cone());
    let line = |h: &dc_app::test_support::Harness| {
        let op = op_of(h, "op1");
        texts(&editor::notes(
            h.app.project(),
            &strings,
            &op,
            &editor::Slot::of(row_of(&op, "male_board")),
        ))
    };
    assert_eq!(
        line(&h),
        (
            vec![
                "male start plane 3 mm · band floor 5 mm below the board top".to_owned(),
                "flank engagement 5 mm of the 60° bit's 5.49 mm cone".to_owned(),
            ],
            false
        )
    );
    let base = |h: &dc_app::test_support::Harness| {
        let op = op_of(h, "op1");
        texts(&editor::notes(
            h.app.project(),
            &strings,
            &op,
            &editor::Slot::of(row_of(&op, "male_board.thickness_mm")),
        ))
    };
    assert_eq!(
        base(&h),
        (
            vec!["base under the band 13 mm (at least 6 mm)".to_owned()],
            false
        )
    );
    assert_eq!(editor::male_base_mm(&both), Some(13.0));

    // A 3 mm plug depth: the male's flank engages 6 mm, past the cone.
    let edit = editor::commit_text(h.app.project(), &both, row_of(&both, "plug_depth_mm"), "3");
    run_edit(&mut h, edit);
    let deep = op_of(&h, "op1");
    let planes = editor::male_planes(h.app.project(), &deep).unwrap();
    assert!((planes.engagement_mm - 6.0).abs() < 1e-9);
    assert!(planes.exceeds_cone());
    let (lines, alert) = line(&h);
    assert!(alert, "red when the engagement exceeds the cone: {lines:?}");
    assert_eq!(
        lines[1],
        "flank engagement 6 mm of the 60° bit's 5.49 mm cone"
    );
    // Validation agrees: its cone error, on the plug depth.
    h.generate();
    assert!(
        h.warnings().iter().any(
            |f| f.field.as_deref() == Some("operations[op1].plug_depth_mm")
                && f.message.contains("cone")
        ),
        "{:?}",
        h.warnings()
    );

    // A 10 mm male board under a 6 mm floor leaves 4 mm: red, as
    // validation's `inlay_plug_base_thin` warns.
    let edit = editor::commit_text(h.app.project(), &deep, thickness, "10");
    run_edit(&mut h, edit);
    let thin = op_of(&h, "op1");
    assert_eq!(editor::male_base_mm(&thin), Some(4.0));
    assert_eq!(
        base(&h),
        (
            vec!["base under the band 4 mm (at least 6 mm)".to_owned()],
            true
        )
    );
    h.generate();
    assert_eq!(coded(&h, "inlay_plug_base_thin").len(), 1);

    // A value missing: no planes, and the line says what to set.
    let mut bare = thin.clone();
    if let Operation::Inlay(i) = &mut bare {
        i.glue_gap_mm = None;
    }
    assert!(editor::male_planes(h.app.project(), &bare).is_none());
    let (lines, alert) = texts(&editor::notes(
        h.app.project(),
        &strings,
        &bare,
        &editor::Slot::of(row_of(&bare, "male_board")),
    ));
    assert_eq!(
        lines,
        ["set the inlay depth, glue gap and plug depth to see the male's planes"]
    );
    assert!(!alert);
}

/// The smoke test's item 4 (capability 68a): with a boundary chosen, the
/// Band margin and the Outline rounding it replaces are not in use, and
/// the editor says why in their place. Validation is the authority: with
/// a boundary each of the two "does nothing" (`inlay_margin_ignored`),
/// and neither is needed. The Boundary row's choice in the window
/// ([`editor::choose_boundary`]) therefore writes the boundary and clears
/// both, one undo step named for the boundary, so no value the engine
/// ignores stays in the file; choosing *None* puts the rows back in use,
/// with the values they had before the boundary when the window kept
/// them ([`editor::replaced_values`]), and empty when it did not. A
/// hand-edited file that has a boundary and a margin still shows
/// the margin's value and validation's warning under it. The closed
/// group's summary names the boundary and not the margin.
#[test]
fn inlay_boundary_replaces_the_margin_and_the_rounding() {
    let strings = Strings::english();
    let mut h = inlay_fixture();
    let inlay = op_of(&h, "op1");
    let frame = dc_project::InstanceId::new("i3");
    let boundary = row_of(&inlay, "boundary");
    let steps = |h: &dc_app::test_support::Harness| h.app.history().undo_labels().count();

    // No boundary: every row is in use.
    for row in fields::rows(&inlay) {
        assert_eq!(editor::replaced(&inlay, row), None, "{}", row.key);
    }
    assert!(summary_of(&h, Group::Depth).starts_with("Band margin 8 mm"));

    // Chosen in the window: the boundary, and the two it replaces
    // cleared, as one step.
    let before = steps(&h);
    // What the window keeps for the session as the boundary is chosen.
    let kept = editor::replaced_values(&inlay);
    let label = run_edit(
        &mut h,
        editor::choose_boundary(&inlay, boundary, std::slice::from_ref(&frame), None),
    );
    assert_eq!(label, "Set boundary of “DC”");
    assert_eq!(steps(&h), before + 1, "one undo step");
    let drawn = op_of(&h, "op1");
    let Operation::Inlay(record) = &drawn else {
        panic!("op1 is an Inlay");
    };
    assert_eq!(record.boundary, std::slice::from_ref(&frame));
    assert_eq!(record.margin_mm, None, "the margin is not written");
    assert_eq!(record.outline_rounding_mm, None);
    for key in ["margin_mm", "outline_rounding_mm"] {
        let why = editor::replaced(&drawn, row_of(&drawn, key))
            .unwrap_or_else(|| panic!("{key} is replaced"));
        assert_eq!(strings.get(why.note), "Set by the boundary");
        assert!(strings.get(why.help).contains("boundary"), "{key}");
    }
    for key in ["boundary", "depth_mm", "through_cut_allowance_mm"] {
        assert_eq!(editor::replaced(&drawn, row_of(&drawn, key)), None, "{key}");
    }
    h.generate();
    assert!(
        coded(&h, "inlay_margin_ignored").is_empty(),
        "nothing the engine ignores is left: {:?}",
        h.warnings()
    );
    assert!(
        !h.warnings().iter().any(|f| f.tier == Tier::Error),
        "and the male needs no margin: {:?}",
        h.warnings()
    );
    let depth = summary_of(&h, Group::Depth);
    assert!(depth.starts_with("Boundary frame"), "{depth}");
    assert!(!depth.to_lowercase().contains("margin"), "{depth}");
    assert!(!depth.to_lowercase().contains("rounding"), "{depth}");
    assert_eq!(
        editor::choose_boundary(&drawn, boundary, std::slice::from_ref(&frame), None).unwrap(),
        None,
        "choosing it again is no step"
    );

    // A hand-edited file with both: the value shows, the row is still not
    // in use, validation says so, and the summary leaves it out.
    let by_hand = fields::set(&drawn, "margin_mm", Value::from(8.0)).unwrap();
    let mut hand = h.clone();
    hand.run(Command::UpdateOperation(by_hand.clone())).unwrap();
    hand.generate();
    assert!(editor::replaced(&by_hand, row_of(&by_hand, "margin_mm")).is_some());
    assert_eq!(coded(&hand, "inlay_margin_ignored").len(), 1);
    assert!(
        !summary_of(&hand, Group::Depth)
            .to_lowercase()
            .contains("margin")
    );
    // Choosing the boundary again in the window clears it.
    let again = editor::choose_boundary(&by_hand, boundary, std::slice::from_ref(&frame), None)
        .unwrap()
        .expect("a change: the margin goes");
    hand.run(again).unwrap();
    assert_eq!(op_of(&hand, "op1"), drawn);

    // None, with what the rows held before the boundary: the margin and
    // the rounding are back as they were, in the same one step, and the
    // record is the one the boundary was chosen on (the smoke test's
    // leftover, G5).
    let mut restored = h.clone();
    let label = run_edit(
        &mut restored,
        editor::choose_boundary(&drawn, boundary, &[], Some(&kept)),
    );
    assert_eq!(label, "Set boundary of “DC”");
    assert_eq!(op_of(&restored, "op1"), inlay, "as before the boundary");
    let Operation::Inlay(back) = op_of(&restored, "op1") else {
        panic!("op1 is an Inlay");
    };
    assert_eq!(back.margin_mm, Some(8.0));
    // Kept values never reach a record that still has a boundary: the
    // file must not carry a margin the engine ignores.
    let other =
        editor::choose_boundary(&drawn, boundary, std::slice::from_ref(&frame), Some(&kept))
            .unwrap();
    assert_eq!(other, None, "still the boundary: nothing is restored");
    // A value typed since (a hand-edited margin under the boundary) is
    // the newer one, and stays.
    let label = run_edit(
        &mut hand,
        editor::choose_boundary(&by_hand, boundary, &[], Some(&kept)),
    );
    assert_eq!(label, "Set boundary of “DC”");
    let Operation::Inlay(kept_hand) = op_of(&hand, "op1") else {
        panic!("op1 is an Inlay");
    };
    assert_eq!(kept_hand.margin_mm, Some(8.0));

    // None, with nothing kept (another session): the margin is the
    // band's again, empty, and it is asked for.
    let label = run_edit(&mut h, editor::choose_boundary(&drawn, boundary, &[], None));
    assert_eq!(label, "Set boundary of “DC”");
    let none = op_of(&h, "op1");
    assert!(editor::boundary(&none).is_empty());
    for key in ["margin_mm", "outline_rounding_mm"] {
        assert_eq!(editor::replaced(&none, row_of(&none, key)), None, "{key}");
    }
    h.generate();
    assert!(
        h.warnings()
            .iter()
            .any(|f| f.field.as_deref() == Some("operations[op1].margin_mm")),
        "the margin is needed again: {:?}",
        h.warnings()
    );
    // No other kind has a row a boundary replaces.
    for op in &common::plaque().operations {
        for row in fields::rows(op) {
            assert_eq!(editor::replaced(op, row), None);
        }
    }
}

/// Capability 68 for an Inlay's drawn boundary (phase 3's capability 49f,
/// acceptance 61l to 61n; format 26), which had no row until the phase's
/// audit: the Boundary row stands in Depth before the margin and the
/// rounding it replaces. It offers the shapes validation takes as a
/// boundary: the lettered pair's `frame`, and neither its letters, which
/// are the Inlay's targets, nor an open path. *None* is the band grown
/// from the design by the margin, the fixture's state. Choosing the frame
/// writes `boundary: ["i3"]` as one undo step, and choosing it again is
/// none. With the margin and the rounding still set, validation's
/// `inlay_margin_ignored` sits under each of them; cleared, the saved
/// file is the committed `dc-boundary.dcv`, the project the Inlay
/// chapter's hand edit makes. The closed Depth group names the shape. A
/// hand-edited boundary that is a target, an open path, or no shape of
/// the project still shows as chosen, with validation's error under the
/// row. *None* empties the list again.
#[test]
fn inlay_boundary_is_one_of_the_projects_closed_shapes() {
    let strings = Strings::english();
    let mut project = common::load_dcv(&common::fixture("dc.dcv"));
    // An open path beside the pair: the plaque's squiggle.
    let plaque = common::plaque();
    let squiggle = plaque
        .instances
        .iter()
        .find(|i| i.name == "squiggle")
        .expect("the plaque's open path")
        .clone();
    project.definitions.insert(
        squiggle.definition.clone(),
        plaque.definitions[&squiggle.definition].clone(),
    );
    project.instances.push(squiggle);
    let mut h = dc_app::test_support::Harness::from_project(project);
    let steps = |h: &dc_app::test_support::Harness| h.app.history().undo_labels().count();
    let inlay = op_of(&h, "op1");
    let frame = dc_project::InstanceId::new("i3");

    let row = row_of(&inlay, "boundary");
    assert!(row.picks_boundary());
    assert!(matches!(row.kind, FieldKind::BoundaryPicker));
    assert_eq!(row.group, Group::Depth);
    assert_eq!(strings.get(row.label), "Boundary");
    assert!(!row_of(&inlay, "targets").picks_boundary());
    assert!(!row_of(&inlay, "margin_mm").picks_boundary());

    // Offered: closed shapes that are not the Inlay's targets.
    let offered = editor::offered_boundaries(h.app.project(), &inlay);
    assert_eq!(offered, [(frame.clone(), "frame".to_owned())]);
    let pocket = common::plaque().operations[2].clone();
    assert!(
        editor::offered_boundaries(h.app.project(), &pocket).is_empty(),
        "no other kind has a boundary"
    );
    assert_eq!(
        editor::boundary_text(h.app.project(), &strings, &pocket),
        None
    );

    // None: the computed band.
    assert!(editor::boundary(&inlay).is_empty());
    assert_eq!(
        editor::boundary_text(h.app.project(), &strings, &inlay).as_deref(),
        Some("None (use the band margin)")
    );
    assert_eq!(editor::set_boundary(&inlay, row, &[]).unwrap(), None);
    let depth = summary_of(&h, Group::Depth);
    assert!(depth.starts_with("Band margin 8 mm"), "{depth}");
    assert!(
        editor::set_boundary(
            &inlay,
            row_of(&inlay, "margin_mm"),
            std::slice::from_ref(&frame)
        )
        .is_err(),
        "only the Boundary row takes one"
    );

    // Chosen: one undo step, named for the field.
    let before = steps(&h);
    let label = run_edit(
        &mut h,
        editor::set_boundary(&inlay, row, &[frame.clone(), frame.clone()]),
    );
    assert_eq!(label, "Set boundary of “DC”");
    assert_eq!(steps(&h), before + 1);
    let drawn = op_of(&h, "op1");
    assert_eq!(
        editor::boundary(&drawn),
        std::slice::from_ref(&frame),
        "listed once"
    );
    assert_eq!(
        editor::boundary_text(h.app.project(), &strings, &drawn).as_deref(),
        Some("frame")
    );
    assert_eq!(
        editor::set_boundary(&drawn, row, std::slice::from_ref(&frame)).unwrap(),
        None,
        "choosing it again is no step"
    );
    let depth = summary_of(&h, Group::Depth);
    assert!(depth.starts_with("Boundary frame"), "{depth}");

    // The margin and the rounding it replaces say so until cleared.
    h.generate();
    let ignored = coded(&h, "inlay_margin_ignored");
    assert_eq!(ignored.len(), 2, "{:?}", h.warnings());
    let located = editor::Located::of(h.warnings(), &drawn);
    for key in ["margin_mm", "outline_rounding_mm"] {
        let under = located
            .status(row_of(&drawn, key))
            .unwrap_or_else(|| panic!("a message under {key}"));
        assert_eq!(under.tier, Tier::Warning);
        assert!(under.message.contains("boundary"), "{}", under.message);
    }
    assert!(
        located.status(row).is_none(),
        "the boundary itself is sound"
    );
    let edit = editor::commit_text(h.app.project(), &drawn, row_of(&drawn, "margin_mm"), "");
    run_edit(&mut h, edit);
    let drawn = op_of(&h, "op1");
    let edit = editor::switch(
        h.app.project(),
        &drawn,
        row_of(&drawn, "outline_rounding_mm"),
        false,
    );
    run_edit(&mut h, edit);
    h.generate();
    assert!(
        coded(&h, "inlay_margin_ignored").is_empty(),
        "{:?}",
        h.warnings()
    );
    assert!(
        !h.warnings().iter().any(|f| f.tier == Tier::Error),
        "{:?}",
        h.warnings()
    );

    // What the Inlay chapter's hand edit makes, but for the open path
    // added here.
    let mut saved = h.app.project().clone();
    saved.instances.retain(|i| i.name != "squiggle");
    let used: Vec<_> = saved
        .instances
        .iter()
        .map(|i| i.definition.clone())
        .collect();
    saved.definitions.retain(|id, _| used.contains(id));
    // The fixture is the chapter's hand edit, so it is compared as a
    // project, as `quick_start.rs` compares it; saved again it is the
    // app's file byte for byte.
    let committed = common::load_dcv(&common::fixture("dc-boundary.dcv"));
    assert_eq!(saved, committed, "the committed drawn-boundary project");
    assert_eq!(
        dc_project::save(&saved).unwrap(),
        dc_project::save(&committed).unwrap()
    );

    // A hand-edited list is kept and shown, with validation's error
    // under the row.
    let drawn = op_of(&h, "op1");
    // (An error's finding carries its message and no code, so each is
    // known by validation's words: `inlay_boundary_is_target`,
    // `inlay_boundary_open`, `inlay_boundary_unknown`.)
    for (ids, shown, code) in [
        (vec!["i1"], "letter-D", "also one of its targets"),
        (vec!["i10"], "squiggle", "not a closed outline"),
        (
            vec!["i3", "i77"],
            "2 shapes · frame, i77 · not in the project",
            "no instance of the project",
        ),
    ] {
        let edited = fields::set(&drawn, "boundary", Value::from(ids)).unwrap();
        let mut hand = h.clone();
        hand.run(Command::UpdateOperation(edited.clone())).unwrap();
        hand.generate();
        assert_eq!(
            editor::boundary_text(hand.app.project(), &strings, &edited).as_deref(),
            Some(shown)
        );
        let located = editor::Located::of(hand.warnings(), &edited);
        let status = located
            .status(row)
            .unwrap_or_else(|| panic!("{code}: a message under the Boundary row"));
        assert_eq!(status.tier, Tier::Error, "{code}");
        assert!(status.message.contains(code), "{}", status.message);
        let field =
            if edited == fields::set(&drawn, "boundary", Value::from(vec!["i3", "i77"])).unwrap() {
                "operations[op1].boundary[1]"
            } else {
                "operations[op1].boundary[0]"
            };
        assert!(
            hand.warnings()
                .iter()
                .any(|f| f.message == status.message && f.field.as_deref() == Some(field)),
            "{code}: located at {field}: {:?}",
            hand.warnings()
        );
        assert!(
            matches!(located.group(Group::Depth), Some((Tier::Error, _))),
            "{code}: its closed group carries the error"
        );
    }

    // The selection narrowed to what the row offers, for a band drawn by
    // several shapes.
    let selected = [
        dc_project::InstanceId::new("i1"),
        frame.clone(),
        dc_project::InstanceId::new("i10"),
    ];
    assert_eq!(
        editor::boundary_of_selection(h.app.project(), &drawn, &selected),
        std::slice::from_ref(&frame)
    );

    // None again: the list is empty, one step, and undo restores it.
    run_edit(&mut h, editor::set_boundary(&drawn, row, &[]));
    assert!(editor::boundary(&op_of(&h, "op1")).is_empty());
    h.app.undo().expect("a step to undo");
    assert_eq!(editor::boundary(&op_of(&h, "op1")), [frame]);
}

/// The closed header's summary of `group` of the harness's `op1`.
fn summary_of(h: &dc_app::test_support::Harness, group: Group) -> String {
    editor::summary::group(
        h.app.project(),
        &Strings::english(),
        &op_of(h, "op1"),
        group,
    )
}

// #685 (phase 3.6's model in the app; functional 68's V-Carve, Inlay and
// Photo V-Carve rows): the tapered ball nose in the tool pickers and the
// Inlay's seat line.

/// The tapered ball nose test part (`tests/fixtures/dc-tbn.dcv`): `t1`
/// `init`'s placeholder end mill, `t2` and `t3` tapered ball noses (tips
/// 2.286 mm and 0.762 mm, 6.7° per side, 19.05 mm of flute, a 6.35 mm
/// cutting diameter), `t4` a 3.175 mm end mill; `op1` a disabled V-Carve
/// with `t2`, `op2` an Inlay with `t3`, 6 mm deep with a 0.85 mm glue gap
/// and a 2 mm plug depth. Added here: `t5` a 90° V-bit, `t6` a tapered
/// ball nose with no value set yet, `t7` a ball nose.
fn tapered_fixture() -> dc_app::test_support::Harness {
    use dc_project::test_support::{tool_tbn_ultra, tool_v_bit_90};
    let mut project = common::load_dcv(&common::fixture("dc-tbn.dcv"));
    project.tools.push(dc_project::Tool {
        id: dc_project::ToolId::new("t5"),
        ..tool_v_bit_90()
    });
    project.tools.push(dc_project::Tool {
        id: dc_project::ToolId::new("t6"),
        name: "Unmeasured".into(),
        cutter: ToolKind::TaperedBallNose {
            tip_diameter_mm: None,
            taper_angle_deg: None,
            flute_length_mm: None,
        },
        ..tool_tbn_ultra()
    });
    project.tools.push(dc_project::Tool {
        id: dc_project::ToolId::new("t7"),
        name: "Ball".into(),
        cutter: ToolKind::BallNose,
        ..tool_tbn_ultra()
    });
    dc_app::test_support::Harness::from_project(project)
}

/// The ids of the tools `row`'s picker offers for `op`.
fn offered_ids(project: &Project, op: &Operation, key: &str) -> Vec<String> {
    editor::offered_for(project, op, row_of(op, key))
        .iter()
        .map(|t| t.id.as_str().to_owned())
        .collect()
}

/// The tools of `project` that validation refuses as `op`'s carving bit
/// (`v_carve_needs_v_bit`), each tried in turn on the enabled operation.
fn refused_as_carving_bit(project: &Project, op: &Operation) -> Vec<String> {
    project
        .tools
        .iter()
        .filter(|tool| {
            let mut probe = project.clone();
            let at = probe
                .operations
                .iter()
                .position(|o| o.id() == op.id())
                .expect("the operation");
            match &mut probe.operations[at] {
                Operation::VCarve(carve) => {
                    carve.tool = tool.id.clone();
                    carve.enabled = true;
                }
                Operation::Inlay(inlay) => {
                    inlay.tool = tool.id.clone();
                    inlay.enabled = true;
                }
                Operation::PhotoVCarve(photo) => {
                    photo.tool = tool.id.clone();
                    photo.enabled = true;
                }
                other => panic!("{} is not a carve", other.name()),
            }
            dc_project::validate(&probe)
                .iter()
                .any(|p| p.code() == "v_carve_needs_v_bit")
        })
        .map(|t| t.id.as_str().to_owned())
        .collect()
}

/// #685; capability 68: the V-Carve's and the Inlay's tool pickers offer
/// the project's tapered ball noses beside its V-bits, one with values
/// still unset included (its fields say so, as a tool with no feed is
/// offered), and nothing validation refuses for the kind
/// (`v_carve_needs_v_bit`): the picker asks validation, so the two cannot
/// drift. Under the picker a tapered ball nose shows its cutting height
/// (`Tool::cutting_height_mm`: the lower of its flutes and where its cone
/// reaches the cutting diameter), a V-bit its cone. The Inlay's cut-out
/// still takes an end mill.
#[test]
fn v_carve_and_inlay_pickers_offer_tapered_ball_noses() {
    let strings = Strings::english();
    let h = tapered_fixture();
    let project = h.app.project();
    let all: Vec<String> = project
        .tools
        .iter()
        .map(|t| t.id.as_str().to_owned())
        .collect();
    for id in ["op1", "op2"] {
        let op = op_of(&h, id);
        let offered = offered_ids(project, &op, "tool");
        assert_eq!(offered, ["t2", "t3", "t5", "t6"], "{id}");
        let refused = refused_as_carving_bit(project, &op);
        assert_eq!(refused, ["t1", "t4", "t7"], "{id}: validation's rule");
        let rest: Vec<String> = all
            .iter()
            .filter(|t| !refused.contains(t))
            .cloned()
            .collect();
        assert_eq!(offered, rest, "{id}: offered is what validation takes");
        assert_eq!(
            editor::offered_tools(project, &op)
                .iter()
                .map(|t| t.id.as_str())
                .collect::<Vec<_>>(),
            offered
        );
    }
    let inlay = op_of(&h, "op2");
    assert_eq!(offered_ids(project, &inlay, "cut_out.tool"), ["t1", "t4"]);
    // Any other kind still takes every tool.
    let plaque = common::plaque();
    let profile = plaque
        .operations
        .iter()
        .find(|o| matches!(o, Operation::Profile(_)))
        .expect("the plaque's Profile");
    assert_eq!(
        editor::offered_tools(&plaque, profile).len(),
        plaque.tools.len()
    );

    // The line under the picker: the bit's cutting height.
    let note = |id: &str| {
        let tool = project
            .tools
            .iter()
            .find(|t| t.id.as_str() == id)
            .expect("the tool");
        editor::tool_note(project, &strings, tool)
    };
    assert_eq!(note("t3").as_deref(), Some("cutting height 19.05 mm"));
    let fine = project.tools[1].cutting_height_mm().expect("every value");
    assert!((fine - 18.374).abs() < 1e-3, "{fine}");
    assert_eq!(note("t2").as_deref(), Some("cutting height 18.37 mm"));
    assert_eq!(note("t5").as_deref(), Some("cone height 3.17 mm"));
    assert_eq!(note("t6"), None, "nothing to derive it from yet");
    assert_eq!(note("t4"), None);
    let (under_inlay, alert) = texts(&editor::notes(
        project,
        &strings,
        &inlay,
        &editor::Slot::of(row_of(&inlay, "tool")),
    ));
    assert_eq!(
        under_inlay,
        ["one bit for both boards · cutting height 19.05 mm"]
    );
    assert!(!alert);
    let carve = op_of(&h, "op1");
    let (under_carve, _) = texts(&editor::notes(
        project,
        &strings,
        &carve,
        &editor::Slot::of(row_of(&carve, "tool")),
    ));
    assert_eq!(under_carve, ["cutting height 18.37 mm"]);
}

/// The ids of `tools`.
fn ids<'t>(tools: &[&'t dc_project::Tool]) -> Vec<&'t str> {
    tools.iter().map(|t| t.id.as_str()).collect()
}

/// #685; capability 68: a Photo V-Carve's depth follows a V-bit's angle,
/// for good, so its picker offers the V-bits and no tapered ball nose,
/// as validation refuses one there (`v_carve_needs_v_bit`). The Photo
/// V-Carve's editor rows are their own slice; its Tool row reads
/// `offered_tools`, as every operation's does.
#[test]
fn photo_picker_does_not() {
    use dc_project::test_support::{photo_project, tool_tbn_ultra};
    let mut project = photo_project();
    project.tools.push(dc_project::Tool {
        id: dc_project::ToolId::new("t3"),
        ..tool_tbn_ultra()
    });
    let photo = project
        .operations
        .iter()
        .find(|o| matches!(o, Operation::PhotoVCarve(_)))
        .cloned()
        .expect("the Photo V-Carve");
    let kinds: Vec<(&str, &str)> = project
        .tools
        .iter()
        .map(|t| (t.id.as_str(), t.cutter.describe()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("t1", "an end mill"),
            ("t2", "a V-bit"),
            ("t3", "a tapered ball nose")
        ]
    );
    assert_eq!(ids(&editor::offered_tools(&project, &photo)), ["t2"]);
    assert_eq!(refused_as_carving_bit(&project, &photo), ["t1", "t3"]);
    for tool in &project.tools {
        assert_eq!(
            editor::carving_bit_refused(&project, &photo, tool),
            tool.id.as_str() != "t2",
            "{}",
            tool.id
        );
    }
    // A disabled Photo V-Carve is still edited: the same tools.
    let mut off = photo.clone();
    if let Operation::PhotoVCarve(p) = &mut off {
        p.enabled = false;
    }
    assert_eq!(ids(&editor::offered_tools(&project, &off)), ["t2"]);

    // The same bit is offered to a V-Carve of the same project.
    let carve = Operation::VCarve(dc_project::test_support::sample_v_carve());
    assert_eq!(ids(&editor::offered_tools(&project, &carve)), ["t2", "t3"]);
    assert!(!editor::carving_bit_refused(
        &project,
        &carve,
        &project.tools[2]
    ));

    // A file may still name one: validation says why not, at the
    // operation's tool, and the picker does not offer it back.
    let mut with_tbn = project.clone();
    for op in &mut with_tbn.operations {
        if let Operation::PhotoVCarve(p) = op {
            p.tool = dc_project::ToolId::new("t3");
        }
    }
    let h = dc_app::test_support::Harness::from_project(with_tbn);
    let op = op_of(&h, "o8");
    assert_eq!(ids(&editor::offered_tools(h.app.project(), &op)), ["t2"]);
    let refusal = h
        .warnings()
        .iter()
        .find(|f| f.field.as_deref() == Some("operations[o8].tool"))
        .expect("validation's message at the tool");
    assert_eq!(refusal.tier, Tier::Error);
    assert!(
        refusal
            .message
            .contains("a Photo V-Carve needs a V-bit; a tapered ball nose is not supported there"),
        "{}",
        refusal.message
    );
}

/// The Add picture sheet over `tests/fixtures/photo/<name>`, `width_mm`
/// wide.
fn picture_sheet(
    name: &str,
    width_mm: f64,
    purpose: dc_app::import::Purpose,
) -> dc_app::import::PictureImport {
    let file = common::fixture(&format!("photo/{name}"));
    let format = file
        .extension()
        .and_then(|e| dc_import::ImageFormat::from_extension(&e.to_string_lossy()))
        .expect("a picture's extension");
    let mut sheet =
        dc_app::import::PictureImport::open(format, name, &common::read(&file), purpose);
    sheet.set_width_mm(width_mm);
    sheet
}

/// The gradient fixture as `init` makes it, 100 mm wide (acceptance 77): the bitmap `b1`, 100 × 50 mm at (10, 10), `init`'s
/// 60° V-bit `t1` with nothing set, and the Photo V-Carve `op1` at `init`'s
/// defaults, its maximum depth unset.
fn gradient_fixture() -> dc_app::test_support::Harness {
    dc_app::test_support::Harness::from_project(common::init_picture("gradient.png", 100.0))
}

/// What export needs that `init` leaves to the user, set as the user sets
/// it: the stock's thickness and the V-bit's rates. The Photo V-Carve is
/// left as `init` wrote it.
fn ready_to_cut(h: &mut dc_app::test_support::Harness) {
    let mut stock = h.app.project().stock.clone();
    stock.thickness_mm = Some(12.0);
    h.run(Command::SetStock(stock)).expect("a thickness");
    let mut tool = h.app.project().tools[0].clone();
    tool.feed_mm_min = Some(1000.0);
    tool.plunge_mm_min = Some(300.0);
    tool.rpm = Some(18000);
    h.run(Command::UpdateTool(tool)).expect("the bit's rates");
}

/// Slice 15 (#544); capabilities 66a and 68, acceptance 77. The Photo
/// V-Carve's editor: Setup is the Picture (the record's `image`, chosen
/// from the project's pictures, not target editing), the V-bit and the
/// maximum depth, never set by the app (S20); then its start plane and
/// *invert* under Depth, its grooves under Strategy (the spacing a
/// percentage of a groove's full-depth width), and safe Z with the lift
/// between grooves under Heights. Every edit is one step, and validation's
/// message sits under the field it names. The gradient fixture at `init`'s
/// defaults, once it has a maximum depth, draws the grooves `--preview`
/// draws, and the status line gives `check`'s groove count and width.
#[test]
fn photo_v_carve_fields() {
    use dc_app::editor::summary;
    use dc_project::BitmapId;

    let strings = Strings::english();
    let mut h = gradient_fixture();
    let op = op_of(&h, "op1");
    let Operation::PhotoVCarve(photo) = &op else {
        panic!("init writes a Photo V-Carve");
    };
    assert_eq!(
        photo,
        &dc_job::project_from::default_photo_v_carve(
            BitmapId::new("b1"),
            dc_project::ToolId::new("t1")
        ),
        "the fixture is at init's defaults"
    );

    // The rows, in render order, and their groups.
    assert_eq!(
        keys(&op),
        [
            "image",
            "tool",
            "max_depth_mm",
            "start_depth_mm",
            "start_plane_cleared_externally",
            "invert",
            "through_cut_allowance_mm",
            "strategy",
            "line_angle_deg",
            "line_spacing_fraction",
            "sample_mm",
            "safe_z_mm",
            "stepover_retract_mm",
            "stop_after",
        ]
    );
    let shown: Vec<Group> = fields::groups(&op).into_iter().map(|(g, _)| g).collect();
    assert_eq!(
        shown,
        [
            Group::Setup,
            Group::Depth,
            Group::Strategy,
            Group::Order,
            Group::Heights
        ]
    );

    // What each row shows at init's defaults, with its unit.
    let shows = |op: &Operation, key: &str| {
        let row = row_of(op, key);
        (
            editor::value_text(h.app.project(), op, row),
            editor::unit_suffix(row, Units::Mm),
        )
    };
    assert_eq!(shows(&op, "max_depth_mm"), (String::new(), "mm"));
    assert_eq!(shows(&op, "start_depth_mm"), ("0".to_owned(), "mm"));
    assert_eq!(shows(&op, "line_angle_deg"), ("22.5".to_owned(), "°"));
    assert_eq!(shows(&op, "line_spacing_fraction"), ("110".to_owned(), "%"));
    assert_eq!(shows(&op, "sample_mm"), ("0.25".to_owned(), "mm"));
    assert_eq!(shows(&op, "safe_z_mm"), ("5".to_owned(), "mm"));
    assert_eq!(shows(&op, "stepover_retract_mm"), ("1".to_owned(), "mm"));
    assert_eq!(
        strings.get(row_of(&op, "max_depth_mm").label),
        "Max depth",
        "the chapter's name"
    );
    assert_eq!(strings.get(row_of(&op, "image").label), "Picture");
    let strategy = row_of(&op, "strategy");
    let FieldKind::Choice(options) = strategy.kind else {
        panic!("the strategy is a choice");
    };
    let labels: Vec<&str> = options.iter().map(|o| strings.get(o.label)).collect();
    assert_eq!(labels, ["Raster", "Hatch"]);
    assert_eq!(editor::choice(&op, strategy), Some(0));
    assert!(!editor::checked(&op, row_of(&op, "invert")));
    assert!(!editor::checked(
        &op,
        row_of(&op, "start_plane_cleared_externally")
    ));
    // No value is the tool's or the stock's: nothing to reset, no
    // placeholder, and the depth is the user's (S20).
    for row in fields::rows(&op) {
        assert!(!editor::can_reset(&op, row), "{}", row.key);
        assert_eq!(
            editor::placeholder(h.app.project(), &strings, &op, row),
            None,
            "{}",
            row.key
        );
    }
    let unset = editor::Located::of(h.warnings(), &op)
        .status(row_of(&op, "max_depth_mm"))
        .expect("the unset depth is reported under its field");
    assert_eq!(unset.tier, Tier::Error);
    // By its label: the app shows the file's names nowhere.
    assert!(
        unset.message.starts_with("Max depth is not set"),
        "{}",
        unset.message
    );
    // Under the Tool row: the V-bit's cone, which the depth must fit.
    let (cone, _) = texts(&editor::notes(
        h.app.project(),
        &strings,
        &op,
        &editor::Slot::of(row_of(&op, "tool")),
    ));
    assert_eq!(cone, ["cone height 5.49 mm"]);

    // The closed groups' summaries (mock-up 07, right).
    let group = |h: &dc_app::test_support::Harness, group: Group| {
        summary::group(h.app.project(), &strings, &op_of(h, "op1"), group)
    };
    assert_eq!(
        group(&h, Group::Strategy),
        "Raster, angle 22.5°, spacing 110 %"
    );
    assert_eq!(group(&h, Group::Heights), "Safe Z 5 mm, retract 1 mm");
    assert_eq!(
        group(&h, Group::Depth),
        "Start depth 0 mm, through-cut allowance 0 mm"
    );

    // Each edit is one step named for its field.
    let typed = |h: &mut dc_app::test_support::Harness, key: &str, text: &str| {
        let op = op_of(h, "op1");
        let edit = editor::commit_text(h.app.project(), &op, row_of(&op, key), text);
        run_edit(h, edit)
    };
    assert_eq!(
        typed(&mut h, "max_depth_mm", "2"),
        "Set max depth of “Photo V-Carve”"
    );
    assert_eq!(
        typed(&mut h, "line_spacing_fraction", "125 %"),
        "Set line spacing of “Photo V-Carve”"
    );
    assert_eq!(
        typed(&mut h, "line_angle_deg", "45°"),
        "Set line angle of “Photo V-Carve”"
    );
    typed(&mut h, "sample_mm", "0.5");
    typed(&mut h, "stepover_retract_mm", "2");
    typed(&mut h, "start_depth_mm", "1");
    let op = op_of(&h, "op1");
    let hatch = editor::choose(h.app.project(), &op, row_of(&op, "strategy"), 1);
    assert_eq!(run_edit(&mut h, hatch), "Set strategy of “Photo V-Carve”");
    let op = op_of(&h, "op1");
    let invert = editor::set_checked(&op, row_of(&op, "invert"), true);
    assert_eq!(run_edit(&mut h, invert), "Set invert of “Photo V-Carve”");
    let Operation::PhotoVCarve(edited) = op_of(&h, "op1") else {
        panic!("still a Photo V-Carve");
    };
    assert_eq!(edited.max_depth_mm, Some(2.0));
    assert_eq!(edited.line_spacing_fraction, 1.25, "a percentage on screen");
    assert_eq!(edited.line_angle_deg, 45.0);
    assert_eq!(edited.sample_mm, 0.5);
    assert_eq!(edited.stepover_retract_mm, 2.0);
    assert_eq!(edited.start_depth_mm, 1.0);
    assert_eq!(edited.strategy, dc_project::PhotoStrategy::Hatch);
    assert!(edited.invert);
    assert_eq!(
        group(&h, Group::Strategy),
        "Hatch, angle 45°, spacing 125 %"
    );
    assert_eq!(
        group(&h, Group::Depth),
        "Start depth 1 mm, invert, through-cut allowance 0 mm"
    );

    // Validation's messages land under the field each names: grooves
    // closer than their width overlap (a warning, which opens Strategy);
    // an angle of half a turn or more is refused by the file's rule.
    typed(&mut h, "line_spacing_fraction", "90");
    let op = op_of(&h, "op1");
    let located = editor::Located::of(h.warnings(), &op);
    let overlap = located
        .status(row_of(&op, "line_spacing_fraction"))
        .expect("photo_lines_overlap under the spacing");
    assert_eq!(overlap.tier, Tier::Warning);
    assert!(
        summary::opened(&op, &located).contains(&Group::Strategy),
        "the warning opens Strategy"
    );
    assert_eq!(
        located.group(Group::Strategy),
        Some((Tier::Warning, 1)),
        "and its closed header counts it"
    );
    typed(&mut h, "line_angle_deg", "200");
    let op = op_of(&h, "op1");
    let range = editor::Located::of(h.warnings(), &op)
        .status(row_of(&op, "line_angle_deg"))
        .expect("photo_line_angle_range under the angle");
    assert_eq!(range.tier, Tier::Error);
    // Back to init's defaults, with the 2 mm depth.
    for _ in 0..9 {
        h.app.undo().expect("a step to undo");
    }
    let Operation::PhotoVCarve(back) = op_of(&h, "op1") else {
        panic!("still a Photo V-Carve");
    };
    assert_eq!(
        back,
        dc_project::PhotoVCarveOp {
            max_depth_mm: Some(2.0),
            ..photo.clone()
        }
    );

    // The Picture row: the project's pictures by name, in file order,
    // the one carved shown as chosen; choosing another is one step.
    let op = op_of(&h, "op1");
    let picture = row_of(&op, "image");
    assert!(picture.picks_picture());
    assert_eq!(picture.group, Group::Setup);
    assert!(!row_of(&op, "tool").picks_picture());
    let offered = |h: &dc_app::test_support::Harness| -> Vec<(String, String)> {
        editor::offered_pictures(h.app.project())
            .into_iter()
            .map(|(id, name)| (id.as_str().to_owned(), name))
            .collect()
    };
    assert_eq!(offered(&h), [("b1".to_owned(), "gradient".to_owned())]);
    assert_eq!(
        editor::picture(h.app.project(), &op).map(|b| b.id.as_str()),
        Some("b1")
    );
    assert_eq!(
        editor::picture_text(h.app.project(), &strings, &op).as_deref(),
        Some("gradient")
    );
    assert_eq!(
        editor::set_picture(&op, picture, &BitmapId::new("b1")).unwrap(),
        None,
        "the picture it carves already: no step"
    );
    assert!(
        editor::set_picture(&op, row_of(&op, "tool"), &BitmapId::new("b1")).is_err(),
        "only the Picture row picks a picture"
    );
    h.app
        .import_picture(&picture_sheet(
            "colour.jpg",
            20.0,
            dc_app::import::Purpose::Import,
        ))
        .expect("the colour picture imports");
    assert_eq!(
        offered(&h),
        [
            ("b1".to_owned(), "gradient".to_owned()),
            ("b2".to_owned(), "colour".to_owned())
        ]
    );
    let other = editor::set_picture(&op, picture, &BitmapId::new("b2"));
    assert_eq!(run_edit(&mut h, other), "Set image of “Photo V-Carve”");
    let op = op_of(&h, "op1");
    assert_eq!(
        editor::picture_text(h.app.project(), &strings, &op).as_deref(),
        Some("colour")
    );
    h.app.undo().expect("the picture");
    h.app.undo().expect("the import");

    // Acceptance 77: generated, the Viewport draws the grooves
    // `--preview` draws, and the status line is `check`'s count and
    // full-depth width.
    ready_to_cut(&mut h);
    assert!(
        !h.app.validation().has_errors(),
        "{:?}",
        h.app.validation().errors
    );
    let id = OperationId::new("op1");
    assert!(editor::carve_summary(&h.app, &id).is_empty(), "not yet");
    h.generate();
    let project = h.app.project().clone();
    let built = dc_job::build(
        &project,
        dc_job::ProgramSplit::ProjectDefault,
        dc_app::test_support::DATE,
    );
    let generated = built.generated.expect("the gradient generates");
    assert_eq!(generated.len(), 1, "one run: the V-bit's");
    let scene = h.app.scene();
    let drawn = scene.operation(&id).expect("op1 is drawn");
    assert_eq!(drawn.runs.len(), 1);
    assert_eq!(
        drawn.runs[0].run.toolpath, generated[0].toolpath,
        "the grooves drawn are the generator's"
    );
    assert!(
        scene.preview_svg(&project) == dc_job::preview::render_generated(&project, &generated),
        "the Viewport's SVG dump is --preview's"
    );
    let check = dc_job::describe_carves(&project, &generated);
    assert_eq!(check.len(), 1, "{check:?}");
    assert_eq!(editor::carve_summary(&h.app, &id), check);
    let facts = dc_job::summary::carve_facts(&project, &generated);
    let (count, width, depth) = facts[0].boards[0]
        .facts
        .iter()
        .find_map(|fact| match fact {
            dc_job::summary::Fact::Grooves {
                count,
                width,
                depth,
            } => Some((*count, width.clone(), depth.clone())),
            _ => None,
        })
        .expect("check counts the grooves");
    assert_eq!(depth, "2.000 mm", "as check writes a length");
    assert!(count > 1, "{count} grooves");
    assert!(
        check[0].contains(&format!("{count} grooves {width} wide")),
        "{}",
        check[0]
    );
    // One plunge to each groove's first depth: the grooves drawn are as
    // many as `check` counts.
    let plunges = dc_app::scene::strokes(&drawn.runs[0].run.toolpath)
        .iter()
        .filter(|s| s.kind == dc_app::scene::StrokeKind::Plunge)
        .count();
    assert_eq!(plunges, count, "one plunge per groove");
    h.app.edit(Some(id.clone()));
    let estimate = dc_job::EstimateConfig::default();
    let bar = dc_app::status::cells(
        &h.app,
        &dc_app::status::Inputs {
            drag: None,
            hover: None,
            message: None,
            estimate: &estimate,
        },
    );
    assert_eq!(
        bar.message,
        Some(format!(
            "Photo V-Carve · {count} grooves {width} wide, to {depth}"
        ))
    );
    assert_eq!(bar.message_op, Some(id));
}

/// Slice 15 (#544); capability 65. A Photo V-Carve carves a picture, not
/// shapes: with no picture in the project *Add ▸ Photo V-Carve* is below
/// the divider with its reason, whatever is selected, and there is no new
/// one; with one picture it is offered and the new operation carves it,
/// at `init`'s defaults with the project's first V-bit; with several, the
/// selected picture, and with none selected the menu says to select one.
/// A Photo V-Carve whose picture is deleted keeps naming it, and the
/// Picture row says so until another is chosen.
#[test]
fn photo_needs_a_picture_target() {
    use dc_project::BitmapId;

    let strings = Strings::english();
    let needs = Some("A Photo V-Carve needs a picture".to_owned());

    // No picture: unavailable, selected shapes or not, and nothing to add.
    let sign = project();
    let letters = vec![dc_project::InstanceId::new("i6")];
    for selected in [letters.as_slice(), &[]] {
        let menu = operations::add_menu(&sign, &strings, selected, &[]);
        assert!(!menu.available.contains(&Kind::PhotoVCarve), "{menu:?}");
        assert!(
            menu.unavailable
                .contains(&(Kind::PhotoVCarve, needs.clone())),
            "{menu:?}"
        );
        assert_eq!(
            operations::add(&sign, &strings, Kind::PhotoVCarve, selected, &[]),
            None
        );
    }
    assert_eq!(
        operations::new_operation(&sign, &strings, Kind::PhotoVCarve, &letters),
        None
    );
    assert_eq!(
        operations::photo_target(&sign, &[]),
        Err(StrKey::OperationsReasonPicture)
    );
    // A picture the project does not have is no picture.
    assert_eq!(
        operations::photo_target(&sign, &[BitmapId::new("b1")]),
        Err(StrKey::OperationsReasonPicture)
    );

    // One picture: offered with nothing selected, beside the sentence
    // that says what the other kinds need; the new operation carves it.
    let one = pictured();
    let menu = operations::add_menu(&one, &strings, &[], &[]);
    assert_eq!(menu.available, [Kind::PhotoVCarve]);
    assert_eq!(
        menu.prompt.as_deref(),
        Some(strings.get(StrKey::OperationsAddSelectShapes))
    );
    assert_eq!(menu.unavailable.len(), Kind::ALL.len() - 1);
    let with_shapes = operations::add_menu(&one, &strings, &letters, &[]);
    assert!(with_shapes.available.contains(&Kind::PhotoVCarve));
    assert_eq!(with_shapes.prompt, None);
    assert_eq!(
        operations::photo_target(&one, &[]),
        Ok(BitmapId::new("b1")),
        "the only picture"
    );
    let mut h = dc_app::test_support::Harness::from_project(one);
    let add = operations::add(h.app.project(), &strings, Kind::PhotoVCarve, &letters, &[])
        .expect("a picture can take a Photo V-Carve");
    assert_eq!(h.run(add).expect("it adds"), "Add “Photo V-Carve 1”");
    let added = h.app.project().operations.last().cloned().expect("added");
    let Operation::PhotoVCarve(photo) = &added else {
        panic!("a Photo V-Carve");
    };
    let mut init = dc_job::project_from::default_photo_v_carve(
        BitmapId::new("b1"),
        dc_project::ToolId::new("t4"),
    );
    init.id = photo.id.clone();
    init.name = "Photo V-Carve 1".into();
    assert_eq!(photo, &init, "init's defaults, the picture, the V-bit");
    assert_eq!(photo.max_depth_mm, None, "no depth of the app's own (S20)");
    assert!(
        added.targets().is_empty(),
        "it carves a picture, not shapes"
    );
    assert_eq!(h.app.editing(), Some(added.id()), "and the editor shows it");

    // Several pictures: the selected one; with none selected, or more
    // than one, the menu says to select one.
    let mut second = dc_project::test_support::sample_bitmap();
    second.id = BitmapId::new("b2");
    second.name = "portrait".into();
    let mut two = h.app.project().clone();
    two.bitmaps.push(second);
    let mut h = dc_app::test_support::Harness::from_project(two);
    let both = [BitmapId::new("b1"), BitmapId::new("b2")];
    let select_one = Some("Select the picture to carve".to_owned());
    for pictures in [&[][..], &both[..]] {
        let menu = operations::add_menu(h.app.project(), &strings, &[], pictures);
        assert!(
            menu.unavailable
                .contains(&(Kind::PhotoVCarve, select_one.clone())),
            "{menu:?}"
        );
        assert_eq!(
            operations::add(h.app.project(), &strings, Kind::PhotoVCarve, &[], pictures),
            None
        );
    }
    let chosen = [BitmapId::new("b2")];
    let menu = operations::add_menu(h.app.project(), &strings, &[], &chosen);
    assert_eq!(menu.available, [Kind::PhotoVCarve]);
    // The app's own selection of pictures is what the window passes.
    h.app.select_pictures(chosen.to_vec());
    let add = operations::add(
        h.app.project(),
        &strings,
        Kind::PhotoVCarve,
        &[],
        h.app.selected_pictures(),
    )
    .expect("the selected picture can take one");
    assert_eq!(h.run(add).expect("it adds"), "Add “Photo V-Carve 2”");
    let added = h.app.project().operations.last().cloned().expect("added");
    assert_eq!(
        editor::picture(h.app.project(), &added).map(|b| b.name.as_str()),
        Some("portrait")
    );
    assert_ne!(added.id().as_str(), "op1", "an id of its own");

    // Its picture deleted: the operation stays and names what it lost;
    // validation's message is under the Picture row, which shows the id
    // as not in the project and still offers the pictures there are.
    h.run(Command::DeleteBitmaps(chosen.to_vec()))
        .expect("the picture deletes");
    let lost = h.app.project().operations.last().cloned().expect("kept");
    assert_eq!(lost, added, "the Photo V-Carve is untouched");
    assert_eq!(editor::picture(h.app.project(), &lost), None);
    assert_eq!(
        editor::picture_text(h.app.project(), &strings, &lost).as_deref(),
        Some("b2 · not in the project")
    );
    let status = editor::Located::of(h.warnings(), &lost)
        .status(row_of(&lost, "image"))
        .expect("photo_unknown_bitmap under the Picture row");
    assert_eq!(status.tier, Tier::Error);
    let again = editor::set_picture(&lost, row_of(&lost, "image"), &BitmapId::new("b1"));
    run_edit(&mut h, again);
    let fixed = h.app.project().operations.last().cloned().expect("kept");
    assert!(
        editor::Located::of(h.warnings(), &fixed)
            .status(row_of(&fixed, "image"))
            .is_none(),
        "another picture chosen: nothing under the row"
    );
    // Any other kind has no picture.
    let drill = op_of(&h, "op1");
    assert!(!matches!(drill, Operation::PhotoVCarve(_)));
    assert_eq!(editor::picture(h.app.project(), &drill), None);
    assert_eq!(
        editor::picture_text(h.app.project(), &strings, &drill),
        None
    );
}

/// #685; capability 68a: an Inlay cut with a tapered ball nose shows the
/// seat line under its derived line, with `check`'s figures
/// (`dc_job::summary::seat_lines`: how far the seat moves per 0.5° of
/// taper and per 0.05 mm of tip radius, from the Inlay's own depth and
/// plug depth), in millimetres whatever the display units, as its steps
/// are. The engagement is compared with the bit's cutting height. An
/// Inlay cut with a V-bit has no seat line.
#[test]
fn inlay_with_a_tapered_ball_nose_shows_the_seat_line() {
    let strings = Strings::english();
    let mut h = tapered_fixture();
    let inlay = op_of(&h, "op2");
    let seat = "seat: moves 0.55 mm per 0.5° of taper, 0.76 mm per 0.05 mm of tip radius; test-fit before gluing";
    assert_eq!(
        editor::seat_line(h.app.project(), &strings, &inlay).as_deref(),
        Some(seat)
    );
    assert_eq!(
        dc_job::summary::seat_lines(h.app.project()),
        [format!("op2 `DC inlay` {seat}")],
        "the line `check` prints, less the operation it names"
    );
    let derived = |h: &dc_app::test_support::Harness| {
        let op = op_of(h, "op2");
        texts(&editor::notes(
            h.app.project(),
            &strings,
            &op,
            &editor::Slot::of(row_of(&op, "male_board")),
        ))
    };
    assert_eq!(
        derived(&h),
        (
            vec![
                "male start plane 5.15 mm · band floor 7.15 mm below the board top".to_owned(),
                "flank engagement 7.15 mm of the tapered ball nose's 19.05 mm cutting height"
                    .to_owned(),
                seat.to_owned(),
            ],
            false
        )
    );

    // Inches on the panel; the seat line stays in millimetres.
    let mut inches = h.app.project().clone();
    inches.display_units = Units::Inch;
    let inch = dc_app::test_support::Harness::from_project(inches);
    let (lines, _) = derived(&inch);
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains(" in "), "{}", lines[0]);
    assert_eq!(lines[2], seat);

    // A deeper Inlay moves the figures, as `check`'s move.
    let edit = editor::commit_text(h.app.project(), &inlay, row_of(&inlay, "depth_mm"), "4");
    run_edit(&mut h, edit);
    let shallow = op_of(&h, "op2");
    let moved = editor::seat_line(h.app.project(), &strings, &shallow).expect("still a seat line");
    assert_ne!(moved, seat);
    assert_eq!(
        dc_job::summary::seat_lines(h.app.project()),
        [format!("op2 `DC inlay` {moved}")]
    );

    // A disabled Inlay is still edited, so it still shows its line;
    // `check` lists enabled ones only.
    let mut off = shallow.clone();
    if let Operation::Inlay(i) = &mut off {
        i.enabled = false;
    }
    assert_eq!(
        editor::seat_line(h.app.project(), &strings, &off),
        Some(moved)
    );

    // The bit's values unset: no figures to give, and the engagement
    // line says what is missing.
    let mut unmeasured = shallow.clone();
    if let Operation::Inlay(i) = &mut unmeasured {
        i.tool = dc_project::ToolId::new("t6");
    }
    assert_eq!(
        editor::seat_line(h.app.project(), &strings, &unmeasured),
        None
    );
    let (lines, alert) = texts(&editor::notes(
        h.app.project(),
        &strings,
        &unmeasured,
        &editor::Slot::of(row_of(&unmeasured, "male_board")),
    ));
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(
        lines[1],
        "flank engagement 5.15 mm; set the tapered ball nose's tip, taper and flute length to compare it with its cutting height"
    );
    assert!(!alert);

    // A V-bit: its cone, and no seat line.
    let mut v_bit = shallow;
    if let Operation::Inlay(i) = &mut v_bit {
        i.tool = dc_project::ToolId::new("t5");
    }
    assert_eq!(editor::seat_line(h.app.project(), &strings, &v_bit), None);
    let (lines, _) = texts(&editor::notes(
        h.app.project(),
        &strings,
        &v_bit,
        &editor::Slot::of(row_of(&v_bit, "male_board")),
    ));
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[1].contains("of the 90° bit's 3.17 mm cone"),
        "{}",
        lines[1]
    );
    let v_inlay = inlay_fixture();
    let op1 = op_of(&v_inlay, "op1");
    assert_eq!(
        editor::seat_line(v_inlay.app.project(), &strings, &op1),
        None
    );
}

/// The editor's table (`dc_app::editor::fields`), re-exported here so the
/// tests above name it as before, with slice 26's tests (#618; functional
/// spec 66, 66a; acceptance 73, 97).
mod fields {
    pub use dc_app::editor::fields::*;

    use dc_app::editor::Group;
    use dc_app::operations::Kind;

    /// Functional 66a: the key paths each kind's Setup holds, in order:
    /// Targets and Tool, then the kind's rows, a choice's or a switch's own
    /// rows after it (a Profile's tab count, a countersink's mouth and its
    /// derived depth in the depth's place).
    fn setup_keys(kind: Kind) -> &'static [&'static str] {
        match kind {
            Kind::Profile => &[
                "targets",
                "tool",
                "side",
                "depth_mm",
                "tabs",
                "tabs.placement",
                "tabs.placement.count",
                "tabs.placement.distances_mm",
            ],
            Kind::Pocket => &["targets", "tool", "depth_mm", "strategy"],
            Kind::Drill => &[
                "targets",
                "tool",
                "cycle",
                "depth_mm",
                "cycle.countersink.diameter_mm",
                "cycle.countersink",
            ],
            Kind::Bore | Kind::Engrave => &["targets", "tool", "depth_mm"],
            Kind::VCarve => &["targets", "tool", "flat_depth_mm", "clearing"],
            Kind::Inlay => &[
                "targets",
                "tool",
                "depth_mm",
                "glue_gap_mm",
                "plug_depth_mm",
            ],
            // The Picture in the targets' place (the record's `image`),
            // the V-bit, the maximum depth (slice 15, #544).
            Kind::PhotoVCarve => &["image", "tool", "max_depth_mm"],
            // Phase 7, slice 12: a rough needs its models and a tool;
            // a finish its strategy too.
            Kind::SurfaceRough => &["targets", "tool"],
            Kind::SurfaceFinish => &["targets", "tool", "strategy"],
        }
    }

    /// Functional 66a and acceptance 97: for each kind the table's first
    /// rows are its Setup rows, Targets and Tool first and then 66a's rows
    /// in 66a's order, and no Setup row comes after another group's.
    #[test]
    fn setup_rows_lead_each_kind() {
        for kind in Kind::ALL {
            let rows = table(kind);
            let setup: Vec<&str> = rows
                .iter()
                .take_while(|r| r.group == Group::Setup)
                .map(|r| r.key)
                .collect();
            assert_eq!(setup, setup_keys(kind), "{kind:?}: the Setup rows lead");
            assert!(
                rows.iter()
                    .skip(setup.len())
                    .all(|r| r.group != Group::Setup),
                "{kind:?}: every Setup row is in the lead"
            );
        }
        assert_eq!(Group::ALL.first(), Some(&Group::Setup), "Setup is first");
    }

    /// Functional 66 and acceptance 73, 97: no key path is in two groups
    /// (nor twice in one), so every field of 68 is shown exactly once;
    /// `fields_table_matches_the_records` is the table-driven half.
    #[test]
    fn every_field_appears_once() {
        for kind in Kind::ALL {
            let mut seen: Vec<&str> = Vec::new();
            for row in table(kind) {
                assert!(
                    !seen.contains(&row.key),
                    "{kind:?}: `{}` has two rows",
                    row.key
                );
                seen.push(row.key);
            }
        }
    }

    /// Functional 66: the name is the header's and *enabled* the list's;
    /// there is no Identity group.
    #[test]
    fn no_identity_group() {
        for kind in Kind::ALL {
            for row in table(kind) {
                assert!(
                    row.key != "name" && row.key != "enabled",
                    "{kind:?} has a `{}` row",
                    row.key
                );
            }
        }
        for row in CLEARING_PASS {
            assert_ne!(row.key, "name");
        }
    }
}

/// Slice 26's closed-group summaries and open state (#618; functional 66;
/// design, "The editors": `editor::summary`).
mod summary {
    use std::collections::BTreeMap;

    use dc_app::Strings;
    use dc_app::editor::{self, Group, fields, summary};
    use dc_app::operations::Kind;
    use dc_job::{Finding, Tier};
    use dc_project::{Operation, OperationId, Project, Units};

    use super::common;

    /// The plaque in `units` with its Panel pocket at the spec's numbers:
    /// a 5 mm safe Z (the plaque's is 15) and its tool's step-down 3 mm
    /// (the plaque's is 4), the Panel's own step-down `null`.
    fn panel(units: Units) -> (Project, Operation) {
        let mut project = common::plaque();
        project.display_units = units;
        let at = project
            .operations
            .iter()
            .position(|o| o.id().as_str() == "op1")
            .expect("the plaque's Panel");
        let panel = fields::set(&project.operations[at], "safe_z_mm", serde_json::json!(5.0))
            .expect("a safe Z");
        project.operations[at] = panel.clone();
        let tool = project
            .tools
            .iter_mut()
            .find(|t| t.id == *panel.tool())
            .expect("the Panel's tool");
        tool.step_down_mm = Some(3.0);
        (project, panel)
    }

    /// Functional 66: a closed group's header summarises its values in the
    /// project's units, through the same rows the fields draw, and a
    /// tool-derived `null` reads as the tool's value.
    #[test]
    fn closed_groups_summarise_their_values() {
        let strings = Strings::english();
        let (project, panel) = panel(Units::Mm);
        assert!(matches!(panel, Operation::Pocket(_)));
        assert_eq!(
            summary::group(&project, &strings, &panel, Group::Strategy),
            "Raster 0°, climb, wall last"
        );
        assert_eq!(
            summary::group(&project, &strings, &panel, Group::Heights),
            "Safe Z 5 mm"
        );
        let depth = summary::group(&project, &strings, &panel, Group::Depth);
        assert!(
            depth.starts_with("Step-down tool's 3 mm"),
            "the step-down is the tool's: {depth}"
        );
        let (inch, panel) = self::panel(Units::Inch);
        assert_eq!(
            summary::group(&inch, &strings, &panel, Group::Heights),
            "Safe Z 0.197 in"
        );
        // Setup is never closed, so it has no summary.
        assert_eq!(summary::group(&project, &strings, &panel, Group::Setup), "");
    }

    /// Row D5 of the worklog, defect 7: an Inlay's closed Cut-out group
    /// said "Cut-out" after its title, the name of the switch that holds
    /// the group, and nothing of what the cut-out is. It says the tool,
    /// whether tabs hold the plug, and the allowance; and *None* when the
    /// Inlay has no cut-out.
    #[test]
    fn closed_cut_out_group_says_its_tool_and_tabs() {
        let strings = Strings::english();
        let project = common::load_dcv(&common::fixture("dc.dcv"));
        let inlay = project
            .operations
            .iter()
            .find(|op| matches!(op, Operation::Inlay(_)))
            .expect("the inlay pair's Inlay")
            .clone();
        let tool = fields::get(&fields::record(&inlay).unwrap(), "cut_out.tool")
            .and_then(|v| v.as_str().map(str::to_owned))
            .expect("the fixture's Inlay has a cut-out");
        let name = &project
            .tools
            .iter()
            .find(|t| t.id.as_str() == tool)
            .expect("the cut-out's tool")
            .name;
        assert_eq!(
            summary::group(&project, &strings, &inlay, Group::CutOut),
            format!("{name}, holding tabs, cut-out allowance 0.2 mm")
        );
        let untabbed = fields::set(&inlay, "cut_out.tabs", serde_json::Value::Null).unwrap();
        assert_eq!(
            summary::group(&project, &strings, &untabbed, Group::CutOut),
            format!("{name}, holding tabs off, cut-out allowance 0.2 mm")
        );
        let none = fields::set(&inlay, "cut_out", serde_json::Value::Null).unwrap();
        assert_eq!(
            summary::group(&project, &strings, &none, Group::CutOut),
            "None"
        );
        // No closed group of any kind repeats its own title as its
        // summary.
        for op in &project.operations {
            for (group, _) in fields::groups(op) {
                let said = summary::group(&project, &strings, op, group);
                assert_ne!(
                    said,
                    strings.get(group.title()),
                    "{group:?} of {}",
                    op.name()
                );
            }
        }
    }

    /// A row is indented under the feature or variant it is nested in
    /// only where that row is drawn with it. A Pocket's raster angle is
    /// its Strategy group's first row, its strategy chosen in Setup, and
    /// a Profile's tab width is under *Corner relief*, its request in
    /// Setup: neither is indented, where each was drawn as if it were its
    /// neighbour's. A ramp's angle under *Entry* and a lead's radius under
    /// *Lead* still are.
    #[test]
    fn a_row_is_indented_only_under_a_parent_drawn_with_it() {
        let plaque = common::plaque();
        let by_name = |name: &str| {
            plaque
                .operations
                .iter()
                .find(|op| op.name() == name)
                .unwrap_or_else(|| panic!("the plaque's {name}"))
        };
        let indented = |op: &Operation, group: Group| -> Vec<(&'static str, bool)> {
            let rows = fields::groups(op)
                .into_iter()
                .find(|(g, _)| *g == group)
                .map(|(_, rows)| rows)
                .unwrap_or_default();
            rows.iter()
                .map(|row| (row.key, row.indented_among(rows.iter().copied())))
                .collect()
        };
        let strategy = indented(by_name("Panel"), Group::Strategy);
        assert_eq!(
            strategy.first(),
            Some(&("strategy.raster.angle_deg", false)),
            "{strategy:?}"
        );
        assert!(
            strategy.iter().all(|(_, indented)| !indented),
            "{strategy:?}"
        );
        let corners = indented(by_name("Cut out"), Group::CornersAndTabs);
        assert!(corners.len() > 3, "{corners:?}");
        assert!(corners.iter().all(|(_, indented)| !indented), "{corners:?}");
        let entry = indented(by_name("Cut out"), Group::EntryAndLeads);
        for (key, want) in [
            ("entry", false),
            ("entry.ramp.angle_deg", true),
            ("lead", false),
            ("lead.radius_mm", true),
        ] {
            assert!(entry.contains(&(key, want)), "{key}: {entry:?}");
        }
    }

    /// Functional 66: every group but Setup starts closed; a group holding
    /// a located warning opens by itself, and only it: the Pocket's
    /// `relief_corner_too_tight` is Corners and tabs'.
    #[test]
    fn located_finding_opens_its_group() {
        let (_, panel) = panel(Units::Mm);
        let none = BTreeMap::new();
        for (group, _) in fields::groups(&panel) {
            assert_eq!(
                summary::open(&none, Kind::Pocket, group),
                group == Group::Setup,
                "{group:?} on first show"
            );
        }
        let findings = [Finding::warning(
            "relief_corner_too_tight",
            "a corner of `pocket` is too tight for its dogbone",
        )
        .for_op(Some(OperationId::new("op1")))];
        assert_eq!(findings[0].tier, Tier::Warning);
        let located = editor::Located::of(&findings, &panel);
        assert_eq!(
            summary::opened(&panel, &located),
            [Group::CornersAndTabs],
            "the warning opens Corners and tabs, and nothing else"
        );
        assert_eq!(
            located.group(Group::CornersAndTabs),
            Some((Tier::Warning, 1)),
            "and its closed header counts it"
        );
        // Another operation's finding opens nothing here.
        let elsewhere = [findings[0].clone().for_op(Some(OperationId::new("op2")))];
        let located = editor::Located::of(&elsewhere, &panel);
        assert!(summary::opened(&panel, &located).is_empty());
    }
}

/// The maintainer's decision of 2026-11-24: a cut as deep as the stock is
/// thick is a through cut, and the window says so under Depth: how far
/// below the stock it goes, or, with no allowance, that it stops at the
/// bottom and what to set. A cut that stops in the stock has no such
/// line. The plaque's stock is 11.8 mm.
#[test]
fn depth_says_when_the_cut_goes_through() {
    let mut h = dc_app::test_support::Harness::from_project(common::plaque());
    let strings = h.app.strings().clone();
    let id = h
        .app
        .project()
        .operations
        .iter()
        .find(|o| matches!(o, Operation::Profile(_)))
        .unwrap()
        .id()
        .clone();
    let under_depth = |h: &dc_app::test_support::Harness| {
        let op = op_of(h, id.as_str());
        texts(&editor::notes(
            h.app.project(),
            &strings,
            &op,
            &editor::Slot::of(row_of(&op, "depth_mm")),
        ))
        .0
    };
    let set = |h: &mut dc_app::test_support::Harness, key: &str, text: &str| {
        let op = op_of(h, id.as_str());
        let command = editor::commit_text(h.app.project(), &op, row_of(&op, key), text);
        run_edit(h, command);
    };
    // As the fixture has it: 12 mm deep in 11.8 mm stock, allowance 0.2.
    assert_eq!(
        under_depth(&h),
        ["Through cut: to 0.2 mm below the stock, into the spoilboard"]
    );
    // The stock's own thickness is enough.
    set(&mut h, "depth_mm", "11.8");
    assert_eq!(
        under_depth(&h),
        ["Through cut: to 0.2 mm below the stock, into the spoilboard"]
    );
    // No allowance: it stops at the bottom, and says what would take it
    // through.
    set(&mut h, "through_cut_allowance_mm", "0");
    assert_eq!(
        under_depth(&h),
        ["Through cut: stops at the stock bottom. Set a Through-cut allowance to go past it"]
    );
    // Short of the bottom: an ordinary cut.
    set(&mut h, "depth_mm", "6");
    assert!(under_depth(&h).is_empty());
}

/// Capability 200 (both-ways addendum, slice 52): the Direction help of
/// a Pocket and a Surface Rough says that raster lines are cut back and
/// forth whatever the Direction, and that Direction sets the rings; a
/// Profile's keeps the plain milling-mode help.
#[test]
fn raster_direction_help_says_lines_alternate() {
    use dc_project::test_support::{sample_pocket, sample_surface_rough};
    let strings = Strings::english();
    for op in [
        Operation::Pocket(sample_pocket()),
        Operation::SurfaceRough(sample_surface_rough()),
    ] {
        let help = strings.get(row_of(&op, "direction").help);
        assert!(help.contains("back and forth"), "{}: {help}", op.name());
        assert!(help.contains("rings"), "{}: {help}", op.name());
    }
    let profile = dc_project::test_support::sample_project().operations[0].clone();
    assert!(matches!(profile, Operation::Profile(_)));
    let help = strings.get(row_of(&profile, "direction").help);
    assert!(!help.contains("back and forth"), "{help}");
}

/// F3-6 (both-ways addendum, slice 52): a Surface Rough cut in raster
/// lines shows, under its Direction, that the lines already alternate;
/// with Offset rings it shows nothing there.
#[test]
fn rough_direction_note_is_shown() {
    use dc_project::test_support::{relief_project, sample_surface_rough};
    let strings = Strings::english();
    let project = relief_project();
    let raster = Operation::SurfaceRough(dc_project::SurfaceRoughOp {
        clearance: dc_project::ClearanceStrategy::Raster { angle_deg: 0.0 },
        ..sample_surface_rough()
    });
    let (lines, alert) = texts(&editor::notes(
        &project,
        &strings,
        &raster,
        &editor::Slot::of(row_of(&raster, "direction")),
    ));
    assert!(!alert);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("back and forth"), "{lines:?}");
    let offset = Operation::SurfaceRough(sample_surface_rough());
    let (lines, _) = texts(&editor::notes(
        &project,
        &strings,
        &offset,
        &editor::Slot::of(row_of(&offset, "direction")),
    ));
    assert!(lines.is_empty(), "{lines:?}");
}

/// Capability 202 (both-ways addendum, slice 53): the lifting hint's
/// words, as the functional spec writes them, in whole minutes.
#[test]
fn lifting_hint_reads_as_the_spec_writes_it() {
    let strings = Strings::english();
    assert_eq!(
        editor::surface::lifting_text(&strings, 18.0 * 60.0 + 10.0, 29.0 * 60.0 - 5.0),
        "Lifting between passes: about 18 min of 29. Both ways links most passes."
    );
}

/// Carved-inlay addendum, capability 213: the lines under an Inlay's
/// *On the model's surface*, in the project's units: the pocket's floor,
/// the slope against the bit's limit (an alert past it), the male board
/// needed (an alert when the board set is thinner) and the plug's back.
#[test]
fn the_surface_lines_say_floor_slope_board_and_back() {
    let project = dc_project::test_support::sample_project();
    let strings = dc_app::Strings::english();
    let mut facts = dc_job::SurfaceFacts {
        floor_mm: (3.2, 10.75),
        steepest_deg: 31.6,
        limit_deg: 70.0,
        male: Some(dc_job::MaleFacts {
            width_mm: 60.0,
            height_mm: 58.0,
            thickness_mm: 13.8,
            too_thin: false,
            back_above_mm: Some(4.25),
        }),
    };
    let lines = |facts: &dc_job::SurfaceFacts| -> Vec<(String, bool)> {
        dc_app::editor::carved::surface_notes(&project, &strings, facts)
            .into_iter()
            .map(|n| (n.text, n.alert))
            .collect()
    };
    let shown = lines(&facts);
    let texts: Vec<&str> = shown.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        texts,
        [
            "pocket floor 3.2 mm to 10.75 mm below the stock top",
            "steepest slope under the design 32° (the bit follows up to 70°)",
            "male board at least 60 mm × 58 mm × 13.8 mm",
            "the plug's back stands 4.25 mm above the stock top once seated",
        ]
    );
    assert!(shown.iter().all(|(_, alert)| !alert));
    facts.steepest_deg = 72.0;
    facts.male = facts.male.map(|m| dc_job::MaleFacts {
        too_thin: true,
        back_above_mm: None,
        ..m
    });
    let shown = lines(&facts);
    assert_eq!(shown.len(), 3);
    assert!(shown[1].1 && shown[2].1, "{shown:?}");
}

/// Rest roughing (`docs/specs/phase-7/rest-rough.md`, capability 225):
/// a Surface Rough's panel has *Rest of*, offering the enabled Surface
/// Roughs before it on its side, in list order, and none for the first.
/// Choosing *None* makes a rest rough a plain rough, one step.
#[test]
fn a_rest_roughs_rest_of_offers_earlier_roughs_on_its_side() {
    let mut relief = dc_project::test_support::relief_project();
    let Some(Operation::SurfaceRough(rough)) = relief
        .operations
        .iter()
        .find(|o| o.id().as_str() == "o2")
        .cloned()
    else {
        panic!("the relief has its rough o2");
    };
    let off = dc_project::SurfaceRoughOp {
        id: dc_project::OperationId::new("o7"),
        name: "Off".into(),
        enabled: false,
        ..rough.clone()
    };
    let rest = dc_project::SurfaceRoughOp {
        id: dc_project::OperationId::new("o8"),
        name: "Rough rest".into(),
        tool: dc_project::ToolId::new("t2"),
        rest_of: Some(rough.id.clone()),
        ..rough
    };
    relief.operations.push(Operation::SurfaceRough(off));
    relief.operations.push(Operation::SurfaceRough(rest));
    let mut h = dc_app::test_support::Harness::from_project(relief);
    let offered = |h: &dc_app::test_support::Harness, id: &str| -> Vec<String> {
        editor::earlier_pockets(h.app.project(), &op_of(h, id))
            .into_iter()
            .map(|(id, name)| format!("{id} {name}"))
            .collect()
    };
    assert_eq!(offered(&h, "o8"), ["o2 Rough"], "not the disabled one");
    assert!(offered(&h, "o2").is_empty(), "the first rough has none");
    let rest = op_of(&h, "o8");
    let row = row_of(&rest, "rest_of");
    assert!(matches!(row.kind, FieldKind::EarlierPocket));
    assert_eq!(row.group, Group::Strategy);
    let label = run_edit(&mut h, editor::set_earlier_pocket(&rest, row, None));
    assert!(label.ends_with("of “Rough rest”"), "{label}");
    let Operation::SurfaceRough(plain) = op_of(&h, "o8") else {
        panic!("still a Surface Rough");
    };
    assert_eq!(plain.rest_of, None);
}
