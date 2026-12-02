// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A scan of XML text for what would make parsing it costly, run before
//! `roxmltree` sees the text: elements nested deeper than a limit, since
//! the parse recurses once a level with no bound of its own and a stack
//! overflow aborts the process, and an element with more attributes than
//! a limit, since they are compared pairwise. The 3MF reader
//! (`model::threemf`) and SVG import (`svg`, through `usvg`) both run it,
//! each with its own limits.

/// A limit [`over_limits`] found the text over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
    /// Elements nest deeper than allowed.
    Depth,
    /// An element has more attributes than allowed.
    Attributes,
}

/// Whether elements nest more than `max_depth` deep anywhere in `text`,
/// or one has more than `max_attributes` attributes; the first found.
///
/// A scan of the tags alone, which never recurses: comments, CDATA
/// sections and processing instructions are stepped over whole, a quoted
/// attribute value may hold `>` or `=`, a tag ending `/>` opens nothing,
/// an end tag closes one level, and an attribute is an `=` outside a
/// value. Where the text is not well-formed the counts may be off, and
/// the parser then refuses the text at that place, before it goes any
/// deeper.
pub(crate) fn over_limits(text: &str, max_depth: usize, max_attributes: usize) -> Option<Over> {
    let bytes = text.as_bytes();
    // The index just past the first `end` at or after `from`, or the
    // length when there is none.
    let past = |from: usize, end: &[u8]| {
        bytes
            .get(from..)
            .and_then(|rest| rest.windows(end.len()).position(|w| w == end))
            .map_or(bytes.len(), |at| from + at + end.len())
    };
    let mut depth = 0usize;
    let mut i = 0;
    while let Some(open) = bytes
        .get(i..)
        .and_then(|rest| rest.iter().position(|b| *b == b'<'))
    {
        let start = i + open;
        let tag = bytes.get(start..).unwrap_or_default();
        i = if tag.starts_with(b"<!--") {
            past(start + 4, b"-->")
        } else if tag.starts_with(b"<![CDATA[") {
            past(start + 9, b"]]>")
        } else if tag.starts_with(b"<?") {
            past(start + 2, b"?>")
        } else if tag.starts_with(b"<!") {
            past(start + 2, b">")
        } else if tag.starts_with(b"</") {
            depth = depth.saturating_sub(1);
            past(start + 2, b">")
        } else {
            // A start tag: to its `>`, outside any quoted value.
            let mut quote = None;
            let mut previous = b'<';
            let mut end = bytes.len();
            let mut empty = false;
            let mut attributes = 0usize;
            for (offset, &b) in tag.iter().enumerate().skip(1) {
                match quote {
                    Some(q) if b == q => quote = None,
                    Some(_) => {}
                    None if b == b'"' || b == b'\'' => quote = Some(b),
                    None if b == b'=' => {
                        attributes += 1;
                        if attributes > max_attributes {
                            return Some(Over::Attributes);
                        }
                    }
                    None if b == b'>' => {
                        empty = previous == b'/';
                        end = start + offset + 1;
                        break;
                    }
                    None => {}
                }
                previous = b;
            }
            if !empty {
                depth += 1;
                if depth > max_depth {
                    return Some(Over::Depth);
                }
            }
            end
        };
    }
    None
}

/// Whether a document type declaration in `text` declares an entity whose
/// quoted value holds markup: a `<`, or a character reference (`&#`),
/// which XML expands when the entity is declared and so could be one.
/// `roxmltree` parses such an entity's value as content where it is
/// referenced, up to ten references deep, so an entity can make a file
/// far deeper than its text; [`over_limits`] sees only the text.
///
/// Every `<!ENTITY` in the text is looked at, general and parameter
/// entities alike, wherever it stands; one in a comment can only make
/// the answer `true`. A value with no closing quote is `true`: what
/// cannot be read is not trusted. An external entity (`SYSTEM` or
/// `PUBLIC`, no quoted value) is not looked into: `roxmltree` does not
/// load one.
pub(crate) fn entity_holds_markup(text: &str) -> bool {
    const DECLARATION: &str = "<!ENTITY";
    let mut rest = text;
    while let Some(at) = rest.find(DECLARATION) {
        rest = rest.get(at + DECLARATION.len()..).unwrap_or_default();
        // `%`, the name, and the spaces round them, up to the value.
        let after_name = rest
            .trim_start()
            .trim_start_matches('%')
            .trim_start()
            .trim_start_matches(|c: char| !c.is_whitespace() && c != '"' && c != '\'' && c != '>')
            .trim_start();
        let Some(quote) = after_name
            .chars()
            .next()
            .filter(|c| *c == '"' || *c == '\'')
        else {
            continue;
        };
        let value = after_name.get(1..).unwrap_or_default();
        let Some(end) = value.find(quote) else {
            return true;
        };
        let value = value.get(..end).unwrap_or_default();
        if value.contains('<') || value.contains("&#") {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::entity_holds_markup;

    /// Markup or a character reference in a quoted value, of a general or
    /// a parameter entity, in either quote, is found; a value of text, an
    /// external entity and no DTD are not; an unclosed value is.
    #[test]
    fn an_entity_value_with_markup_is_found() {
        for (text, holds) in [
            ("<svg/>", false),
            (r#"<!DOCTYPE s [<!ENTITY a "http://x">]>"#, false),
            (r#"<!DOCTYPE s [<!ENTITY a SYSTEM "a.xml">]>"#, false),
            (r#"<!DOCTYPE s [<!ENTITY a "<g/>">]>"#, true),
            ("<!DOCTYPE s [<!ENTITY a '<g/>'>]>", true),
            (r#"<!DOCTYPE s [<!ENTITY  %  p "<!ENTITY a 'b'>">]>"#, true),
            (r#"<!DOCTYPE s [<!ENTITY a "&#60;g/&#62;">]>"#, true),
            (
                r#"<!DOCTYPE s [<!ENTITY a "x"><!ENTITY b "&a;<g>">]>"#,
                true,
            ),
            (r#"<!DOCTYPE s [<!ENTITY a "never closed>]><svg/>"#, true),
        ] {
            assert_eq!(entity_holds_markup(text), holds, "`{text}`");
        }
    }
}
