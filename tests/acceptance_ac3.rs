//! AC3: Mock returns a malformed response (no signature line).
//! `compose` exits 3, writes no output files. Stderr names the violation.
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
    path.pop();
    path.join("yearend-letter")
}

/// A malformed letter: no signature line.
fn malformed_letter() -> &'static str {
    "# The Year We Shipped Six Tools Before June\n\n\
    First paragraph. It is long enough to count. More words here.\n\n\
    Second paragraph. Also fine. Another sentence.\n\n\
    Third paragraph. But there is no signature below."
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

fn spawn_mock_server_malformed() -> u16 {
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

    let letter = malformed_letter();
    let body = format!(
        r#"{{"id":"msg_test","type":"message","role":"assistant","content":[{{"type":"text","text":"{}"}}],"model":"claude-sonnet-4-6","stop_reason":"end_turn","usage":{{"input_tokens":100,"output_tokens":50}}}}"#,
        letter.replace('\n', "\\n").replace('"', "\\\"")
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
fn ac3_malformed_response_exits_3_no_files_written() {
    let bin = binary();
    assert!(bin.exists(), "binary not found at {}", bin.display());

    let port = spawn_mock_server_malformed();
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
        .env("ANTHROPIC_API_KEY", "test-key-ac3")
        .env("ANTHROPIC_BASE_URL", &base_url)
        .output()
        .expect("run binary");

    assert_eq!(
        output.status.code(),
        Some(3),
        "expected exit code 3 for malformed response, got {:?}",
        output.status.code()
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.is_empty(),
        "stderr must name the validation violation"
    );

    // No output files should exist.
    let year_dir = out_dir.join("2026");
    for name in &["letter.md", "strip.escpos", "strip.png", "prompt.txt", "meta.json"] {
        let path = year_dir.join(name);
        assert!(
            !path.exists(),
            "{name} must NOT be written on validation failure"
        );
    }
}
