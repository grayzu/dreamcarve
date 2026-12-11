// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Shared and own (capability 189, acceptance 220 and 221): every shared
//! key of every kind that may have a twin is carried, generated from the
//! serialized form so that a field added later cannot be missed; own keys
//! stay; Left and Right swap; a Pocket's `rest_of` is named across.

use super::*;
use crate::model::Side;
use crate::side::Face;
use crate::test_support::{
    sample_bore, sample_drill, sample_engrave, sample_pocket, sample_project,
    sample_surface_finish, sample_surface_rough, sample_v_carve,
};
use serde_json::json;

/// One operation of each kind that may have a twin.
fn every_kind() -> Vec<Operation> {
    let mut all = sample_project().operations;
    all.extend([
        Operation::Pocket(sample_pocket()),
        Operation::Drill(sample_drill()),
        Operation::Bore(sample_bore()),
        Operation::SurfaceRough(sample_surface_rough()),
        Operation::SurfaceFinish(sample_surface_finish()),
    ]);
    all
}

/// `op` as the other side's operation `id`, named `name`, disabled,
/// with every shared key of its record changed to another value of the
/// same type the reader takes.
fn other(op: &Operation) -> Operation {
    let mut record = record(op).unwrap();
    record.insert("id".into(), json!("o99"));
    record.insert("name".into(), json!("Other"));
    record.insert("enabled".into(), json!(false));
    record.insert("face".into(), json!("bottom"));
    serde_json::from_value(Value::Object(record)).unwrap()
}

#[test]
fn own_keys_stay() {
    let project = sample_project();
    for op in every_kind() {
        let onto = other(&op);
        let carried = carried(&project, &op, &onto).unwrap();
        assert_eq!(carried.id().as_str(), "o99");
        assert_eq!(carried.name(), "Other");
        assert!(!carried.enabled());
        assert_eq!(carried.face(), Face::Bottom);
        assert_eq!(differences(&project, &op, &carried), Vec::<String>::new());
    }
    // A Profile's tab request is its own.
    let Operation::Profile(mut profile) = sample_project().operations.remove(0) else {
        panic!("a Profile");
    };
    let mut onto = profile.clone();
    onto.tabs = None;
    profile.depth = Some(crate::Depth::Through);
    let carried = carried(
        &project,
        &Operation::Profile(profile),
        &Operation::Profile(onto),
    )
    .unwrap();
    let Operation::Profile(carried) = carried else {
        panic!("a Profile");
    };
    assert_eq!(carried.tabs, None);
    assert_eq!(carried.depth, Some(crate::Depth::Through));
}

/// Generated from each kind's serialized form: every key that is not
/// own is carried. A number becomes another; a bool its negation; a
/// string the same (an id, a tag: changing it would not read). Each is
/// changed in the source alone, and the carried operation has it.
#[test]
fn every_shared_key_is_carried() {
    let project = sample_project();
    for op in every_kind() {
        let kind = op.kind();
        let source = record(&op).unwrap();
        let mut changed = 0;
        for (key, value) in &source {
            if is_own(kind, key) {
                continue;
            }
            let new = match value {
                Value::Number(n) => json!(n.as_f64().unwrap() + 0.25),
                Value::Bool(b) => json!(!b),
                _ => continue,
            };
            let mut edited = source.clone();
            edited.insert(key.clone(), new.clone());
            let Ok(from) = serde_json::from_value::<Operation>(Value::Object(edited)) else {
                continue;
            };
            let onto = other(&op);
            let carried = carried(&project, &from, &onto).unwrap();
            assert_eq!(
                record(&carried).unwrap().get(key),
                Some(&new),
                "{kind}.{key}"
            );
            assert_eq!(
                differences(&project, &from, &onto).first(),
                Some(key),
                "{kind}.{key}"
            );
            changed += 1;
        }
        assert!(changed >= 3, "{kind}: only {changed} keys tried");
    }
}

#[test]
fn left_right_swap() {
    let project = sample_project();
    for (side, twin_side) in [
        (Side::Left, Side::Right),
        (Side::Right, Side::Left),
        (Side::Outside, Side::Outside),
        (Side::Inside, Side::Inside),
        (Side::OnLine, Side::OnLine),
    ] {
        let Operation::Profile(mut profile) = sample_project().operations.remove(0) else {
            panic!("a Profile");
        };
        profile.side = side;
        let from = Operation::Profile(profile);
        let Operation::Profile(carried) = carried(&project, &from, &other(&from)).unwrap() else {
            panic!("a Profile");
        };
        assert_eq!(carried.side, twin_side, "{side:?}");
        // So the two agree.
        assert_eq!(
            first_difference(&project, &from, &Operation::Profile(carried)),
            None
        );
    }
}

#[test]
fn rest_of_maps() {
    let mut project = sample_project();
    let mut rough = sample_pocket();
    rough.id = OperationId::new("r1");
    rough.twin = Some(OperationId::new("r2"));
    let mut rough_twin = sample_pocket();
    rough_twin.id = OperationId::new("r2");
    rough_twin.face = Face::Bottom;
    rough_twin.twin = Some(OperationId::new("r1"));
    let mut rest = sample_pocket();
    rest.id = OperationId::new("p1");
    rest.rest_of = Some(OperationId::new("r1"));
    project.operations.extend([
        Operation::Pocket(rough),
        Operation::Pocket(rough_twin.clone()),
        Operation::Pocket(rest.clone()),
    ]);
    let from = Operation::Pocket(rest.clone());
    let Operation::Pocket(across) = carried(&project, &from, &other(&from)).unwrap() else {
        panic!("a Pocket");
    };
    assert_eq!(across.rest_of, Some(OperationId::new("r2")));
    // With no twin of the rough, it cannot be carried.
    let mut lone = rest;
    lone.rest_of = Some(OperationId::new("o2"));
    let from = Operation::Pocket(lone);
    assert_eq!(
        carried(&project, &from, &other(&from)),
        Err(TwinRefusal::RestOf {
            rest_of: OperationId::new("o2")
        })
    );
}

#[test]
fn refused_kinds() {
    assert!(matches!(
        may_have_twin(&Operation::Engrave(sample_engrave())),
        Err(TwinRefusal::MirrorImage { kind: "Engrave" })
    ));
    assert!(matches!(
        may_have_twin(&Operation::VCarve(sample_v_carve())),
        Err(TwinRefusal::MirrorImage { kind: "V-Carve" })
    ));
    for op in every_kind() {
        assert_eq!(may_have_twin(&op), Ok(()), "{}", op.kind());
    }
}
