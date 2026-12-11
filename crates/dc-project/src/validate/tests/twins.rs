// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Twins in a file that does not agree (capabilities 194 and 199,
//! acceptance 223): each case of `twin_broken`, `twin_kind_refused` and
//! `twin_differs`, raised by the smallest project that should raise it,
//! at the operation's `twin`, and by no committed fixture.

use super::super::*;
use crate::model::Stock;
use crate::side::{Face, Flip, Sides};
use crate::test_support::{sample_engrave, sample_pocket, sample_project};
use std::path::{Path, PathBuf};

const TWIN_CODES: [&str; 3] = ["twin_broken", "twin_kind_refused", "twin_differs"];

fn id(text: &str) -> OperationId {
    OperationId::new(text)
}

/// The sample, two-sided, with Profile `o1` on the top named `Profile
/// 1` and a copy `o2` on the bottom named `Profile 2`, each naming the
/// other.
fn pair() -> Project {
    let mut p = sample_project();
    p.stock = Stock {
        thickness_mm: Some(18.0),
        sides: Sides::Two {
            flip: Flip::LeftToRight,
        },
        ..p.stock
    };
    let Operation::Profile(mut top) = p.operations.remove(0) else {
        panic!("a Profile");
    };
    top.name = "Profile 1".into();
    top.tabs = None;
    let mut bottom = top.clone();
    bottom.id = id("o2");
    bottom.name = "Profile 2".into();
    bottom.face = Face::Bottom;
    top.twin = Some(id("o2"));
    bottom.twin = Some(id("o1"));
    p.operations = vec![Operation::Profile(top), Operation::Profile(bottom)];
    p
}

/// The twin Problems of `p` as (code, operation, message).
fn found(p: &Project) -> Vec<(&'static str, Option<String>, String)> {
    validate(p)
        .into_iter()
        .filter(|problem| TWIN_CODES.contains(&problem.code()))
        .map(|problem| (problem.code(), problem.field(), problem.to_string()))
        .collect()
}

fn set_twin(p: &mut Project, of: &str, twin: Option<&str>) {
    for op in &mut p.operations {
        if op.id().as_str() == of {
            *op = op.clone().with_twin(twin.map(id));
        }
    }
}

#[test]
fn a_pair_is_clean() {
    assert_eq!(found(&pair()), vec![]);
}

#[test]
fn not_named_back() {
    let mut p = pair();
    let mut third = p.operations[1].clone().with_id(id("o3"));
    third = third.with_twin(None);
    if let Operation::Profile(o) = &mut third {
        o.name = "Profile 3".into();
    }
    p.operations.push(third);
    set_twin(&mut p, "o2", Some("o3"));
    let all = found(&p);
    assert!(
        all.iter()
            .any(|(code, field, message)| *code == "twin_broken"
                && field.as_deref() == Some("operations[o1].twin")
                && message.contains("`Profile 2` (bottom)")
                && message.contains("but `Profile 2` names `Profile 3`")),
        "{all:?}"
    );
}

#[test]
fn named_by_two() {
    let mut p = pair();
    let mut third = p.operations[0].clone().with_id(id("o3"));
    third = third.with_twin(Some(id("o2")));
    p.operations.push(third);
    let all = found(&p);
    assert!(
        all.iter()
            .any(|(code, _, message)| *code == "twin_broken" && message.contains("one twin")),
        "{all:?}"
    );
}

#[test]
fn no_such_operation() {
    let mut p = pair();
    set_twin(&mut p, "o1", Some("o9"));
    let all = found(&p);
    assert!(
        all.iter()
            .any(|(code, field, message)| *code == "twin_broken"
                && field.as_deref() == Some("operations[o1].twin")
                && message.contains("`o9`")
                && message.contains("no such operation")),
        "{all:?}"
    );
}

#[test]
fn same_side() {
    let mut p = pair();
    p.operations[1] = p.operations[1].clone().with_face(Face::Top);
    let all = found(&p);
    assert!(
        all.iter()
            .any(|(code, _, message)| *code == "twin_broken" && message.contains("opposite sides")),
        "{all:?}"
    );
}

#[test]
fn different_kinds() {
    let mut p = pair();
    let mut pocket = sample_pocket();
    pocket.id = id("o2");
    pocket.face = Face::Bottom;
    pocket.twin = Some(id("o1"));
    p.operations[1] = Operation::Pocket(pocket);
    let all = found(&p);
    assert!(
        all.iter()
            .any(|(code, _, message)| *code == "twin_broken" && message.contains("of one kind")),
        "{all:?}"
    );
}

#[test]
fn one_sided() {
    let mut p = pair();
    p.stock.sides = Sides::One;
    p.operations[1] = p.operations[1].clone().with_face(Face::Top);
    let all = found(&p);
    assert!(
        all.iter()
            .any(|(code, _, message)| *code == "twin_broken" && message.contains("one-sided")),
        "{all:?}"
    );
}

#[test]
fn kind_refused() {
    let mut p = pair();
    let mut engrave = sample_engrave();
    engrave.twin = Some(id("o1"));
    p.operations.push(Operation::Engrave(engrave));
    let all = found(&p);
    assert!(
        all.iter()
            .any(|(code, field, _)| *code == "twin_kind_refused"
                && field.as_deref() == Some("operations[o4].twin")),
        "{all:?}"
    );
}

#[test]
fn differs_names_the_first_setting() {
    let mut p = pair();
    if let Operation::Profile(o) = &mut p.operations[1] {
        o.safe_z_mm = 9.0;
    }
    let all = found(&p);
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].0, "twin_differs");
    assert!(all[0].2.contains("safe_z_mm"), "{}", all[0].2);
    assert!(all[0].1.as_deref() == Some("operations[o1].twin"));
}

fn dcv_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "target" && !name.starts_with('.') {
                dcv_files(&path, found);
            }
        } else if name.ends_with(".dcv") {
            found.push(path);
        }
    }
}

#[test]
fn no_committed_fixture_raises_a_twin_problem() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    dcv_files(&root, &mut files);
    for path in files {
        let Ok(loaded) = crate::load(&std::fs::read(&path).unwrap()) else {
            continue;
        };
        assert_eq!(found(&loaded.project), vec![], "{}", path.display());
    }
    for code in TWIN_CODES {
        assert!(Problem::CODES.contains(&code), "{code}");
    }
}
