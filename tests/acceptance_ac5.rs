//! AC5: `strip.png` is a valid PNG file (magic bytes check),
//! width = 400 ± 4 px, grayscale.
#![allow(clippy::indexing_slicing)]

use yearend_letter::render_png;
use yearend_letter::validate::ValidLetter;

fn sample_letter() -> ValidLetter {
    ValidLetter {
        title: "The Year We Shipped Six Tools Before June".to_owned(),
        paragraphs: [
            "First paragraph with two sentences. This one is concrete.".to_owned(),
            "Second paragraph follows. Reflects on what happened. Third sentence.".to_owned(),
            "Third paragraph closes the thought. The scroll ends here for the year.".to_owned(),
        ],
        signature: "Claude, December 31 2026".to_owned(),
        raw: String::new(),
    }
}

#[test]
fn ac5_png_has_valid_magic_bytes() {
    let letter = sample_letter();
    let bytes = render_png::render_to_bytes(&letter);
    assert!(
        bytes.len() > 8,
        "PNG must be more than 8 bytes, got {}",
        bytes.len()
    );
    // PNG magic: 137 80 78 71 13 10 26 10
    let expected_magic: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    assert_eq!(
        &bytes[..8],
        &expected_magic,
        "PNG must start with the canonical magic bytes"
    );
}

#[test]
fn ac5_png_width_is_400() {
    let letter = sample_letter();
    let bytes = render_png::render_to_bytes(&letter);
    // PNG IHDR chunk: magic (8) + length (4) + type (4) = offset 16 for width.
    assert!(bytes.len() > 24, "PNG too short to read IHDR");
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    assert!(
        width.abs_diff(render_png::PNG_WIDTH) <= 4,
        "PNG width must be {} ± 4 px, got {width}",
        render_png::PNG_WIDTH
    );
}

#[test]
fn ac5_png_is_grayscale() {
    let letter = sample_letter();
    let bytes = render_png::render_to_bytes(&letter);
    // IHDR color type is at offset 25 (magic=8, length=4, type=4, width=4, height=4, bitdepth=1).
    assert!(bytes.len() > 25, "PNG too short to read color type");
    let color_type = bytes[25];
    // Grayscale = 0 in the PNG spec.
    assert_eq!(
        color_type, 0,
        "PNG color type must be 0 (grayscale), got {color_type}"
    );
}
