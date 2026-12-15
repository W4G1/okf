//! Serialization must not change what a document means when it is read back.
//!
//! Fuzz finding: `---\n---\n---` is an empty frontmatter block followed by the
//! body `---`. Writing only the body turned that line into the opening
//! delimiter of an unterminated block.

use okf_core::Document;

/// The body up to the line-ending normalization that `Document::parse`
/// documents: with frontmatter the body is read as LF text without its final
/// newline, and `serialize` terminates the body with a newline.
fn normalized(body: &str) -> String {
    body.replace("\r\n", "\n")
        .trim_end_matches('\n')
        .to_string()
}

fn assert_round_trip(text: &str) {
    let doc = Document::parse(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
    for (name, out) in [
        ("serialize", doc.serialize()),
        ("serialize_canonical", doc.serialize_canonical()),
    ] {
        let back = Document::parse(&out)
            .unwrap_or_else(|e| panic!("{name} of {text:?} gave {out:?}, which fails: {e}"));
        assert_eq!(
            normalized(&back.body),
            normalized(&doc.body),
            "{name} of {text:?} gave {out:?}"
        );
        assert_eq!(back.frontmatter, doc.frontmatter, "{name} of {text:?}");
    }
}

#[test]
fn empty_frontmatter_with_a_delimiter_body_round_trips() {
    assert_round_trip("---\n---\n---");
    assert_round_trip("---\n---\n---\n");
    assert_round_trip("---\n---\n\n---\nmore text\n");
    assert_round_trip("---\n---\n--- \n");
}

#[test]
fn body_that_starts_with_a_delimiter_keeps_an_empty_block() {
    let doc = Document::parse("---\n---\n---\n").unwrap();
    assert_eq!(doc.body, "---");
    for out in [doc.serialize(), doc.serialize_canonical()] {
        assert!(
            out.starts_with("---\n---\n"),
            "the empty block must be written: {out:?}"
        );
        let back = Document::parse(&out).unwrap_or_else(|e| panic!("{out:?}: {e}"));
        assert_eq!(back.body, doc.body, "{out:?}");
    }
}

#[test]
fn documents_without_frontmatter_are_unchanged() {
    for text in ["# Title\n\nBody.\n", "", "plain\n", "--\n", "----\n"] {
        let doc = Document::parse(text).unwrap();
        assert_eq!(doc.serialize(), text, "{text:?}");
        assert_round_trip(text);
    }
}

#[test]
fn every_short_body_round_trips_with_empty_frontmatter() {
    // Bodies built from the characters that matter for delimiter detection.
    let pieces = ["---", "--", "-", "\n", " ", "a", "\r\n"];
    let mut bodies = vec![String::new()];
    for _ in 0..3 {
        let next: Vec<String> = bodies
            .iter()
            .flat_map(|b| pieces.iter().map(move |p| format!("{b}{p}")))
            .collect();
        bodies.extend(next);
    }
    for body in bodies {
        assert_round_trip(&format!("---\n---\n{body}"));
        assert_round_trip(&format!("---\ntype: Concept\n---\n{body}"));
    }
}

#[test]
fn canonical_serialization_is_idempotent() {
    // Fuzz finding: every `serialize_canonical` pass dropped one trailing blank
    // line of the body, so `okf fmt` changed a file again on each run.
    for text in [
        "---\ntype: X\n---\nbody\n\n\n",
        "---\ntype: X\n---\n\nbody\n\n",
        "---\ntype: X\n---\nbody",
        "---\ntype: X\n---\n",
        "---\ntype: X\n---\n\n",
        "---\r\ntype: X\r\n---\r\n\r\nbody\r\n\r\n",
    ] {
        let once = Document::parse(text).unwrap().serialize_canonical();
        let twice = Document::parse(&once).unwrap().serialize_canonical();
        assert_eq!(twice, once, "not idempotent for {text:?}");
    }
}

#[test]
fn serialize_keeps_trailing_blank_lines_of_the_body() {
    let text = "---\ntype: X\n---\n\nbody\n\n\n";
    let doc = Document::parse(text).unwrap();
    assert_eq!(doc.serialize(), text);
}

#[test]
fn a_body_ending_in_a_lone_carriage_return_keeps_it() {
    // Fuzz finding: appending the terminating `\n` after a lone `\r` made a
    // CRLF line ending, which the next parse removed with the `\r`.
    for text in ["---\ntype: X\n---\n\r", "---\ntype: X\n---\nbody\r"] {
        let doc = Document::parse(text).unwrap();
        for out in [doc.serialize(), doc.serialize_canonical()] {
            let back = Document::parse(&out).unwrap();
            assert_eq!(back.body, doc.body, "{text:?} -> {out:?}");
        }
    }
}

#[test]
fn every_short_body_serializes_idempotently() {
    // Fuzz finding: a lone `\r` before a CRLF (`\r\r\n`) left a `\r\n` in the
    // LF body, which the next parse removed, so the output changed twice.
    let pieces = ["\r", "\n", "\r\n", "-", "---", "a", " "];
    let mut bodies = vec![String::new()];
    for _ in 0..4 {
        let next: Vec<String> = bodies
            .iter()
            .flat_map(|b| pieces.iter().map(move |p| format!("{b}{p}")))
            .collect();
        bodies.extend(next);
    }
    let mut failures = Vec::new();
    for body in &bodies {
        for head in [
            "---\n---\n",
            "---\ntype: X\n---\n",
            "---\r\ntype: X\r\n---\r\n",
        ] {
            let text = format!("{head}{body}");
            let Ok(doc) = Document::parse(&text) else {
                continue;
            };
            for (name, once) in [
                ("serialize", doc.serialize()),
                ("serialize_canonical", doc.serialize_canonical()),
            ] {
                let again = Document::parse(&once).map(|d| {
                    if name == "serialize" {
                        d.serialize()
                    } else {
                        d.serialize_canonical()
                    }
                });
                if again.as_deref() != Ok(once.as_str()) {
                    failures.push(format!("{name} {text:?}: {once:?} then {again:?}"));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures, e.g.:\n{}",
        failures.len(),
        failures
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
