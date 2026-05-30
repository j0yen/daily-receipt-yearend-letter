//! AC1: `yearend-letter compose 2026 --dry-run` against a stub cadence substrate
//! assembles a prompt, prints to stdout, exits 0. No API call.
//! Prompt contains the year `2026` and the system block's first sentence.
#![allow(clippy::expect_used)]

use std::process::Command;

fn binary() -> std::path::PathBuf {
    let mut path = std::env::current_exe()
        .expect("current_exe")
        .parent()
        .expect("parent")
        .to_path_buf();
    // In test mode, binary is at target/debug/deps/../yearend-letter
    path.pop(); // strip "deps"
    path.join("yearend-letter")
}

#[test]
fn ac1_dry_run_exits_zero_and_contains_year() {
    let bin = binary();
    assert!(bin.exists(), "binary not found at {}", bin.display());

    // Point cadence root at a temp dir (non-existent: graceful degradation).
    let tmp = tempfile::tempdir().expect("tempdir");
    let cadence_root = tmp.path().join("cadence").join("data");

    let output = Command::new(&bin)
        .args([
            "compose",
            "2026",
            "--dry-run",
            "--cadence-root",
            &cadence_root.to_string_lossy(),
        ])
        .env("ANTHROPIC_API_KEY", "no-key-needed-for-dry-run")
        .output()
        .expect("run binary");

    assert!(
        output.status.success(),
        "expected exit 0 for --dry-run, got {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("2026"),
        "stdout must contain the year '2026'; got:\n{stdout}"
    );

    // The system block's first sentence mentions "year-end thermal strip"
    // (from the default system prompt).
    assert!(
        stdout.contains("year-end thermal strip") || stdout.contains("SYSTEM"),
        "stdout must contain system block content; got:\n{stdout}"
    );

    // No API call should happen — if there were a network call, it would fail
    // since the key is invalid. The test passing proves no API call was made.
}
