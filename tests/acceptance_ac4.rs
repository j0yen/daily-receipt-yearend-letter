//! AC4: strip.escpos begins with `ESC @` (0x1B 0x40) and ends with `GS V B 0`
//! (0x1D 0x56 0x42 0x00). Inherits daily-receipt's AC2 contract.
#![allow(clippy::indexing_slicing, clippy::uninlined_format_args)]

use yearend_letter::render_strip;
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
fn ac4_escpos_starts_with_esc_at() {
    let letter = sample_letter();
    let bytes = render_strip::render(&letter);
    assert!(
        bytes.len() >= 2,
        "ESC/POS output must be at least 2 bytes, got {}",
        bytes.len()
    );
    assert_eq!(
        bytes[0], 0x1B,
        "first byte must be ESC (0x1B), got 0x{:02X}",
        bytes[0]
    );
    assert_eq!(
        bytes[1], 0x40,
        "second byte must be '@' (0x40), got 0x{:02X}",
        bytes[1]
    );
}

#[test]
fn ac4_escpos_ends_with_gs_v_b_0() {
    let letter = sample_letter();
    let bytes = render_strip::render(&letter);
    assert!(
        bytes.len() >= 4,
        "ESC/POS output must be at least 4 bytes, got {}",
        bytes.len()
    );
    let tail = &bytes[bytes.len() - 4..];
    assert_eq!(
        tail,
        &[0x1D, 0x56, 0x42, 0x00],
        "last 4 bytes must be GS V B 0 (0x1D 0x56 0x42 0x00), got {:02X?}",
        tail
    );
}
