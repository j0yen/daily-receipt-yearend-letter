//! AC7: Re-running `compose 2026` after success exits 0 without re-calling the
//! API (reads cached `letter.md`). `--re-roll` forces a new API call and archives
//! the previous `letter.md` to `letter.md.rolled-0`.
#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    clippy::doc_markdown
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::Command;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};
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

fn mock_letter(suffix: &str) -> String {
    format!(
        "# The Year We Shipped Six Tools Before June {suffix}\n\n\
        First paragraph with two sentences. This one mentions something concrete about the year. \
        The tools built here were small but load-bearing.\n\n\
        Second paragraph follows. It reflects on what happened. A third sentence here.\n\n\
        Third paragraph closes the thought. The scroll ends here for this year. That is how it works.\n\n\
        \u{2014} Claude, December 31 2026"
    )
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

fn drain_request(stream: &mut TcpStream) {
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
}

fn spawn_counting_mock(call_count: Arc<AtomicU32>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let port = listener.local_addr().expect("local_addr").port();

    thread::spawn(move || {
        for stream in listener.incoming().take(8) {
            let Ok(stream) = stream else { break };
            let count = Arc::clone(&call_count);
            handle_counted_connection(stream, &count);
        }
    });

    port
}

fn handle_counted_connection(mut stream: TcpStream, call_count: &Arc<AtomicU32>) {
    drain_request(&mut stream);

    let n = call_count.fetch_add(1, Ordering::SeqCst) + 1;

    let letter = mock_letter(&format!("call-{n}"));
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
fn ac7_second_compose_uses_cache_no_api_call() {
    let bin = binary();
    assert!(bin.exists(), "binary not found at {}", bin.display());

    let call_count = Arc::new(AtomicU32::new(0));
    let port = spawn_counting_mock(Arc::clone(&call_count));
    let base_url = format!("http://127.0.0.1:{port}");

    let tmp = tempfile::tempdir().expect("tempdir");
    let out_dir = tmp.path().join("yearend");
    let cadence_root = tmp.path().join("cadence").join("data");

    // First compose — should call the API once.
    let status1 = Command::new(&bin)
        .args([
            "compose",
            "2026",
            "--out-dir",
            &out_dir.to_string_lossy(),
            "--cadence-root",
            &cadence_root.to_string_lossy(),
        ])
        .env("ANTHROPIC_API_KEY", "test-key-ac7")
        .env("ANTHROPIC_BASE_URL", &base_url)
        .status()
        .expect("first compose");
    assert!(status1.success(), "first compose must succeed");
    assert_eq!(
        call_count.load(Ordering::SeqCst),
        1,
        "first compose must make exactly 1 API call"
    );

    // Second compose — should NOT call the API (cache hit).
    let status2 = Command::new(&bin)
        .args([
            "compose",
            "2026",
            "--out-dir",
            &out_dir.to_string_lossy(),
            "--cadence-root",
            &cadence_root.to_string_lossy(),
        ])
        .env("ANTHROPIC_API_KEY", "test-key-ac7")
        .env("ANTHROPIC_BASE_URL", &base_url)
        .status()
        .expect("second compose");
    assert!(status2.success(), "second compose must succeed (cache hit)");
    assert_eq!(
        call_count.load(Ordering::SeqCst),
        1,
        "second compose must not call the API (should use cached letter.md)"
    );
}

#[test]
fn ac7_re_roll_calls_api_and_archives_letter() {
    let bin = binary();
    assert!(bin.exists(), "binary not found at {}", bin.display());

    let call_count = Arc::new(AtomicU32::new(0));
    let port = spawn_counting_mock(Arc::clone(&call_count));
    let base_url = format!("http://127.0.0.1:{port}");

    let tmp = tempfile::tempdir().expect("tempdir");
    let out_dir = tmp.path().join("yearend");
    let cadence_root = tmp.path().join("cadence").join("data");

    // First compose.
    let status1 = Command::new(&bin)
        .args([
            "compose",
            "2026",
            "--out-dir",
            &out_dir.to_string_lossy(),
            "--cadence-root",
            &cadence_root.to_string_lossy(),
        ])
        .env("ANTHROPIC_API_KEY", "test-key-ac7b")
        .env("ANTHROPIC_BASE_URL", &base_url)
        .status()
        .expect("first compose");
    assert!(status1.success(), "first compose must succeed");

    // Re-roll — should call the API again and archive the old letter.
    let status2 = Command::new(&bin)
        .args([
            "compose",
            "2026",
            "--re-roll",
            "--out-dir",
            &out_dir.to_string_lossy(),
            "--cadence-root",
            &cadence_root.to_string_lossy(),
        ])
        .env("ANTHROPIC_API_KEY", "test-key-ac7b")
        .env("ANTHROPIC_BASE_URL", &base_url)
        .status()
        .expect("re-roll compose");
    assert!(status2.success(), "re-roll compose must succeed");
    assert_eq!(
        call_count.load(Ordering::SeqCst),
        2,
        "re-roll must make a second API call"
    );

    let year_dir = out_dir.join("2026");
    let rolled = year_dir.join("letter.md.rolled-0");
    assert!(
        rolled.exists(),
        "letter.md.rolled-0 must exist after --re-roll, at {}",
        rolled.display()
    );

    let letter = year_dir.join("letter.md");
    assert!(letter.exists(), "new letter.md must exist after --re-roll");
}
