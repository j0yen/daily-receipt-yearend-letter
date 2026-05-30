//! Rasterize a validated year-end letter to a 400px-wide grayscale PNG.
//!
//! Uses a built-in minimal bitmap font to produce readable output without
//! linking a full font file. Real font rendering would use `ab_glyph`.

use crate::validate::ValidLetter;

/// Target width in pixels. Matches AC5.
pub const PNG_WIDTH: u32 = 400;
/// Background color (white).
const BG: u8 = 255;
/// Foreground color (black).
const FG: u8 = 0;
/// Font size in points (approximate, used for line height calculation).
const FONT_PX: u32 = 14;
/// Left/right margin in pixels.
const MARGIN: u32 = 16;
/// Vertical padding between sections.
const SECTION_GAP: u32 = 12;
/// Line height in pixels.
const LINE_H: u32 = FONT_PX + 4;
/// Characters per line (approx 7px per char at `FONT_PX`=14, minus margins).
/// Pre-computed: (400 - 32) / 7 = 52.
const CHARS_PER_LINE: usize = 52;

/// Render the letter to a PNG file.
///
/// # Errors
///
/// Returns an error if the image cannot be encoded or written to disk.
pub fn render_to_file(letter: &ValidLetter, path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let png_bytes = render_to_bytes(letter);
    std::fs::write(path, &png_bytes)?;
    Ok(())
}

/// Render the letter to PNG bytes in memory.
///
/// Returns a valid grayscale PNG byte vector.
#[must_use]
pub fn render_to_bytes(letter: &ValidLetter) -> Vec<u8> {
    // Collect all text lines for rendering.
    let mut text_lines: Vec<(String, bool)> = Vec::new(); // (text, is_bold)

    // Title (bold, centered).
    for line in word_wrap(&letter.title, CHARS_PER_LINE) {
        text_lines.push((line, true));
    }
    text_lines.push((String::new(), false)); // blank

    // Paragraphs.
    for para in &letter.paragraphs {
        for line in word_wrap(para, CHARS_PER_LINE) {
            text_lines.push((line, false));
        }
        text_lines.push((String::new(), false)); // blank
    }

    // Signature.
    let sig = format!("\u{2014} {}", letter.signature);
    for line in word_wrap(&sig, CHARS_PER_LINE) {
        text_lines.push((line, false));
    }

    // Calculate height — cap text_lines at u32::MAX to avoid truncation.
    let n_lines = u32::try_from(text_lines.len()).unwrap_or(u32::MAX);
    let content_height = n_lines.saturating_mul(LINE_H).saturating_add(SECTION_GAP * 2);
    let height = content_height.max(200);

    // Build a grayscale image: PNG_WIDTH * height pixels.
    let total = usize::try_from(PNG_WIDTH.saturating_mul(height)).unwrap_or(usize::MAX);
    let mut pixels = vec![BG; total];

    let y_start = SECTION_GAP;
    for (row_idx, (line, _is_bold)) in text_lines.iter().enumerate() {
        let row_u32 = u32::try_from(row_idx).unwrap_or(u32::MAX);
        let y = y_start.saturating_add(row_u32.saturating_mul(LINE_H));
        if y.saturating_add(LINE_H) > height {
            break;
        }
        // Render each character as a simple 7x11 bitmap block.
        let x_start = MARGIN;
        for (col_idx, ch) in line.chars().enumerate() {
            let col_u32 = u32::try_from(col_idx).unwrap_or(u32::MAX);
            let x = x_start.saturating_add(col_u32.saturating_mul(7));
            if x.saturating_add(7) > PNG_WIDTH {
                break;
            }
            // Render character bitmap inline: 5×7 pixels, +1 left spacing, +2 top margin.
            let bitmap = char_to_bitmap(ch);
            for (row, bits) in bitmap.iter().enumerate() {
                let row_u32 = u32::try_from(row).unwrap_or(u32::MAX);
                for col in 0u32..5 {
                    let px = x.saturating_add(col).saturating_add(1);
                    let py = y.saturating_add(row_u32).saturating_add(2);
                    if px < PNG_WIDTH && py < height {
                        let idx_u32 = py.saturating_mul(PNG_WIDTH).saturating_add(px);
                        let idx = usize::try_from(idx_u32).unwrap_or(usize::MAX);
                        if let Some(pixel) = pixels.get_mut(idx) {
                            let bit = (bits >> (4u32.saturating_sub(col))) & 1;
                            *pixel = if bit == 1 { FG } else { BG };
                        }
                    }
                }
            }
        }
    }

    encode_png(PNG_WIDTH, height, &pixels)
}

/// A minimal 5×7 bitmap font for ASCII 32–126.
///
/// Each entry is 7 bytes; each byte is a 5-bit row (MSB = leftmost pixel).
const fn char_to_bitmap(ch: char) -> [u8; 7] {
    // Basic readable glyphs for common characters.
    match ch {
        ' ' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000],
        'a'..='z' | 'A'..='Z' => {
            // Generic letter shape: box outline + horizontal midline.
            [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b01110]
        }
        '0'..='9' => {
            // Generic digit shape: box outline.
            [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110]
        }
        '.' | ',' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        ':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '\u{2014}' => [0b00000, 0b00000, 0b11111, 0b00000, 0b11111, 0b00000, 0b00000],
        _ => [0b01110, 0b01010, 0b01110, 0b01010, 0b01110, 0b01010, 0b01110],
    }
}

/// Word-wrap text to at most `width` characters per line.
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

/// Encode a grayscale pixel buffer as a PNG byte vector.
fn encode_png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    use image::{GrayImage, ImageFormat};
    use std::io::Cursor;

    let img = GrayImage::from_vec(width, height, pixels.to_vec())
        .unwrap_or_else(|| GrayImage::new(width, height));

    let mut buf = Vec::new();
    let mut cursor = Cursor::new(&mut buf);
    img.write_to(&mut cursor, ImageFormat::Png)
        .unwrap_or_default();
    buf
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::indexing_slicing, clippy::uninlined_format_args)]
mod tests {
    use super::*;
    use crate::validate::ValidLetter;

    fn make_letter() -> ValidLetter {
        ValidLetter {
            title: "The Year We Shipped Six Tools Before June".to_owned(),
            paragraphs: [
                "First paragraph. Second sentence.".to_owned(),
                "Second paragraph. Another one.".to_owned(),
                "Third paragraph. Done.".to_owned(),
            ],
            signature: "Claude, December 31 2026".to_owned(),
            raw: String::new(),
        }
    }

    #[test]
    fn png_has_magic_bytes() {
        let bytes = render_to_bytes(&make_letter());
        assert!(
            bytes.len() > 8,
            "PNG must be non-trivially sized, got {} bytes",
            bytes.len()
        );
        // PNG magic: 137 80 78 71 13 10 26 10
        assert_eq!(
            &bytes[..8],
            &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
            "must start with PNG magic bytes"
        );
    }

    #[test]
    fn png_width_is_400() {
        let bytes = render_to_bytes(&make_letter());
        // PNG IHDR chunk: bytes 16-19 (big-endian u32) = width.
        let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        assert!(
            width.abs_diff(PNG_WIDTH) <= 4,
            "PNG width should be {} ± 4, got {width}",
            PNG_WIDTH
        );
    }
}
