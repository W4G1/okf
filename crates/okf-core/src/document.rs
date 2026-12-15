//! The OKF concept document: YAML frontmatter + markdown body.
//!
//! The parse, serialize, and validation behaviour is a faithful port of the
//! reference implementation's `OKFDocument`
//! (`src/reference_agent/bundle/document.py`), so documents round-trip
//! compatibly between the two. Ported to Rust and modified from the original
//! Apache-2.0 Python source; see the NOTICE file.
//!
//! On top of parsing, [`Document`] exposes the body conventions that pair
//! with frontmatter: footnote attribution keyed to `sources[].id` and
//! the `# Computation` block of an Attested Computation.
//!
//! ## Frontmatter syntax
//!
//! The file starts with a line that is exactly `---` and the block ends at
//! the next such line. A UTF-8 byte order mark before the first line is ignored, and CRLF
//! line endings are read the same as LF. The block must parse as a YAML
//! mapping. A file that does not open with `---` has no frontmatter and is all
//! body; such a file is not a concept.

use crate::computation::{AttestedComputation, InlineComputation};
use crate::error::DocumentError;
use crate::footnotes::{self, FootnoteDef, FootnoteRef};
use crate::frontmatter::{
    DocumentLayout, Frontmatter, RECOMMENDED_FRONTMATTER_KEYS, REQUIRED_FRONTMATTER_KEYS,
};
use crate::links::{self, Citation, Link};
use crate::provenance::{self, Attribution};

const FRONTMATTER_DELIM: &str = "---";

/// `true` for a frontmatter delimiter line: exactly `---`, with nothing
/// before it. Trailing whitespace is tolerated, since it is invisible in an
/// editor, but indentation is not: an indented `---` inside a block scalar is
/// content, and taking it for the end of the block would cut the frontmatter
/// short.
pub(crate) fn is_delimiter(line: &str) -> bool {
    line.trim_end() == FRONTMATTER_DELIM
}

/// Removes each run of `\r` that directly precedes a `\n`. Other `\r`
/// characters, such as one at the end of the text, stay.
fn strip_cr_before_lf(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\n' {
            while out.ends_with('\r') {
                out.pop();
            }
        }
        out.push(c);
    }
    out
}

/// The UTF-8 byte order mark some editors write at the start of a file.
const BOM: char = '\u{feff}';

/// A parsed OKF concept document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    /// The YAML frontmatter block (empty if the file had none).
    pub frontmatter: Frontmatter,
    /// Everything after the frontmatter.
    pub body: String,
}

impl Document {
    /// Creates a document from frontmatter and a body.
    pub fn new(frontmatter: Frontmatter, body: impl Into<String>) -> Self {
        Self {
            frontmatter,
            body: body.into(),
        }
    }

    /// Parses a document from raw file text.
    ///
    /// If the file does not begin with a `---` frontmatter delimiter, the
    /// entire text is treated as the body and the frontmatter is empty
    /// (matching the reference parser). An opened-but-unclosed frontmatter
    /// block is an error.
    ///
    /// # Line endings
    ///
    /// Without frontmatter, the body is kept verbatim. With frontmatter,
    /// the body and YAML are read as LF text, as in the reference parser
    /// (a `\r` directly before a line ending is dropped with it),
    /// but the opening delimiter's line ending and the blank separator are
    /// remembered. [`Document::serialize`] restores them on a rewrite;
    /// [`Document::serialize_canonical`] deliberately emits LF.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::UnterminatedFrontmatter`] if the opening `---`
    /// has no matching close, [`DocumentError::InvalidYaml`] if the frontmatter
    /// is not valid YAML, and [`DocumentError::FrontmatterNotMapping`] if it
    /// parses to a scalar or sequence rather than a mapping.
    pub fn parse(text: &str) -> Result<Self, DocumentError> {
        // Drop a byte order mark so that the opening `---` is found.
        let text = text.strip_prefix(BOM).unwrap_or(text);
        let lines: Vec<&str> = text.lines().collect();
        if lines.is_empty() || !is_delimiter(lines[0]) {
            return Ok(Self {
                frontmatter: Frontmatter::new(),
                body: text.to_string(),
            });
        }

        let mut end_idx = None;
        for (i, line) in lines.iter().enumerate().skip(1) {
            if is_delimiter(line) {
                end_idx = Some(i);
                break;
            }
        }
        let end_idx = end_idx.ok_or(DocumentError::UnterminatedFrontmatter)?;

        // Every YAML line, including the last, ended before the closing
        // delimiter. Keep that newline: `|+` scalars count trailing blanks.
        let fm_text = lines[1..end_idx]
            .iter()
            .fold(String::new(), |mut out, line| {
                out.push_str(line);
                out.push('\n');
                out
            });
        let mut frontmatter = Frontmatter::parse(&fm_text)?;

        // `lines()` splits at `\n` and `\r\n`, so a lone `\r` before a CRLF
        // (`\r\r\n`) leaves a line ending in `\r`, and joining with `\n`
        // makes a new `\r\n`. The body is LF text: drop every `\r` that ends
        // up before a `\n`, or the next parse would change the body again.
        let joined = strip_cr_before_lf(&lines[end_idx + 1..].join("\n"));
        // The blank separator is the leading newline removed here, or a single
        // empty line that the join above reduced to nothing.
        let blank_separator = joined.starts_with('\n') || lines.get(end_idx + 1) == Some(&"");
        let body = joined
            .strip_prefix('\n')
            .map(str::to_string)
            .unwrap_or(joined);

        frontmatter.document_layout = Some(DocumentLayout {
            blank_separator,
            crlf: text
                .split_once('\n')
                .is_some_and(|(first, _)| first.ends_with('\r')),
            blank_tail: text.ends_with('\n') && body.ends_with('\n'),
        });

        Ok(Self { frontmatter, body })
    }

    /// `true` when `text` opens a frontmatter block: its first line, after an
    /// optional byte order mark, is `---`.
    ///
    /// This tells a file with an empty block (`---` / `---`) apart from a file
    /// with no block at all, which [`Document::parse`] reads the same way.
    #[must_use]
    pub fn has_frontmatter_block(text: &str) -> bool {
        text.strip_prefix(BOM)
            .unwrap_or(text)
            .lines()
            .next()
            .is_some_and(is_delimiter)
    }

    /// Serializes the document back to text: frontmatter delimited by `---`,
    /// then the body (terminated by a newline, unless it ends with a lone
    /// carriage return, which a newline would turn into a CRLF line ending).
    /// Blank lines at the end of a parsed body are kept. Parsed documents keep
    /// their blank separator and LF or CRLF line endings; new documents use a
    /// blank separator and LF. An empty body does not gain a separator, but
    /// keeps one that was present when parsed. If the frontmatter is empty,
    /// only the body is emitted, unless the body starts with a `---` line:
    /// then an empty block is written in front of it, so the next read does
    /// not take that line for an opening delimiter.
    ///
    /// Frontmatter entries whose value has not changed since the document was
    /// parsed are written back exactly as they were, so a rewrite touches only
    /// what it changed: quoting, flow or block style, and comments of the
    /// other entries survive. See [`Frontmatter::to_yaml_preserving`]. For the
    /// normalized form that `okf fmt` writes, use
    /// [`Document::serialize_canonical`].
    #[must_use]
    pub fn serialize(&self) -> String {
        self.serialize_with(&self.frontmatter.to_yaml_preserving(), false)
    }

    /// Serializes the document with its frontmatter re-emitted in the
    /// canonical block style, whatever it looked like when it was parsed.
    ///
    /// This is a deliberate reformat. Tools that edit a document should prefer
    /// [`Document::serialize`], which leaves untouched values as written.
    #[must_use]
    pub fn serialize_canonical(&self) -> String {
        self.serialize_with(&self.frontmatter.to_yaml_canonical(), true)
    }

    fn serialize_with(&self, frontmatter_yaml: &str, canonical: bool) -> String {
        let layout = self.frontmatter.document_layout;
        // `parse` drops the body's final newline. Add it back: always when the
        // body does not end with one, and also when the parsed body ended in a
        // blank line, so blank lines at the end survive every rewrite.
        let blank_tail = layout.is_some_and(|layout| layout.blank_tail);
        // A lone `\r` at the end stays last: a `\n` after it would form a CRLF
        // line ending, and the next parse would drop the `\r` with it.
        let body = if self.body.is_empty()
            || self.body.ends_with('\r')
            || (self.body.ends_with('\n') && !blank_tail)
        {
            self.body.clone()
        } else {
            format!("{}\n", self.body)
        };
        let text = if self.frontmatter.is_empty() && !Self::has_frontmatter_block(&body) {
            body
        } else if self.frontmatter.is_empty() {
            // The body itself starts with a `---` line. Written alone, that
            // line would open a frontmatter block on the next read, so keep an
            // empty block in front of it.
            let has_separator = if canonical {
                true
            } else {
                layout.is_some_and(|layout| layout.blank_separator)
            };
            let separator = if has_separator { "\n" } else { "" };
            format!("{FRONTMATTER_DELIM}\n{FRONTMATTER_DELIM}\n{separator}{body}")
        } else {
            let has_separator = if canonical {
                !body.is_empty()
            } else {
                layout.map_or(!body.is_empty(), |layout| layout.blank_separator)
            };
            let separator = if has_separator { "\n" } else { "" };
            // Do not trim the YAML: trailing blank lines can belong to a `|+`
            // scalar. Both YAML serializers already terminate their output.
            format!("{FRONTMATTER_DELIM}\n{frontmatter_yaml}{FRONTMATTER_DELIM}\n{separator}{body}")
        };
        if !canonical && layout.is_some_and(|layout| layout.crlf) {
            text.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            text
        }
    }

    /// `true` when the document is a concept: its frontmatter carries a
    /// non-empty `type`.
    ///
    /// A markdown file without frontmatter, or without `type`, is not a
    /// concept. Consumers skip it, and it does not affect conformance, which
    /// is what lets a bundle hold a `README.md` or a `SKILL.md`. The reserved
    /// names `index.md` and `log.md` are never concepts whatever they contain,
    /// which only the file's name can tell.
    #[must_use]
    pub fn is_concept(&self) -> bool {
        self.validate().is_ok()
    }

    /// Validates the document as a concept: the frontmatter must carry a
    /// non-empty `type`, and nothing else is required.
    ///
    /// That single check is the whole of document-level validation, and it
    /// matches the reference implementation's `OKFDocument.validate`. Every
    /// other field the spec describes is optional, so a concept carrying only
    /// `type` passes here; see [`Document::missing_recommended`] for the
    /// producer-side checklist and
    /// `validate_bundle` (in the okf-validator crate) for the full diagnostics.
    ///
    /// # Errors
    ///
    /// Returns [`DocumentError::MissingKeys`] listing every required key that
    /// is absent, empty, or has the wrong shape.
    pub fn validate(&self) -> Result<(), DocumentError> {
        let missing: Vec<String> = REQUIRED_FRONTMATTER_KEYS
            .iter()
            .filter(|&&key| {
                let Some(value) = self.frontmatter.get(key) else {
                    return true;
                };
                value.is_empty_value() || (key == "type" && value.as_display_str().is_none())
            })
            .map(|key| (*key).to_string())
            .collect();

        if missing.is_empty() {
            Ok(())
        } else {
            Err(DocumentError::MissingKeys(missing))
        }
    }

    /// The [recommended](RECOMMENDED_FRONTMATTER_KEYS) frontmatter keys this
    /// document leaves unset, plus `runtime` when the concept is an Attested
    /// Computation, which the spec requires it to carry.
    ///
    /// None of these is a conformance failure, so [`Document::validate`]
    /// ignores them: the spec forbids rejecting a concept for a missing optional
    /// field. This is the checklist a *producer* wants before publishing, and
    /// it is what `validate_bundle` (in the okf-validator crate) reports as
    /// warnings. An empty result means the document is fully filled in.
    ///
    /// `generated` counts as set when a legacy v0.1 `timestamp` stands in for
    /// it, since consumers may read one for the other.
    #[must_use]
    pub fn missing_recommended(&self) -> Vec<&'static str> {
        let mut missing: Vec<&'static str> = RECOMMENDED_FRONTMATTER_KEYS
            .iter()
            .copied()
            .filter(|key| match *key {
                "generated" => !self.has("generated") && !self.has("timestamp"),
                other => !self.has(other),
            })
            .collect();

        if self.frontmatter.is_attested_computation() && !self.has("runtime") {
            missing.push("runtime");
        }

        missing
    }

    /// Whether a frontmatter key is present and carries a non-empty value.
    fn has(&self, key: &str) -> bool {
        self.frontmatter
            .get(key)
            .is_some_and(|value| !value.is_empty_value())
    }

    /// Extracts all markdown links found in the body.
    #[must_use]
    pub fn links(&self) -> Vec<Link> {
        links::extract_links(&self.body)
    }

    /// The non-blank lines under a top-level `# heading` in the body, up to the
    /// next top-level heading.
    ///
    /// The spec gives `# Schema`, `# Examples`, and `# Computation` conventional
    /// meaning without attaching required behaviour, so this is the primitive a
    /// consumer needs to read any of them. A port of the reference's
    /// `_section_content_lines`, including its details: `heading` is matched in
    /// full (pass `"# Schema"`), only `# ` counts as a heading so `##`
    /// subheadings stay inside the section, and each line keeps its original
    /// indentation.
    ///
    /// Returns an empty vector when no such section exists. A repeated heading
    /// contributes its lines to the same result.
    #[must_use]
    pub fn section(&self, heading: &str) -> Vec<&str> {
        let mut in_section = false;
        let mut lines = Vec::new();
        for line in self.body.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("# ") {
                in_section = trimmed == heading;
                continue;
            }
            if in_section && !trimmed.is_empty() {
                lines.push(line);
            }
        }
        lines
    }

    /// Extracts the body's `[^label]` attribution markers.
    #[must_use]
    pub fn footnote_refs(&self) -> Vec<FootnoteRef> {
        footnotes::extract_refs(&self.body)
    }

    /// Extracts the body's `[^label]: text` footnote definitions.
    #[must_use]
    pub fn footnote_definitions(&self) -> Vec<FootnoteDef> {
        footnotes::extract_definitions(&self.body)
    }

    /// Joins the body's footnotes to the `sources` entries they name, giving
    /// per-claim attribution.
    ///
    /// Labels that match no source are still returned, with
    /// [`Attribution::source`] set to `None`.
    #[must_use]
    pub fn attributions(&self) -> Vec<Attribution> {
        provenance::attributions(&self.frontmatter.sources(), &self.body)
    }

    /// The `# Computation` code block from the body, if there is one.
    #[must_use]
    pub fn inline_computation(&self) -> Option<InlineComputation> {
        crate::computation::extract_inline_computation(&self.body)
    }

    /// The Attested Computation contract: the computation frontmatter
    /// resolved against the body's `# Computation` block.
    ///
    /// Returns `None` unless `type` is `Attested Computation`; call
    /// [`AttestedComputation::from_parts`] directly to read the same keys off a
    /// concept of another type.
    #[must_use]
    pub fn attested_computation(&self) -> Option<AttestedComputation> {
        self.frontmatter
            .is_attested_computation()
            .then(|| AttestedComputation::from_parts(&self.frontmatter, &self.body))
    }

    /// Extracts numbered entries from a legacy v0.1 `# Citations` section.
    ///
    /// v0.2 supersedes this with `sources` and footnote attribution;
    /// [`Document::attributions`] is the v0.2 equivalent. Consumers MAY keep
    /// reading `# Citations` for v0.1 documents.
    #[must_use]
    pub fn citations(&self) -> Vec<Citation> {
        links::extract_citations(&self.body)
    }

    /// `true` when the body carries a legacy `# Citations` section, which a
    /// v0.2 producer should have migrated to `sources`.
    #[must_use]
    pub fn has_legacy_citations(&self) -> bool {
        !self.citations().is_empty()
    }
}

impl std::fmt::Display for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.serialize())
    }
}

impl std::str::FromStr for Document {
    type Err = DocumentError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}
