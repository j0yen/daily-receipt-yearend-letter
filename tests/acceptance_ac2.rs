//! AC2: With a mock HTTP server returning a well-formed letter, `compose 2026`
//! writes `letter.md`, `strip.escpos`, `strip.png`, `prompt.txt`, `meta.json`
//! under the output dir. All five files present and non-empty.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    clippy::doc_markdown
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::thread;

fn binary() -> std::path::PathBuf {
    let mut path = std::env::current_exe()
        .expect("current_exe")
        .parent()
        .expect("parent")
        .to_path_buf();
    path.pop(); // strip "deps"
    path.join("yearend-letter")
}

/// A minimal well-formed letter the mock server returns.
fn mock_letter() -> &'static str {
    "# The Year We Shipped Six Tools Before June\n\n\
    First paragraph with two sentences. This one mentions something concrete about the year that passed. \
    The tools built here were small but load-bearing, each one quietly making the next easier to reach.\n\n\
    Second paragraph follows. It reflects on what actually happened during the long months of iteration. \
    A third sentence here anchors the memory. The scroll is the record of that accumulation.\n\n\
    Third paragraph closes the thought with honesty. The scroll ends here for this year, but the next \
    strip is already waiting in the queue. That is how the ritual works: one year at a time, in ink.\n\n\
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

/// Spawn a minimal mock HTTP server that responds to POST `/v1/messages` with a
/// valid Anthropic-shaped response. Returns the bound port.
fn spawn_mock_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let port = listener.local_addr().expect("local_addr").port();

    thread::spawn(move || {
        // Accept a few connections (one per test invocation).
        for stream in listener.incoming().take(4) {
            let Ok(stream) = stream else { break };
            handle_mock_connection(stream);
        }
    });

    port
}

fn handle_mock_connection(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));

    // Read the full request: headers + body.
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

#[test]
fn ac2_compose_writes_all_five_files() {
    let bin = binary();
    assert!(bin.exists(), "binary not found at {}", bin.display());

    let port = spawn_mock_server();
    let base_url = format!("http://127.0.0.1:{port}");

    let tmp = tempfile::tempdir().expect("tempdir");
    let out_dir = tmp.path().join("yearend");
    let cadence_root = tmp.path().join("cadence").join("data");

    let output = Command::new(&bin)
        .args([
            "compose",
            "2026",
            "--out-dir",
            &out_dir.to_string_lossy(),
            "--cadence-root",
            &cadence_root.to_string_lossy(),
        ])
        .env("ANTHROPIC_API_KEY", "test-key-ac2")
        .env("ANTHROPIC_BASE_URL", &base_url)
        .output()
        .expect("run binary");

    assert!(
        output.status.success(),
        "expected exit 0, got {:?}\nstdout: {}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let year_dir = out_dir.join("2026");
    for name in &["letter.md", "strip.escpos", "strip.png", "prompt.txt", "meta.json"] {
        let path = year_dir.join(name);
        assert!(path.exists(), "{name} must exist at {}", path.display());
        let meta = std::fs::metadata(&path).expect("metadata");
        assert!(meta.len() > 0, "{name} must be non-empty");
    }
}
