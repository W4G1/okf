//! YAML 1.2 edge cases found by differential testing against eemeli/yaml 2.9.1
//! (a parser that passes the yaml-test-suite) and by fuzzing the emitter.
//!
//! Every "valid" and "invalid" verdict below was checked with that reference.
//! The parser implements a subset (see the `yaml` module docs); inputs outside
//! the subset must fail with an error, never parse into a different value.

use okf_core::yaml::{Mapping, Value};

fn parse(src: &str) -> Value {
    Value::parse(src).unwrap_or_else(|e| panic!("{src:?} should parse: {e}"))
}

fn rejects(src: &str) {
    assert!(
        Value::parse(src).is_err(),
        "{src:?} is not valid YAML 1.2 and must be rejected, got {:?}",
        Value::parse(src)
    );
}

fn map(entries: &[(&str, Value)]) -> Value {
    let mut m = Mapping::default();
    for (k, v) in entries {
        m.insert(*k, v.clone());
    }
    Value::Mapping(m)
}

fn s(text: &str) -> Value {
    Value::String(text.into())
}

// ---- a quote inside a plain key does not open a quoted scalar ---------------

#[test]
fn plain_block_key_may_contain_a_quote() {
    assert_eq!(parse("e\": 1"), map(&[("e\"", Value::Int(1))]));
    assert_eq!(parse("a'b: 1"), map(&[("a'b", Value::Int(1))]));
}

#[test]
fn plain_flow_key_may_contain_a_quote() {
    assert_eq!(
        parse("x: {e\"}"),
        map(&[("x", map(&[("e\"", Value::Null)]))])
    );
}

#[test]
fn emitted_key_with_a_quote_parses_back() {
    // Fuzz finding: `{e"}` was emitted as `e": null`, which did not re-parse.
    let value = parse("{e\"}");
    let emitted = value.to_yaml_string();
    assert_eq!(parse(&emitted), value, "emitted:\n{emitted}");
}

// ---- a plain scalar cannot start with an indicator ---------------------------

#[test]
fn block_plain_scalar_rejects_indicator_starts() {
    for value in [
        "@", "%", "`a", "%a", ",", "}", "]", "|x", ">a", "-", "?", ":",
    ] {
        rejects(&format!("x: {value}"));
    }
}

#[test]
fn block_plain_scalar_keeps_valid_starts() {
    assert_eq!(parse("x: -1"), map(&[("x", Value::Int(-1))]));
    for value in ["-a", "?a", ":a", "a:b", "a,b", "a#b", "a@b"] {
        assert_eq!(
            parse(&format!("x: {value}")),
            map(&[("x", s(value))]),
            "{value}"
        );
    }
}

#[test]
fn flow_plain_scalar_rejects_indicator_starts() {
    for src in ["{>}", "[%]", "[@a]", "[|]", "[>]", "[#]", "[`a]", "[-]"] {
        rejects(src);
    }
}

#[test]
fn flow_collections_reject_empty_entries() {
    for src in ["[,]", "{,}", "[a,,b]", "{a,,b}"] {
        rejects(src);
    }
}

#[test]
fn flow_collections_keep_valid_forms() {
    assert_eq!(parse("[a,]"), Value::Sequence(vec![s("a")]));
    assert_eq!(parse("{a,}"), map(&[("a", Value::Null)]));
    assert_eq!(parse("[-1]"), Value::Sequence(vec![Value::Int(-1)]));
    assert_eq!(parse("[-a]"), Value::Sequence(vec![s("-a")]));
    assert_eq!(parse("[?a]"), Value::Sequence(vec![s("?a")]));
    assert_eq!(parse("[a#b]"), Value::Sequence(vec![s("a#b")]));
    assert_eq!(
        parse("{a: [b]}"),
        map(&[("a", Value::Sequence(vec![s("b")]))])
    );
}

// ---- explicit keys in flow mappings ------------------------------------------

#[test]
fn flow_mapping_explicit_keys() {
    let mut empty_key = Mapping::default();
    empty_key.insert("", Value::Null);
    // `{?}` and `{:}` both hold one entry whose key is empty (null in YAML;
    // this parser keys mappings by string, so the empty key is "").
    let got = parse("{?}");
    assert_eq!(got.as_mapping().map(Mapping::len), Some(1), "{got:?}");
    assert_eq!(parse("{? a}"), map(&[("a", Value::Null)]));
    assert_eq!(parse("{? a: b}"), map(&[("a", s("b"))]));
}

// ---- subset limits fail loudly instead of changing the value -----------------

#[test]
fn unsupported_flow_sequence_pairs_are_errors_not_strings() {
    // Valid YAML 1.2 (a single-pair mapping inside a flow sequence), outside
    // this parser's subset. Before the fix `[?]` parsed as ["?"].
    for src in ["[?]", "[? a]"] {
        rejects(src);
    }
}

// ---- exhaustive round trip over short indicator-rich strings ----------------

const ALPHABET: &[char] = &[
    'a', '0', ' ', '-', '?', ':', ',', '#', '"', '\'', '{', '}', '[', ']', '!', '&', '*', '|', '>',
    '%', '@', '`', '.', '~', '\\',
];

fn all_strings(max_len: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut layer = vec![String::new()];
    for _ in 0..max_len {
        let next: Vec<String> = layer
            .iter()
            .flat_map(|prefix| {
                ALPHABET.iter().map(move |c| {
                    let mut s = prefix.clone();
                    s.push(*c);
                    s
                })
            })
            .collect();
        out.extend(next.iter().cloned());
        layer = next;
    }
    out
}

#[test]
fn every_short_string_round_trips_as_key_and_as_value() {
    // 1 + 25 + 625 + 15625 strings; each one as a key and as a value.
    let mut failures = Vec::new();
    for text in all_strings(3) {
        let value = map(&[(text.as_str(), s(&text))]);
        let emitted = value.to_yaml_string();
        match Value::parse(&emitted) {
            Ok(back) if back == value => {}
            Ok(back) => failures.push(format!("{text:?}: changed to {back:?}\n{emitted}")),
            Err(e) => failures.push(format!("{text:?}: {e}\n{emitted}")),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} strings fail:\n{}",
        failures.len(),
        all_strings(3).len(),
        failures
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// ---- comments after flow collections and flow indicators in plain scalars ----

#[test]
fn a_comment_after_a_flow_collection_needs_whitespace() {
    rejects("x: []#b");
    rejects("x: {a: b}#c");
    assert_eq!(parse("x: [] #b"), map(&[("x", Value::Sequence(vec![]))]));
    assert_eq!(
        parse("x: [a] # c"),
        map(&[("x", Value::Sequence(vec![s("a")]))])
    );
}

#[test]
fn a_flow_plain_scalar_cannot_contain_a_flow_indicator() {
    for src in ["x: {\\[}", "x: [0[]", "x: [b{]", "x: [a[b]]"] {
        rejects(src);
    }
    // Outside flow collections `[` and `{` are ordinary characters.
    assert_eq!(parse("x: a[b"), map(&[("x", s("a[b"))]));
    assert_eq!(parse("x: a{b}"), map(&[("x", s("a{b}"))]));
}
