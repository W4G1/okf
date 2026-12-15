//! `rewrite_markdown_links` must leave every line it does not rewrite byte for
//! byte, line endings included.
//!
//! Finding of the opengrep rule `okf-lines-join-roundtrip`: the function split
//! the body with `lines()` and rebuilt it with `join("\n")`. With
//! `LinkRewriteAction::Keep` it reported zero rewrites but still turned CRLF
//! into LF and `\r\r\n` into `\r\n`, so a second call changed the text again.

use okf_core::{LinkRewriteAction, rewrite_markdown_links};

fn keep(body: &str) -> (String, usize) {
    rewrite_markdown_links(body, |_, _| LinkRewriteAction::Keep)
}

#[test]
fn keep_returns_the_body_unchanged() {
    for body in [
        "",
        "See [a](b.md).",
        "See [a](b.md).\n",
        "See [a](b.md).\n\n",
        "x\r\nSee [a](b.md).\r\n",
        "x\r\r\nSee [a](b.md).\n",
        "no links\r\r\n",
        "See [a](b.md).\r",
        "```\r\ncode [a](b.md)\r\n```\r\n",
        "[ref]: b.md\r\nSee [a][ref].\r\n",
    ] {
        assert_eq!(keep(body), (body.to_string(), 0), "{body:?}");
    }
}

#[test]
fn rewrite_keeps_the_line_ending_of_the_rewritten_line() {
    let (out, n) = rewrite_markdown_links("x\r\nSee [a](b.md).\r\ny\n", |_, _| {
        LinkRewriteAction::Rewrite("c.md".to_string())
    });
    assert_eq!(n, 1);
    assert_eq!(out, "x\r\nSee [a](c.md).\r\ny\n");
}

#[test]
fn rewritten_definition_keeps_indent_and_line_ending() {
    let (out, n) = rewrite_markdown_links("See [a][r].\r\n  [r]: b.md\r\n", |_, _| {
        LinkRewriteAction::Rewrite("c.md".to_string())
    });
    assert_eq!(n, 1);
    assert_eq!(out, "See [a][r].\r\n  [r]: c.md\r\n");
}

#[test]
fn unlinked_definition_line_is_removed_with_its_ending() {
    let (out, n) = rewrite_markdown_links("See [a][r].\r\n[r]: b.md\r\nend\r\n", |_, _| {
        LinkRewriteAction::Unlink
    });
    assert_eq!(n, 1);
    assert_eq!(out, "See a.\r\nend\r\n");
}

#[test]
fn keep_is_idempotent_on_mixed_endings() {
    let body = "a\r\r\nb\r\n\r\nc\rd\n[x](y.md)";
    let once = keep(body).0;
    assert_eq!(keep(&once).0, once);
    assert_eq!(once, body);
}
