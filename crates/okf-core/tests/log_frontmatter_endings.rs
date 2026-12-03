//! Stripping the frontmatter block of a `log.md` must change nothing else.
//!
//! Finding of the opengrep rule `okf-lines-join-roundtrip`: the fix split the
//! raw log with `lines()` and rebuilt it with `join("\n")`, so a CRLF log came
//! back as LF and `\r\r\n` as `\r\n`, while the same log without a frontmatter
//! block kept its CRLF endings.

use okf_core::{FixOptions, RemediationKind, remediate_log};

fn fix(text: &str) -> (String, Vec<RemediationKind>) {
    let (out, remediations) = remediate_log(text, &FixOptions::default());
    (out, remediations.into_iter().map(|r| r.kind).collect())
}

#[test]
fn crlf_log_keeps_crlf_after_the_block_is_removed() {
    let text =
        "---\r\nokf_version: \"0.3\"\r\n---\r\n\r\n# Log\r\n\r\n## 2026-01-01\r\n\r\n- a\r\n";
    let (out, kinds) = fix(text);
    assert_eq!(kinds, [RemediationKind::StrippedLogFrontmatter]);
    assert_eq!(out, "# Log\r\n\r\n## 2026-01-01\r\n\r\n- a\r\n");
}

#[test]
fn lone_cr_before_crlf_is_kept() {
    let text = "---\nx: 1\n---\n# Log\r\r\n\n## 2026-01-01\n\n- a\r\r\n";
    let (out, _) = fix(text);
    assert_eq!(out, "# Log\r\r\n\n## 2026-01-01\n\n- a\r\r\n");
}

#[test]
fn stripping_matches_the_log_without_a_block() {
    let log = "# Log\r\n\r\n## 2026-01-01\r\n\r\n- a\r\n";
    let with_block = format!("---\r\nokf_version: \"0.3\"\r\n---\r\n{log}");
    assert_eq!(fix(&with_block).0, fix(log).0);
}

#[test]
fn lf_log_and_missing_final_newline_are_unchanged() {
    let text = "---\nokf_version: \"0.3\"\n---\n\n# Log\n\n## 2026-01-01\n\n- a";
    assert_eq!(fix(text).0, "# Log\n\n## 2026-01-01\n\n- a\n");
}
