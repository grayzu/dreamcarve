// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A scan of XML text for what would make parsing it costly or
//! unbounded, run before `roxmltree` sees the text: elements nested
//! deeper than a limit, since the parse recurses once a level with no
//! bound of its own and a stack overflow aborts the process; an element
//! with more attributes than a limit, since they are compared pairwise;
//! and any document type rules, since `roxmltree` expands an entity's
//! markup into elements (ten references deep, with no bound on how many
//! references stand at the top level), so a DTD could make a file far
//! deeper or larger than its text. The 3MF reader (`model::threemf`) and
//! SVG import (`svg`, through `usvg`) both run it, each with its own
//! limits.
//!
//! The scan fails closed: it reads no DTD, and refuses what it does not
//! recognise rather than stepping over it, so what it counted is what
//! the parser will see.

/// What [`over_limits`] found; the first found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
    /// Elements nest deeper than allowed.
    Depth,
    /// An element has more attributes than allowed.
    Attributes,
    /// A document type declaration with an internal subset, or an
    /// `<!ENTITY`, `<!ATTLIST`, `<!ELEMENT` or `<!NOTATION` anywhere.
    Declarations,
    /// Markup the scan does not recognise, starting at the `<` at this
    /// byte offset: a comment, CDATA section, processing instruction,
    /// DOCTYPE or tag that never ends, a `<` inside a tag outside a
    /// quoted value, or a `<` that starts none of them.
    Malformed {
        /// The byte offset of the `<`.
        offset: usize,
    },
}

/// The declarations of a DTD, each refused wherever it stands, even in
/// a comment: no file DreamCarve reads needs one.
const DECLARATIONS: [&str; 4] = ["<!ENTITY", "<!ATTLIST", "<!ELEMENT", "<!NOTATION"];

/// Whether `text` has what [`Over`] names: elements nested more than
/// `max_depth` deep, an element of more than `max_attributes`
/// attributes, document type rules, or markup the scan does not read.
///
/// A scan of the bytes, which never recurses. After each `<`, exactly
/// one of: a comment to its `-->`, a CDATA section to its `]]>`, a
/// processing instruction to its `?>`, a DOCTYPE to its first `>`
/// outside a quoted literal (refused at a `[` outside one: an internal
/// subset), an end tag to its `>` (which closes a level), or a start tag
/// whose name starts with a letter, `_`, `:` or a non-ASCII character,
/// to its first `>` outside a quoted value, in which each `=` outside a
/// value is an attribute and a closing `/>` opens no level. Anything
/// else after a `<`, an end that never comes, and a `<` inside a tag
/// outside a value are [`Over::Malformed`]. The depth counts the root
/// and every element that holds others.
pub(crate) fn over_limits(text: &str, max_depth: usize, max_attributes: usize) -> Option<Over> {
    if DECLARATIONS.iter().any(|d| text.contains(d)) {
        return Some(Over::Declarations);
    }
    let bytes = text.as_bytes();
    // The index just past the first `end` at or after `from`.
    let past = |from: usize, end: &[u8]| {
        bytes
            .get(from..)
            .and_then(|rest| rest.windows(end.len()).position(|w| w == end))
            .map(|at| from + at + end.len())
    };
    let mut depth = 0usize;
    let mut i = 0;
    while let Some(open) = bytes
        .get(i..)
        .and_then(|rest| rest.iter().position(|b| *b == b'<'))
    {
        let start = i + open;
        let malformed = Some(Over::Malformed { offset: start });
        let tag = bytes.get(start..).unwrap_or_default();
        let end = if tag.starts_with(b"<!--") {
            past(start + 4, b"-->")
        } else if tag.starts_with(b"<![CDATA[") {
            past(start + 9, b"]]>")
        } else if tag.starts_with(b"<?") {
            past(start + 2, b"?>")
        } else if tag.starts_with(b"<!DOCTYPE") {
            match doctype_end(tag) {
                Doctype::End(length) => Some(start + length),
                Doctype::Subset => return Some(Over::Declarations),
                Doctype::Unterminated => None,
            }
        } else if tag.starts_with(b"</") {
            depth = depth.saturating_sub(1);
            let close = past(start + 2, b">");
            // An end tag holds a name and spaces, never a `<`.
            close.filter(|close| {
                bytes
                    .get(start + 2..*close)
                    .is_some_and(|inside| !inside.contains(&b'<'))
            })
        } else if tag
            .get(1)
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_' || *b == b':' || *b >= 0x80)
        {
            match start_tag(tag, max_attributes) {
                StartTag::End { length, empty } => {
                    if !empty {
                        depth += 1;
                        if depth > max_depth {
                            return Some(Over::Depth);
                        }
                    }
                    Some(start + length)
                }
                StartTag::TooManyAttributes => return Some(Over::Attributes),
                StartTag::Malformed => None,
            }
        } else {
            None
        };
        match end {
            Some(end) => i = end,
            None => return malformed,
        }
    }
    None
}

/// How a DOCTYPE ends, for [`over_limits`].
enum Doctype {
    /// At its `>`, this many bytes from its `<`.
    End(usize),
    /// At a `[` outside a quoted literal: it has an internal subset.
    Subset,
    /// Never.
    Unterminated,
}

/// Where the DOCTYPE at the start of `tag` ends: its first `>` outside a
/// quoted literal, either quote; a `[` outside one first is a subset.
fn doctype_end(tag: &[u8]) -> Doctype {
    let mut quote = None;
    for (offset, &b) in tag.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'[' => return Doctype::Subset,
            None if b == b'>' => return Doctype::End(offset + 1),
            None => {}
        }
    }
    Doctype::Unterminated
}

/// How a start tag ends, for [`over_limits`].
enum StartTag {
    /// At its `>`, this many bytes from its `<`; `empty` when it closes
    /// with `/>`.
    End {
        /// Bytes from the `<` to just past the `>`.
        length: usize,
        /// Whether the tag is self-closing.
        empty: bool,
    },
    /// It has more attributes than allowed.
    TooManyAttributes,
    /// It never ends, or has a `<` outside a quoted value.
    Malformed,
}

/// Reads the start tag at the start of `tag` to its first `>` outside a
/// quoted value, counting each `=` outside a value as an attribute.
fn start_tag(tag: &[u8], max_attributes: usize) -> StartTag {
    let mut quote = None;
    let mut previous = b'<';
    let mut attributes = 0usize;
    for (offset, &b) in tag.iter().enumerate().skip(1) {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'<' => return StartTag::Malformed,
            None if b == b'=' => {
                attributes += 1;
                if attributes > max_attributes {
                    return StartTag::TooManyAttributes;
                }
            }
            None if b == b'>' => {
                return StartTag::End {
                    length: offset + 1,
                    empty: previous == b'/',
                };
            }
            None => {}
        }
        previous = b;
    }
    StartTag::Malformed
}

#[cfg(test)]
mod tests {
    use super::{Over, over_limits};

    /// A property, over 5,000 documents made from a fixed seed: elements
    /// nested at random, with attributes whose values hold `>`, `=` and
    /// the other quote, self-closing elements, and comments, CDATA
    /// sections and processing instructions that hold what looks like
    /// deep markup, anywhere. The scan's depth is the depth the document
    /// was built with, counted as it was written.
    #[test]
    fn the_scan_counts_the_depth_the_document_has() {
        // A linear congruential generator (Knuth's MMIX constants), so
        // the cases are the same on every run and machine.
        let mut state = 0x2026_1202_u64;
        let mut next = move |n: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % n
        };
        let junk = [
            "<!-- <g><g a='>'> -- > -->",
            "<![CDATA[ <g><g>]] > ]]>",
            "<?pi <g><g> ? > ?>",
            "<r/>",
            "<r a=\"x/>\" b='\"'/>",
            "text &amp; more",
        ];
        for case in 0..5_000 {
            let mut text = String::from("<root>");
            let (mut depth, mut deepest) = (1usize, 1usize);
            for _ in 0..next(200) {
                match next(5) {
                    0 | 1 => {
                        text.push_str(if next(2) == 0 {
                            "<g a='x>y' b=\"1=2\">"
                        } else {
                            "<g>"
                        });
                        depth += 1;
                        deepest = deepest.max(depth);
                    }
                    2 if depth > 1 => {
                        text.push_str("</g>");
                        depth -= 1;
                    }
                    _ => {
                        let at = usize::try_from(next(junk.len() as u64)).unwrap_or(0);
                        text.push_str(junk.get(at).copied().unwrap_or_default());
                    }
                }
            }
            text.push_str(&"</g>".repeat(depth - 1));
            text.push_str("</root>");
            assert_eq!(
                over_limits(&text, deepest, 8),
                None,
                "case {case}, {deepest} deep: `{text}`"
            );
            assert_eq!(
                over_limits(&text, deepest - 1, 8),
                Some(Over::Depth),
                "case {case}, {deepest} deep: `{text}`"
            );
        }
    }
}
