//! A second `remediate_document` pass must not change what the first wrote.
//!
//! The body fixers split with `lines()` and join with `"\n"`, so their output
//! is LF text. The opengrep rule `okf-lines-join-roundtrip` flags that pattern;
//! the fixers are annotated as safe on the strength of this test. It runs
//! every body of three lines built from common Markdown, code and citation
//! lines with LF, CRLF and `\r\r\n` endings, with and without frontmatter.

use okf_core::{Document, FixOptions, remediate_document};

fn pass(text: &str) -> Option<String> {
    let doc = Document::parse(text).ok()?;
    let (fixed, _) = remediate_document(&doc, Some("c"), &FixOptions::default());
    Some(fixed.serialize())
}

#[test]
fn second_pass_changes_nothing() {
    let pieces = [
        "",
        "text",
        "text  ",
        "    indented code",
        "```",
        "```python",
        "Sources: [1]",
        "[1]: https://example.org",
        "# H",
        "[a](b.md)",
        "x\r",
    ];
    let units: Vec<String> = pieces
        .iter()
        .flat_map(|p| ["\n", "\r\n", "\r\r\n"].map(|e| format!("{p}{e}")))
        .collect();
    let mut checked = 0usize;
    for prefix in ["", "---\ntype: concept\nruntime: python\n---\n"] {
        for a in &units {
            for b in &units {
                for c in &units {
                    for tail in ["", "end"] {
                        let text = format!("{prefix}{a}{b}{c}{tail}");
                        let Some(first) = pass(&text) else { continue };
                        let second = pass(&first).expect("fixed output parses");
                        assert_eq!(second, first, "input {text:?}");
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 100_000, "only {checked} inputs parsed");
}
