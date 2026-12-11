// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The depth Problems (`docs/specs/phase-7/twins-and-through.md`,
//! capabilities 195, 197 and 198, acceptance 226 and 227; design
//! addendum, "Validation"): each raised by the smallest project that
//! should raise it, at the depth's field, and by no committed fixture.

use super::super::*;
use crate::model::{DrillCycle, Stock};
use crate::side::{Flip, Sides};
use crate::test_support::{profile_mut, sample_drill, sample_engrave, sample_project};
use std::path::{Path, PathBuf};

/// The codes of every depth Problem.
const DEPTH_CODES: [&str; 6] = [
    "depth_past_stock",
    "depth_short_of_through",
    "depth_leave_past_stock",
    "depth_middle_through",
    "depth_middle_one_sided",
    "depth_choice_refused",
];

/// The sample, `thickness_mm` thick (`None`, unset), with two sides when
/// `two`, its Profile `depth` deep with the allowance `allowance_mm`.
fn sample(thickness_mm: Option<f64>, two: bool, depth: Depth, allowance_mm: f64) -> Project {
    let mut p = sample_project();
    p.stock = Stock {
        thickness_mm,
        sides: if two {
            Sides::Two {
                flip: Flip::LeftToRight,
            }
        } else {
            Sides::One
        },
        ..p.stock
    };
    let profile = profile_mut(&mut p);
    profile.depth = Some(depth);
    profile.through_cut_allowance_mm = allowance_mm;
    p
}

/// The depth Problems of `p`, as codes.
fn depth_codes(p: &Project) -> Vec<&'static str> {
    validate(p)
        .iter()
        .map(Problem::code)
        .filter(|code| DEPTH_CODES.contains(code))
        .collect()
}

/// The one depth Problem of `p`, which must stand on its field.
fn the_one(p: &Project, code: &str) {
    let problems: Vec<Problem> = validate(p)
        .into_iter()
        .filter(|problem| problem.code() == code)
        .collect();
    assert_eq!(problems.len(), 1, "{code}: {problems:?}");
    assert_eq!(
        problems[0].field().as_deref(),
        Some("operations[o1].depth_mm"),
        "{code}"
    );
    assert!(problems[0].is_error(), "{code}");
}

#[test]
fn plain_depth_past_stock_is_an_error_at_the_field() {
    the_one(
        &sample(Some(6.0), false, Depth::Mm(6.5), 0.0),
        "depth_past_stock",
    );
    the_one(
        &sample(Some(6.0), false, Depth::Mm(6.3), 0.2),
        "depth_past_stock",
    );
    for (depth_mm, allowance_mm) in [(6.0, 0.0), (6.2, 0.2), (5.0, 0.0)] {
        assert_eq!(
            depth_codes(&sample(Some(6.0), false, Depth::Mm(depth_mm), allowance_mm)),
            Vec::<&str>::new(),
            "{depth_mm} {allowance_mm}"
        );
    }
}

#[test]
fn leave_of_the_thickness_is_an_error() {
    the_one(
        &sample(Some(18.0), false, Depth::Leave { leave_mm: 18.0 }, 0.2),
        "depth_leave_past_stock",
    );
    the_one(
        &sample(Some(18.0), false, Depth::Leave { leave_mm: 20.0 }, 0.2),
        "depth_leave_past_stock",
    );
    assert_eq!(
        depth_codes(&sample(
            Some(18.0),
            false,
            Depth::Leave { leave_mm: 0.5 },
            0.2
        )),
        Vec::<&str>::new()
    );
}

#[test]
fn middle_through_the_stock_from_one_side_is_an_error() {
    the_one(
        &sample(Some(18.0), true, Depth::Middle, 9.0),
        "depth_middle_through",
    );
    assert_eq!(
        depth_codes(&sample(Some(18.0), true, Depth::Middle, 0.2)),
        Vec::<&str>::new()
    );
}

#[test]
fn middle_in_a_one_sided_project_is_an_error() {
    the_one(
        &sample(Some(18.0), false, Depth::Middle, 0.2),
        "depth_middle_one_sided",
    );
}

#[test]
fn a_choice_where_it_is_refused_is_an_error() {
    // A countersink's depth follows its tool: no choice.
    let mut p = sample(Some(18.0), true, Depth::Mm(5.0), 0.0);
    let mut sink = sample_drill();
    sink.cycle = DrillCycle::Countersink {
        diameter_mm: 6.0,
        start_depth_mm: 0.0,
        start_plane_cleared_externally: false,
    };
    sink.depth = Some(Depth::Through);
    p.operations.push(Operation::Drill(sink));
    // To the middle on an Engrave.
    let mut engrave = sample_engrave();
    engrave.depth = Some(Depth::Middle);
    p.operations.push(Operation::Engrave(engrave));
    let refused: Vec<Option<String>> = validate(&p)
        .iter()
        .filter(|problem| problem.code() == "depth_choice_refused")
        .map(Problem::field)
        .collect();
    assert_eq!(
        refused,
        vec![
            Some("operations[o3].depth_mm".to_owned()),
            Some("operations[o4].depth_mm".to_owned())
        ]
    );
    // Through on an Engrave is a through cut, as a number is.
    let mut p = sample(Some(18.0), false, Depth::Mm(5.0), 0.0);
    let mut engrave = sample_engrave();
    engrave.depth = Some(Depth::Through);
    p.operations.push(Operation::Engrave(engrave));
    assert_eq!(depth_codes(&p), Vec::<&str>::new());
}

#[test]
fn with_no_thickness_the_unset_thickness_is_the_one_error() {
    for depth in [
        Depth::Through,
        Depth::Leave { leave_mm: 0.5 },
        Depth::Middle,
    ] {
        let p = sample(None, true, depth, 0.2);
        assert_eq!(depth_codes(&p), Vec::<&str>::new(), "{depth:?}");
        assert!(
            validate(&p).contains(&Problem::StockThicknessUnset),
            "{depth:?}"
        );
    }
}

/// Every committed `.dcv` under `dir`.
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
fn no_committed_fixture_raises_a_depth_problem() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    dcv_files(&root, &mut files);
    assert!(files.len() > 150, "found only {}", files.len());
    for path in files {
        let Ok(loaded) = crate::load(&std::fs::read(&path).unwrap()) else {
            continue;
        };
        assert_eq!(
            depth_codes(&loaded.project),
            Vec::<&str>::new(),
            "{}",
            path.display()
        );
    }
    // And the codes exist.
    for code in DEPTH_CODES {
        assert!(Problem::CODES.contains(&code), "{code}");
    }
}

/// The `depth_short_of_through` warnings of `p`.
fn short_of_through(p: &Project) -> Vec<Problem> {
    validate(p)
        .into_iter()
        .filter(|problem| problem.code() == "depth_short_of_through")
        .collect()
}

/// Capability 198 (open question 9): a plain depth that leaves less than
/// 1 mm of stock above the far face is a warning at the depth's field,
/// naming what it leaves.
#[test]
fn depth_short_of_through_is_a_warning_at_the_field() {
    let p = sample(Some(18.0), false, Depth::Mm(17.5), 0.2);
    let problems = short_of_through(&p);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(
        problems[0].field().as_deref(),
        Some("operations[o1].depth_mm")
    );
    assert!(!problems[0].is_error(), "a warning");
    let text = problems[0].to_string();
    assert!(text.contains("leaves 0.5 mm"), "{text}");
    // Two-sided, from either face, the same.
    let p = sample(Some(18.0), true, Depth::Mm(17.9), 0.0);
    assert_eq!(short_of_through(&p).len(), 1);
}

/// A depth a millimetre or more short, one that reaches the far face (a
/// through cut, with or without the allowance), a choice (Leave keeps a
/// skin on purpose), and an unset thickness, raise nothing.
#[test]
fn depth_short_of_through_only_under_a_millimetre() {
    for depth_mm in [17.0, 16.0, 6.0, 18.0, 18.2] {
        let p = sample(Some(18.0), false, Depth::Mm(depth_mm), 0.2);
        assert!(short_of_through(&p).is_empty(), "{depth_mm}");
    }
    for depth in [
        Depth::Through,
        Depth::Leave { leave_mm: 0.5 },
        Depth::Middle,
    ] {
        let p = sample(Some(18.0), true, depth, 0.2);
        assert!(short_of_through(&p).is_empty(), "{depth:?}");
    }
    let p = sample(None, false, Depth::Mm(17.5), 0.2);
    assert!(short_of_through(&p).is_empty());
    assert!(Problem::CODES.contains(&"depth_short_of_through"));
}
