//! AC8: After successful compose, a yearly cadence record is emitted with
//! `produced_by: yearend-letter` and `path` matching `letter.md`.
//! Sources list contains the ULIDs of all weekly+monthly records fed into the prompt.
//!
//! Since this is a deferred AC (cadence CLI may not be present), we verify
//! the behavior by intercepting the `cadence` binary via PATH manipulation.
//! We inject a mock `cadence` shell script into a temp dir, prepend it to PATH,
//! and verify it was called with the correct arguments.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    clippy::doc_markdown
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::thread;

fn binary() -> std::path::PathBuf {
    let mut path = std::env::current_exe()
        .expect("current_exe")
        .parent()
        .expect("parent")
        .to_path_buf();
    path.pop();
    path.join("yearend-letter")
}

fn mock_letter() -> &'static str {
    "# The Year We Shipped Six Tools Before June\n\n\
    First paragraph with two sentences. This one mentions something concrete about the year that passed. \
    The tools built here were small but load-bearing, each one quietly making the next easier to reach.\n\n\
    Second paragraph follows and reflects on what actually happened during the long months of iteration. \
    A third sentence here anchors the memory. The scroll is the record of that slow accumulation.\n\n\
    Third paragraph closes the thought with honesty about what remains. The scroll ends here for this year, \
    but the next strip is already waiting in the queue. That is how the ritual works: one year at a time.\n\n\
    \u{2014} Claude, December 31 2026"
}

/// Parse headers from raw bytes. Returns `(content_length, header_end_offset)`.
fn parse_headers(buf: &[u8]) -> Option<(usize, usize)> {
    let sep = b"\r\n\r\n";
    let end = buf.windows(4).position(|w| w == sep)?;
    let header_end = end + 4;
    let headers = std::str::from_utf8(buf.get(..end)?).unwrap_or("");
    let content_length = headers
        .lines()
        .find_map(|line| {
            if line.to_ascii_lowercase().starts_with("content-length:") {
                line.split_once(':')
                    .and_then(|(_, v)| v.trim().parse::<usize>().ok())
            } else {
                None
            }
        })
        .unwrap_or(0);
    Some((content_length, header_end))
}

fn spawn_mock_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let port = listener.local_addr().expect("local_addr").port();

    thread::spawn(move || {
        for stream in listener.incoming().take(4) {
            let Ok(stream) = stream else { break };
            handle_connection(stream);
        }
    });

    port
}

fn handle_connection(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut buf = vec![0u8; 65536];
    let mut total_read = 0;
    let mut header_end = 0;
    let mut content_length = 0;
    let mut headers_done = false;
    loop {
        let n = match stream.read(&mut buf[total_read..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        total_read += n;
        if !headers_done {
            if let Some((cl, he)) = parse_headers(&buf[..total_read]) {
                content_length = cl;
                header_end = he;
                headers_done = true;
            }
        }
        if headers_done && total_read >= header_end + content_length {
            break;
        }
        if total_read >= buf.len() {
            break;
        }
    }

    let letter = mock_letter();
    let body = format!(
        r#"{{"id":"msg_test","type":"message","role":"assistant","content":[{{"type":"text","text":"{}"}}],"model":"claude-sonnet-4-6","stop_reason":"end_turn","usage":{{"input_tokens":1000,"output_tokens":200}}}}"#,
        letter.replace('\n', "\\n").replace('"', "\\\"").replace('\u{2014}', "\\u2014")
    );
    let response = format!(
        "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// Write a mock `cadence` script to `dir` that logs its arguments to `log_path`.
fn write_mock_cadence(dir: &std::path::Path, log_path: &std::path::Path) {
    let script = format!(
        "#!/bin/sh\necho \"$@\" >> {}\nexit 0\n",
        log_path.to_string_lossy()
    );
    let script_path = dir.join("cadence");
    std::fs::write(&script_path, script.as_bytes()).expect("write mock cadence");
    let mut perms = std::fs::metadata(&script_path)
        .expect("metadata")
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&script_path, perms).expect("set permissions");
}

#[test]
fn ac8_cadence_record_emitted_with_produced_by() {
    let bin = binary();
    assert!(bin.exists(), "binary not found at {}", bin.display());

    let port = spawn_mock_server();
    let base_url = format!("http://127.0.0.1:{port}");

    let tmp = tempfile::tempdir().expect("tempdir");
    let mock_bin_dir = tmp.path().join("mock_bin");
    let log_path = tmp.path().join("cadence_calls.log");
    let out_dir = tmp.path().join("yearend");
    let cadence_root = tmp.path().join("cadence").join("data");

    std::fs::create_dir_all(&mock_bin_dir).expect("create mock_bin_dir");
    write_mock_cadence(&mock_bin_dir, &log_path);

    // Prepend mock_bin_dir to PATH.
    let orig_path = std::env::var("PATH").unwrap_or_default();
    let new_path = format!("{}:{}", mock_bin_dir.display(), orig_path);

    let status = Command::new(&bin)
        .args([
            "compose",
            "2026",
            "--out-dir",
            &out_dir.to_string_lossy(),
            "--cadence-root",
            &cadence_root.to_string_lossy(),
        ])
        .env("ANTHROPIC_API_KEY", "test-key-ac8")
        .env("ANTHROPIC_BASE_URL", &base_url)
        .env("PATH", &new_path)
        .status()
        .expect("run binary");

    assert!(status.success(), "compose must succeed for AC8");

    // Verify cadence was called with required args.
    let log_contents = std::fs::read_to_string(&log_path).unwrap_or_default();

    assert!(
        log_contents.contains("record"),
        "cadence must be called with 'record'; got: {log_contents:?}"
    );
    assert!(
        log_contents.contains("yearly"),
        "cadence must be called with 'yearly'; got: {log_contents:?}"
    );
    assert!(
        log_contents.contains("--produced-by"),
        "cadence must be called with '--produced-by'; got: {log_contents:?}"
    );
    assert!(
        log_contents.contains("yearend-letter"),
        "cadence --produced-by must be 'yearend-letter'; got: {log_contents:?}"
    );
    assert!(
        log_contents.contains("--path"),
        "cadence must be called with '--path'; got: {log_contents:?}"
    );
    assert!(
        log_contents.contains("letter.md"),
        "cadence --path must reference letter.md; got: {log_contents:?}"
    );
}
