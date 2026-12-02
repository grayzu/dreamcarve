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

/// An SVG whose internal DTD declares ten entities, each holding fifty
/// groups and a reference to the next: the text is never more than 51
/// elements deep, and expanded it is 500.
fn entity_nested() -> Vec<u8> {
    let mut subset = String::new();
    for i in 1..10 {
        subset.push_str(&format!(
            "<!ENTITY e{i} \"{}&e{};{}\">",
            "<g>".repeat(50),
            i + 1,
            "</g>".repeat(50)
        ));
    }
    subset.push_str(r#"<!ENTITY e10 "<rect width='5' height='5'/>">"#);
    format!(
        r#"<?xml version="1.0"?><!DOCTYPE svg [{subset}]><svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm" viewBox="0 0 10 10">&e1;</svg>"#
    )
    .into_bytes()
}

/// `roxmltree` expands an entity's markup into the tree, up to ten
/// references deep, so an internal DTD can make a file far deeper than
/// its text. An entity whose value holds markup (a `<`, or a character
/// reference that could be one) is refused before parsing, by the
/// importer and by image prep's walk; in a child process, as a parse
/// that went deep could overflow the stack.
#[test]
fn an_entity_holding_markup_is_refused() {
    if !in_child("an_entity_holding_markup_is_refused") {
        return;
    }
    for bytes in [
        entity_nested(),
        br#"<!DOCTYPE svg [<!ENTITY r "&#60;rect width='5' height='5'/&#62;">]><svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm">&r;</svg>"#.to_vec(),
        br#"<!DOCTYPE svg [<!ENTITY % p "<!ENTITY r '<g/>'>"> %p;]><svg xmlns="http://www.w3.org/2000/svg" width="10mm" height="10mm"/>"#.to_vec(),
    ] {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let err = import_svg(&bytes, &SvgImportOptions::new()).expect_err("markup in an entity");
        assert!(
            matches!(err, ImportError::SvgEntityMarkup),
            "{text}: {err:?}"
        );
        let err = walk(&bytes).expect_err("markup in an entity");
        assert!(matches!(err, ImportError::SvgEntityMarkup), "{text}: {err:?}");
    }
}

/// An entity that is text, as Illustrator declares its namespaces, still
/// imports; so do a DOCTYPE with a comment and a processing instruction
/// in its subset, a comment and CDATA that look like deep markup, and
/// self-closing elements, none of which open a level.
#[test]
fn text_entities_comments_and_cdata_still_import() {
    let illustrator = br#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
	<!ENTITY ns_svg "http://www.w3.org/2000/svg">
	<!-- <g><g><g> a comment in the subset -->
	<?pi <g><g>?>
	<!ENTITY ns_xlink "http://www.w3.org/1999/xlink">
]>
<svg xmlns="&ns_svg;" xmlns:xlink="&ns_xlink;" width="10mm" height="10mm" viewBox="0 0 10 10">
<!-- <g><g><g><g> -->
<style><![CDATA[ <g><g><g> ]]></style>
<g/><g/><rect width="5" height="5"/>
</svg>"#;
    let (import, _) = import_svg(illustrator, &SvgImportOptions::new()).expect("imports");
    assert_eq!(import.definitions.len(), 1);
    walk(illustrator).expect("walks");
}

/// The CRC-32 of `bytes` (ISO 3309), for the gzip member below.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// `bytes` as a gzip member (RFC 1952) of one stored deflate block.
fn gzip(bytes: &[u8]) -> Vec<u8> {
    let len = u16::try_from(bytes.len()).expect("a short file");
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff, 1];
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&(!len).to_le_bytes());
    out.extend_from_slice(bytes);
    out.extend_from_slice(&crc32(bytes).to_le_bytes());
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap().to_le_bytes());
    out
}

/// A compressed SVG (SVGZ) was never imported (the importer read its
/// root as UTF-8 after usvg had inflated and parsed it), so it is now
/// refused by name before anything inflates it, where usvg would inflate
/// it and parse what came out unscanned. A small one, so that what is
/// refused is the compression, not the content; and a deep one in a
/// child process.
#[test]
fn a_compressed_svg_is_refused_before_it_is_inflated() {
    if !in_child("a_compressed_svg_is_refused_before_it_is_inflated") {
        return;
    }
    for bytes in [gzip(&wide(0)), gzip(&nested(10_000))] {
        let err = import_svg(&bytes, &SvgImportOptions::new()).expect_err("compressed");
        assert!(matches!(err, ImportError::SvgCompressed), "{err:?}");
        let err = walk(&bytes).expect_err("compressed");
        assert!(matches!(err, ImportError::SvgCompressed), "{err:?}");
    }
}
