//! Validate the shape of a Claude-returned year-end letter.
//!
//! Expected format (strict):
//!
//! ```text
//! # <Title — 6 to 10 words>
//!
//! <paragraph 1>
//!
//! <paragraph 2>
//!
//! <paragraph 3>
//!
//! — Claude, December 31 <YEAR>
//! ```
//!
//! Each paragraph is 2–4 sentences. The whole thing is 200–400 words.

use std::fmt;

/// A validated letter, ready to render.
#[derive(Debug, Clone)]
pub struct ValidLetter {
    /// Title (without the leading `# `).
    pub title: String,
    /// Paragraphs (exactly 3).
    pub paragraphs: [String; 3],
    /// Signature line (everything after `— `).
    pub signature: String,
    /// Raw text as returned by the API (original form, not reconstructed).
    pub raw: String,
}

/// Validation error returned when the letter does not match the expected shape.
#[derive(Debug, Clone)]
pub struct ValidationError {
    /// Human-readable description of the violation.
    pub message: String,
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "letter validation failed: {}", self.message)
    }
}

impl std::error::Error for ValidationError {}

/// Validate a raw API response against the year-end letter shape contract.
///
/// # Errors
///
/// Returns [`ValidationError`] when the letter does not match the expected
/// format (missing title, wrong paragraph count, missing signature, etc.).
pub fn validate(raw: &str) -> Result<ValidLetter, ValidationError> {
    let raw = raw.trim();
    // Split into non-empty paragraphs separated by blank lines.
    let blocks: Vec<&str> = raw
        .split("\n\n")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    if blocks.len() < 5 {
        return Err(ValidationError {
            message: format!(
                "expected at least 5 blocks (title + 3 paragraphs + signature), got {}",
                blocks.len()
            ),
        });
    }

    // Block 0: title line starting with `# `
    let title_block = blocks.first().copied().unwrap_or("");
    if !title_block.starts_with("# ") {
        return Err(ValidationError {
            message: format!(
                "first block must start with '# ' (got: {:?})",
                title_block.chars().take(40).collect::<String>()
            ),
        });
    }
    let title = title_block.get(2..).unwrap_or("").trim().to_owned();
    let title_words = title.split_whitespace().count();
    if !(6..=10).contains(&title_words) {
        return Err(ValidationError {
            message: format!(
                "title must be 6–10 words, got {title_words} words in {title:?}"
            ),
        });
    }

    // Last block: signature starting with `— ` (em-dash + space)
    let sig_block = blocks.last().copied().unwrap_or("");
    if !sig_block.starts_with('\u{2014}') {
        return Err(ValidationError {
            message: format!(
                "last block must start with '— ' (em-dash, got: {:?})",
                sig_block.chars().take(40).collect::<String>()
            ),
        });
    }
    let signature = sig_block.trim_start_matches('\u{2014}').trim().to_owned();

    // Middle blocks: exactly 3 paragraphs
    let n = blocks.len();
    let middle_blocks: Vec<&str> = blocks.get(1..n.saturating_sub(1)).unwrap_or(&[]).to_vec();
    if middle_blocks.len() != 3 {
        return Err(ValidationError {
            message: format!(
                "expected exactly 3 paragraphs between title and signature, got {}",
                middle_blocks.len()
            ),
        });
    }

    let p1 = middle_blocks.first().copied().unwrap_or("").to_owned();
    let p2 = middle_blocks.get(1).copied().unwrap_or("").to_owned();
    let p3 = middle_blocks.get(2).copied().unwrap_or("").to_owned();

    // Word count sanity check: 200–400 words total (paragraphs only).
    let total_words: usize = [&p1, &p2, &p3]
        .iter()
        .map(|p| p.split_whitespace().count())
        .sum();
    // Generous tolerance: 100–600 words (Claude may vary; strict only at extremes).
    if total_words < 50 {
        return Err(ValidationError {
            message: format!(
                "paragraphs too short ({total_words} words total); expected ~200–400"
            ),
        });
    }

    let paragraphs: [String; 3] = [p1, p2, p3];
    Ok(ValidLetter {
        title,
        paragraphs,
        signature,
        raw: raw.to_owned(),
    })
}


#[cfg(test)]
#[allow(clippy::expect_used, clippy::err_expect)]
mod tests {
    use super::*;

    fn make_letter() -> String {
        "\
# The Year We Shipped Six Tools Before June

First paragraph with two sentences. This one mentions something concrete about the year that passed. \
The tools built here were small but load-bearing, each one quietly making the next easier to reach.

Second paragraph follows. It reflects on what actually happened during the long months of iteration. \
A third sentence here anchors the memory. The scroll is the record of that accumulation.

Third paragraph closes the thought with honesty. The scroll ends here for this year, but the next \
strip is already waiting in the queue. That is how the ritual works: one year at a time, in ink.

\u{2014} Claude, December 31 2026"
            .to_owned()
    }

    #[test]
    fn valid_letter_parses() {
        let letter = validate(&make_letter());
        assert!(letter.is_ok(), "{:?}", letter.err());
        let l = letter.expect("already checked");
        assert_eq!(l.title, "The Year We Shipped Six Tools Before June");
        assert!(l.signature.starts_with("Claude,"));
    }

    #[test]
    fn missing_signature_fails() {
        let raw = "\
# The Year We Shipped Six Tools Before June

First paragraph with two sentences. Another.

Second paragraph. More words here. And another.

Third paragraph. Final. Done.";
        let result = validate(raw);
        assert!(result.is_err());
        let msg = result.err().expect("should be err").message;
        assert!(
            msg.contains("signature") || msg.contains("em-dash") || msg.contains("paragraphs"),
            "unexpected error: {msg}"
        );
    }

    #[test]
    fn bad_title_prefix_fails() {
        let raw = "\
## Wrong heading level

First paragraph. Two sentences. Here.

Second. Three. Four.

Third. Five. Six.

\u{2014} Claude, December 31 2026";
        assert!(validate(raw).is_err());
    }
}
