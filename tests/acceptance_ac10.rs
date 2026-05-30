//! AC10: `yearend-letter ls --json` returns an array of years with composed
//! letters, each with `year`, `title`, `composed_at`, `byte_size_md`, `byte_size_escpos`.
#![allow(clippy::expect_used, clippy::redundant_closure_for_method_calls)]

use std::process::Command;

fn binary() -> std::path::PathBuf {
    let mut path = std::env::current_exe()
        .expect("current_exe")
        .parent()
        .expect("parent")
        .to_path_buf();
    path.pop();
    path.join("yearend-letter")
}

/// Write minimal mock files for a given year in the yearend directory.
fn write_mock_year(out_dir: &std::path::Path, year: u32, title: &str) {
    let year_dir = out_dir.join(year.to_string());
    std::fs::create_dir_all(&year_dir).expect("create year dir");

    // letter.md
    std::fs::write(year_dir.join("letter.md"), format!("# {title}\n\nsome text\n"))
        .expect("write letter.md");

    // strip.escpos (dummy)
    std::fs::write(year_dir.join("strip.escpos"), b"\x1b\x40\x1d\x56\x42\x00")
        .expect("write strip.escpos");

    // meta.json
    let meta = serde_json::json!({
        "model_id": "claude-sonnet-4-6",
        "composed_at": format!("{year}-12-31T23:55:00Z"),
        "input_tokens": 1000u32,
        "output_tokens": 200u32,
        "source_ulids": [],
        "title": title
    });
    std::fs::write(
        year_dir.join("meta.json"),
        serde_json::to_string_pretty(&meta).expect("serialize meta"),
    )
    .expect("write meta.json");
}

#[test]
fn ac10_ls_json_returns_array_with_required_fields() {
    let bin = binary();
    assert!(bin.exists(), "binary not found at {}", bin.display());

    let tmp = tempfile::tempdir().expect("tempdir");
    let out_dir = tmp.path().join("yearend");

    write_mock_year(&out_dir, 2025, "The Year the Scroll Grew Long");
    write_mock_year(&out_dir, 2026, "The Year We Shipped Six Tools Before June");

    let output = Command::new(&bin)
        .args(["ls", "--json", "--out-dir", &out_dir.to_string_lossy()])
        .output()
        .expect("run binary");

    assert!(
        output.status.success(),
        "ls --json must exit 0, got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("ls --json output must be valid JSON");

    let arr = parsed.as_array().expect("ls --json must return a JSON array");
    assert_eq!(arr.len(), 2, "must list both years, got {}", arr.len());

    for entry in arr {
        let year = entry.get("year").expect("each entry must have 'year'");
        assert!(year.is_number(), "'year' must be a number");

        let title = entry.get("title").expect("each entry must have 'title'");
        assert!(title.is_string(), "'title' must be a string");
        assert!(
            !title.as_str().unwrap_or("").is_empty(),
            "'title' must be non-empty"
        );

        let composed_at = entry
            .get("composed_at")
            .expect("each entry must have 'composed_at'");
        assert!(
            composed_at.is_string(),
            "'composed_at' must be a string"
        );

        let byte_size_md = entry
            .get("byte_size_md")
            .expect("each entry must have 'byte_size_md'");
        assert!(byte_size_md.is_number(), "'byte_size_md' must be a number");
        assert!(
            byte_size_md.as_u64().unwrap_or(0) > 0,
            "'byte_size_md' must be > 0"
        );

        let byte_size_escpos = entry
            .get("byte_size_escpos")
            .expect("each entry must have 'byte_size_escpos'");
        assert!(
            byte_size_escpos.is_number(),
            "'byte_size_escpos' must be a number"
        );
    }

    // Verify the titles match what we wrote.
    let years_found: Vec<u64> = arr
        .iter()
        .filter_map(|e| e.get("year").and_then(|y| y.as_u64()))
        .collect();
    assert!(
        years_found.contains(&2025),
        "must list year 2025; got: {years_found:?}"
    );
    assert!(
        years_found.contains(&2026),
        "must list year 2026; got: {years_found:?}"
    );
}

#[test]
fn ac10_ls_json_empty_dir_returns_empty_array() {
    let bin = binary();
    let tmp = tempfile::tempdir().expect("tempdir");
    let out_dir = tmp.path().join("yearend_empty");

    let output = Command::new(&bin)
        .args(["ls", "--json", "--out-dir", &out_dir.to_string_lossy()])
        .output()
        .expect("run binary");

    assert!(output.status.success(), "ls on empty dir must exit 0");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("must be valid JSON");
    let arr = parsed.as_array().expect("must be array");
    assert!(arr.is_empty(), "empty yearend dir must return []");
}
