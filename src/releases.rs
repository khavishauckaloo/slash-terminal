//! Ask GitHub whether a newer release exists. Nothing is downloaded.

use std::io::{Read, Write};

use gtk::gio;
use gtk::gio::prelude::*;

use crate::identity;

const HOST: &str = "api.github.com";
const LATEST: &str = "/repos/khavishauckaloo/slash-terminal/releases/latest";
pub const PAGE: &str = "https://github.com/khavishauckaloo/slash-terminal/releases/latest";

fn version(text: &str) -> Option<Vec<u32>> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    text.split('.').map(|part| part.parse().ok()).collect()
}

pub fn is_newer(tag: &str, than: &str) -> bool {
    match (version(tag), version(than)) {
        (Some(tag), Some(than)) => tag > than,
        _ => false,
    }
}

/// The latest release's tag. This waits for the network, so not on the main
/// thread.
pub fn latest() -> Option<String> {
    let client = gio::SocketClient::new();
    client.set_tls(true);
    client.set_timeout(8);
    let address = gio::NetworkAddress::new(HOST, 443);
    let connection = SocketClientExt::connect(&client, &address, gio::Cancellable::NONE).ok()?;
    let request = format!(
        "GET {LATEST} HTTP/1.1\r\nHost: {HOST}\r\nUser-Agent: {}\r\n\
         Accept: application/vnd.github+json\r\nConnection: close\r\n\r\n",
        identity::SLUG
    );
    let mut output = connection.output_stream().into_write();
    output.write_all(request.as_bytes()).ok()?;
    let mut answer = Vec::new();
    // GitHub may close without a proper TLS goodbye; what came is enough.
    let _ = connection
        .input_stream()
        .into_read()
        .take(2_000_000)
        .read_to_end(&mut answer);
    tag_in(&answer)
}

/// Read the tag from GitHub's whole answer, headers included.
pub fn tag_in(answer: &[u8]) -> Option<String> {
    let end = answer.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&answer[..end]).to_lowercase();
    if head.split_whitespace().nth(1) != Some("200") {
        return None;
    }
    let mut body = answer[end + 4..].to_vec();
    let chunked = |line: &str| line.starts_with("transfer-encoding:") && line.contains("chunked");
    if head.lines().any(chunked) {
        body = join_chunks(&body)?;
    }
    let data: serde_json::Value = serde_json::from_slice(&body).ok()?;
    Some(data.get("tag_name")?.as_str()?.to_string())
}

/// Undo HTTP's chunked encoding.
fn join_chunks(mut rest: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let at = rest.windows(2).position(|w| w == b"\r\n")?;
        let line = std::str::from_utf8(&rest[..at]).ok()?;
        let size = usize::from_str_radix(line.split(';').next()?.trim(), 16).ok()?;
        if size == 0 {
            return Some(body);
        }
        rest = &rest[at + 2..];
        body.extend_from_slice(rest.get(..size)?);
        rest = rest[size..].strip_prefix(b"\r\n")?;
    }
}
