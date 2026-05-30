//! Render a validated year-end letter to ESC/POS bytes for 58mm thermal printing.
//!
//! Wraps long lines to 32 characters (the standard 58mm character width at
//! normal font), emits ESC/POS init and partial-cut footer — matching the
//! contract established by `daily-receipt` (AC4).

use crate::validate::ValidLetter;

// ESC/POS byte constants matching daily-receipt/src/lib.rs.
const ESC_INIT: [u8; 2] = [0x1B, 0x40];
const FEED_AND_CUT: [u8; 4] = [0x1D, 0x56, 0x42, 0x00];
const LF: u8 = 0x0A;
const ESC_ALIGN_LEFT: [u8; 3] = [0x1B, 0x61, 0x00];
const ESC_ALIGN_CENTER: [u8; 3] = [0x1B, 0x61, 0x01];
const ESC_BOLD_ON: [u8; 3] = [0x1B, 0x45, 0x01];
const ESC_BOLD_OFF: [u8; 3] = [0x1B, 0x45, 0x00];

/// Characters per line at normal font on 58mm printer.
const LINE_WIDTH: usize = 32;

/// Render the letter to ESC/POS bytes.
///
/// Output always begins with `ESC @` and ends with `GS V B 0`.
#[must_use]
pub fn render(letter: &ValidLetter) -> Vec<u8> {
    let mut out = Vec::with_capacity(1024);
    out.extend_from_slice(&ESC_INIT);
    out.extend_from_slice(&ESC_ALIGN_LEFT);

    // Title — bold + centered.
    out.extend_from_slice(&ESC_ALIGN_CENTER);
    out.extend_from_slice(&ESC_BOLD_ON);
    for line in word_wrap(&letter.title, LINE_WIDTH) {
        out.extend_from_slice(line.as_bytes());
        out.push(LF);
    }
    out.extend_from_slice(&ESC_BOLD_OFF);
    out.push(LF); // blank line after title

    // Paragraphs — left-aligned, separated by blank lines.
    out.extend_from_slice(&ESC_ALIGN_LEFT);
    for para in &letter.paragraphs {
        for line in word_wrap(para, LINE_WIDTH) {
            out.extend_from_slice(line.as_bytes());
            out.push(LF);
        }
        out.push(LF); // blank line between paragraphs
    }

    // Signature — right-aligned via padding.
    let sig = format!("\u{2014} {}", letter.signature);
    out.extend_from_slice(&ESC_ALIGN_CENTER);
    for line in word_wrap(&sig, LINE_WIDTH) {
        out.extend_from_slice(line.as_bytes());
        out.push(LF);
    }

    out.extend_from_slice(&FEED_AND_CUT);
    out
}

/// Wrap text to at most `width` characters per line, breaking on word
/// boundaries. Never breaks inside a word.
fn word_wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for input_line in text.lines() {
        let mut current = String::new();
        for word in input_line.split_whitespace() {
            if !current.is_empty() {
                if current.len() + 1 + word.len() <= width {
                    current.push(' ');
                } else {
                    lines.push(current.clone());
                    current.clear();
                }
            }
            current.push_str(word);
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::validate::ValidLetter;

    fn make_letter() -> ValidLetter {
        ValidLetter {
            title: "The Year We Shipped Six Tools Before June".to_owned(),
            paragraphs: [
                "First paragraph. Second sentence here.".to_owned(),
                "Second paragraph. Another sentence.".to_owned(),
                "Third paragraph. Final sentence.".to_owned(),
            ],
            signature: "Claude, December 31 2026".to_owned(),
            raw: String::new(),
        }
    }

    #[test]
    fn escpos_starts_with_init() {
        let bytes = render(&make_letter());
        assert_eq!(&bytes[..2], &[0x1B, 0x40], "must start with ESC @");
    }

    #[test]
    fn escpos_ends_with_cut() {
        let bytes = render(&make_letter());
        let tail = &bytes[bytes.len() - 4..];
        assert_eq!(tail, &[0x1D, 0x56, 0x42, 0x00], "must end with GS V B 0");
    }

    #[test]
    fn word_wrap_basic() {
        let lines = word_wrap("hello world this is a test", 10);
        for line in &lines {
            assert!(
                line.len() <= 10,
                "line too long ({} chars): {line:?}",
                line.len()
            );
        }
    }

    #[test]
    fn word_wrap_short_word_not_broken() {
        let lines = word_wrap("superlongwordthatexceedswidth", 10);
        // Should still appear in output, just as its own line.
        assert!(!lines.is_empty());
        let joined = lines.join(" ");
        assert!(joined.contains("superlongwordthatexceedswidth"));
    }
}
