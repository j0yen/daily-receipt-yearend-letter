//! AC6: System + few-shot blocks marked with `cache_control: {type: ephemeral}`.
//! Verified via mock by inspecting the request body.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    clippy::doc_markdown,
    clippy::redundant_pub_crate,
    clippy::panic
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::sync::{Arc, Mutex};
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
    First paragraph with two sentences. This one mentions something concrete about the year. \
    The tools built here were small but load-bearing.\n\n\
    Second paragraph follows. It reflects on what happened. A third sentence here.\n\n\
    Third paragraph closes the thought. The scroll ends here for this year. That is how it works.\n\n\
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

fn spawn_capturing_mock(captured_body: Arc<Mutex<Vec<u8>>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let port = listener.local_addr().expect("local_addr").port();

    thread::spawn(move || {
        for stream in listener.incoming().take(4) {
            let Ok(stream) = stream else { break };
            let captured = Arc::clone(&captured_body);
            handle_capturing_connection(stream, &captured);
        }
    });

    port
}

fn handle_capturing_connection(stream: TcpStream, captured: &Arc<Mutex<Vec<u8>>>) {
    let mut stream = stream;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));

    // Read full request into a buffer.
    let mut buf = vec![0u8; 131_072];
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

    // Store captured body.
    if headers_done {
        let body_end = (header_end + content_length).min(total_read);
        let body_bytes = buf.get(header_end..body_end).unwrap_or(&[]).to_vec();
        if let Ok(mut guard) = captured.lock() {
            *guard = body_bytes;
        }
    }

    let letter = mock_letter();
    let body_json = format!(
        r#"{{"id":"msg_test","type":"message","role":"assistant","content":[{{"type":"text","text":"{}"}}],"model":"claude-sonnet-4-6","stop_reason":"end_turn","usage":{{"input_tokens":1000,"output_tokens":200}}}}"#,
        letter.replace('\n', "\\n").replace('"', "\\\"").replace('\u{2014}', "\\u2014")
    );

    let response = format!(
        "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body_json.len(),
        body_json
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

#[test]
fn ac6_system_blocks_have_cache_control_ephemeral() {
    let bin = binary();
    assert!(bin.exists(), "binary not found at {}", bin.display());

    let captured_body: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
    let port = spawn_capturing_mock(Arc::clone(&captured_body));
    let base_url = format!("http://127.0.0.1:{port}");

    let tmp = tempfile::tempdir().expect("tempdir");
    let out_dir = tmp.path().join("yearend");
    let cadence_root = tmp.path().join("cadence").join("data");

    let status = Command::new(&bin)
        .args([
            "compose",
            "2026",
            "--out-dir",
            &out_dir.to_string_lossy(),
            "--cadence-root",
            &cadence_root.to_string_lossy(),
        ])
        .env("ANTHROPIC_API_KEY", "test-key-ac6")
        .env("ANTHROPIC_BASE_URL", &base_url)
        .status()
        .expect("run binary");

    assert!(status.success(), "compose must succeed for AC6 test");

    // Check the captured request body.
    let body_bytes = captured_body.lock().expect("lock").clone();
    assert!(!body_bytes.is_empty(), "must have captured the request body");

    let body_str = String::from_utf8_lossy(&body_bytes);
    let body_val: serde_json::Value =
        serde_json::from_str(&body_str).expect("captured body must be valid JSON");

    let system_blocks = body_val
        .get("system")
        .and_then(|s| s.as_array())
        .expect("request must have a 'system' array");

    assert!(
        system_blocks.len() >= 2,
        "must have at least 2 system blocks (system + few-shot), got {}",
        system_blocks.len()
    );

    // Every system block must have `cache_control: {type: "ephemeral"}`.
    for (i, block) in system_blocks.iter().enumerate() {
        let cc = block
            .get("cache_control")
            .unwrap_or_else(|| panic!("system block {i} must have cache_control"));
        let kind = cc
            .get("type")
            .and_then(|t| t.as_str())
            .unwrap_or_else(|| panic!("system block {i} cache_control must have 'type'"));
        assert_eq!(
            kind, "ephemeral",
            "system block {i} cache_control.type must be 'ephemeral', got {kind:?}"
        );
    }
}
