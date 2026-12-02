// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! SVG import on deeply nested and very wide XML (phase 7 worklog,
//! "Decisions made while building", the maintainer's decision of
//! 2026-12-02 on SVG import).
//!
//! `usvg` reads an SVG through `roxmltree`, which parses an element's
//! children by recursion with no bound and compares an element's
//! attributes pairwise. A file nested deeply enough overflows the stack,
//! which aborts the whole process. So each deep case runs in a child
//! process, this test binary run again on that one test: a stack
//! overflow there is a failed test here, not a lost test run.

#![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]

use std::process::Command;

use dc_import::prep::walk::walk;
use dc_import::{ImportError, MAX_SVG_ATTRIBUTES, MAX_SVG_DEPTH, SvgImportOptions, import_svg};

/// Set in the child process: the case to run in it.
const CHILD: &str = "DC_SVG_LIMITS_CHILD";

/// Runs the test named `test` again in a child process with [`CHILD`]
/// set, and fails, with what the child printed, unless it passed.
fn in_child(test: &str) -> bool {
    if std::env::var_os(CHILD).is_some() {
        return true;
    }
    let output = Command::new(std::env::current_exe().expect("the test binary"))
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .output()
        .expect("the test binary runs again");
    assert!(
        output.status.success(),
        "{test} failed in its child process ({}):\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    false
}

/// An SVG of a rectangle inside `depth` nested groups.
fn nested(depth: usize) -> Vec<u8> {
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10">"#,
    );
    svg.push_str(&"<g>".repeat(depth));
    svg.push_str(r#"<rect width="5" height="5"/>"#);
    svg.push_str(&"</g>".repeat(depth));
    svg.push_str("</svg>");
    svg.into_bytes()
}

/// An SVG whose rectangle carries `count` attributes beyond its size.
fn wide(count: usize) -> Vec<u8> {
    let mut rect = String::from(r#"<rect width="5" height="5""#);
    for i in 0..count {
        rect.push_str(&format!(r#" data-a{i}="{i}""#));
    }
    rect.push_str("/>");
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10">{rect}</svg>"#
    )
    .into_bytes()
}

/// A file nested 100,000 groups deep is refused by name, before it is
/// parsed, by the importer and by image prep's walk alike; on a thread
/// of 256 KiB of stack, so a parse that recursed would not be hidden by
/// a large one.
#[test]
fn a_deeply_nested_svg_is_refused() {
    if !in_child("a_deeply_nested_svg_is_refused") {
        return;
    }
    let bytes = nested(100_000);
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let err = import_svg(&bytes, &SvgImportOptions::new()).expect_err("too deep");
            assert!(
                matches!(err, ImportError::SvgTooDeep { limit } if limit == MAX_SVG_DEPTH),
                "{err:?}"
            );
            assert!(
                err.to_string()
                    .contains(&format!("nested more than {MAX_SVG_DEPTH}")),
                "{err}"
            );
            let err = walk(&bytes).expect_err("too deep");
            assert!(matches!(err, ImportError::SvgTooDeep { .. }), "{err:?}");
        })
        .expect("a thread")
        .join()
        .expect("the thread ends");
}

/// A file nested exactly as deep as the limit imports, on the stack of
/// a spawned thread (2 MiB, what the app's workers have): the limit is
/// below what the parser and usvg can take.
#[test]
fn an_svg_nested_to_the_limit_imports() {
    if !in_child("an_svg_nested_to_the_limit_imports") {
        return;
    }
    // The root and the groups hold others; the rectangle, which holds
    // nothing, opens no level.
    let bytes = nested(MAX_SVG_DEPTH - 1);
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let (import, _) = import_svg(&bytes, &SvgImportOptions::new()).expect("imports");
            assert_eq!(import.definitions.len(), 1);
            walk(&bytes).expect("walks");
            let err = import_svg(&nested(MAX_SVG_DEPTH), &SvgImportOptions::new())
                .expect_err("one deeper");
            assert!(matches!(err, ImportError::SvgTooDeep { .. }), "{err:?}");
        })
        .expect("a thread")
        .join()
        .expect("the thread ends");
}

/// An element with thousands of attributes is refused by name before
/// `roxmltree` compares them pairwise; one with as many as the limit
/// allows imports.
#[test]
fn an_element_with_thousands_of_attributes_is_refused() {
    let err = import_svg(&wide(5_000), &SvgImportOptions::new()).expect_err("too wide");
    assert!(
        matches!(err, ImportError::SvgTooManyAttributes { limit } if limit == MAX_SVG_ATTRIBUTES),
        "{err:?}"
    );
    assert!(
        err.to_string()
            .contains(&format!("more than {MAX_SVG_ATTRIBUTES} attributes")),
        "{err}"
    );
    let err = walk(&wide(5_000)).expect_err("too wide");
    assert!(
        matches!(err, ImportError::SvgTooManyAttributes { .. }),
        "{err:?}"
    );
    // The rectangle's own width and height count.
    let (import, _) =
        import_svg(&wide(MAX_SVG_ATTRIBUTES - 2), &SvgImportOptions::new()).expect("imports");
    assert_eq!(import.definitions.len(), 1);
    let err =
        import_svg(&wide(MAX_SVG_ATTRIBUTES - 1), &SvgImportOptions::new()).expect_err("one more");
    assert!(
        matches!(err, ImportError::SvgTooManyAttributes { .. }),
        "{err:?}"
    );
}
