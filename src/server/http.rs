//! One HTTP request read off a socket, and one response written to it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;

use serde_json::Value;

use crate::civ6;

/// A request as it was sent: nothing here has been checked yet.
pub(super) struct Request {
    pub method: String,
    /// The path with its query. The supervised spectator tags each successor
    /// URL with its server instance so a long-lived tab loads fresh embedded
    /// assets after a binary swap, so routes are chosen on `request_path` of
    /// it and never on the whole.
    pub target: String,
    /// The body as JSON; `null` for a request with none, or with something else.
    pub body: Value,
    pub sender: RequestSender,
}

impl Request {
    /// `None` when nothing was sent, or it cannot be read: there is nobody
    /// to answer then.
    pub fn read(stream: &TcpStream) -> Option<Self> {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() || line.is_empty() {
            return None;
        }
        let mut parts = line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("/").to_string();
        let mut content_len = 0usize;
        let mut sender = RequestSender {
            peer: stream.peer_addr().ok().map(|addr| addr.to_string()),
            ..RequestSender::default()
        };
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).is_err()
                || matches!(header.as_str(), "\r\n" | "\n" | "")
            {
                break;
            }
            let lower = header.to_ascii_lowercase();
            if let Some(length) = lower.strip_prefix("content-length:") {
                content_len = length.trim().parse().unwrap_or(0);
            }
            sender.read_header(&header, &lower);
        }
        let mut body = vec![0u8; content_len];
        if content_len > 0 {
            let _ = reader.read_exact(&mut body);
        }
        Some(Self {
            method,
            target,
            body: serde_json::from_slice(&body).unwrap_or(Value::Null),
            sender,
        })
    }
}

/// Write one complete HTTP response, returning whether it reached the socket.
/// Callers normally have nothing useful to do with a disconnected client, but
/// completed-turn delivery uses the result to record which exact snapshot the
/// page is later allowed to acknowledge painting.
pub(super) fn respond(stream: &mut TcpStream, code: &str, ctype: &str, body: &[u8]) -> bool {
    // Nothing this server sends is worth reusing from a cache. The page and
    // its art are compiled into the binary, so a build swap changes them
    // underneath an open tab - and with no cache headers at all a browser was
    // free to keep serving the copy it already had, which made a new engine
    // look like it was still running yesterday's GUI. The state feeds change
    // every turn by definition.
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store, must-revalidate\r\nPragma: no-cache\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .and_then(|()| stream.flush())
        .is_ok()
}

/// What a person reads when the viewer cannot have its port. The usual reason
/// is that they started it twice, and until 2026-12-26 the second one ended in
/// a panic's backtrace note.
pub(super) fn no_port(port: u16, error: &std::io::Error) -> String {
    if error.kind() != std::io::ErrorKind::AddrInUse {
        return format!("CIVVIS cannot open port {port} on this computer: {error}");
    }
    let next = port.checked_add(1).unwrap_or(8765);
    format!(
        "Port {port} is already in use on this computer.\n\
         If CIVVIS is still running, it is at http://127.0.0.1:{port}/\n\
         To start another one: civvis play --port {next}"
    )
}

/// Send the browser on to `address`. Not for good: a later program may carry
/// the page itself.
pub(super) fn respond_elsewhere(stream: &mut TcpStream, address: &str) -> bool {
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {address}\r\nContent-Length: 0\r\n\
         Cache-Control: no-store, must-revalidate\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.flush())
        .is_ok()
}

pub(super) fn respond_json(stream: &mut TcpStream, v: &Value) -> bool {
    // Preserve each endpoint's existing top-level shape while making the
    // protocol identity available to external clients. Insert into the
    // serialized object rather than cloning a potentially multi-megabyte
    // `/state` value just to add two fields.
    let mut body = v.to_string().into_bytes();
    if matches!(v, Value::Object(object) if !object.contains_key("protocol_version")) {
        let marker = if body.len() == 2 {
            format!(
                "\"protocol\":\"{}\",\"protocol_version\":{}",
                crate::protocol::PROTOCOL_NAME,
                crate::protocol::PROTOCOL_VERSION
            )
        } else {
            format!(
                "\"protocol\":\"{}\",\"protocol_version\":{},",
                crate::protocol::PROTOCOL_NAME,
                crate::protocol::PROTOCOL_VERSION
            )
        };
        if body.first() == Some(&b'{') {
            body.splice(1..1, marker.bytes());
        }
    }
    respond(stream, "200 OK", "application/json", &body)
}

/// The live game's controls whose every POST the server records: the New
/// game and Pause buttons and the watch pace. Two live games were ended by
/// "New game from the CIVVIS page" on 2026-10-15 (02:19:20Z and 02:35:32Z)
/// and `server.log` held nothing to tell an operator's click from a script's
/// POST. A record only; the routes answer exactly as before.
const LOGGED_CONTROL_ROUTES: [&str; 3] = ["/live-new-game", "/live-pause", "/pace"];

/// The longest request body the control line repeats.
const CONTROL_LINE_BODY_CHARS: usize = 200;

/// Who sent a request, read from its headers and socket.
#[derive(Debug, Default)]
pub(super) struct RequestSender {
    pub peer: Option<String>,
    user_agent: Option<String>,
    pub referer: Option<String>,
    origin: Option<String>,
}

impl RequestSender {
    /// Keep the sender headers; `lower` is `line` in ASCII lowercase, so the
    /// header name's length indexes both.
    pub fn read_header(&mut self, line: &str, lower: &str) {
        for (name, slot) in [
            ("user-agent:", &mut self.user_agent),
            ("referer:", &mut self.referer),
            ("origin:", &mut self.origin),
        ] {
            if lower.starts_with(name) {
                *slot = Some(line[name.len()..].trim().to_string());
            }
        }
    }
}

/// One line for `server.log` when a POST reaches a live control: when (UTC),
/// the route, the remote address, User-Agent, Referer, Origin and the body.
/// `None` for every other request.
pub(super) fn control_request_line(
    method: &str,
    path: &str,
    sender: &RequestSender,
    body: &Value,
    now: std::time::SystemTime,
) -> Option<String> {
    if method != "POST" || !LOGGED_CONTROL_ROUTES.contains(&path) {
        return None;
    }
    let shown = |value: &Option<String>| value.as_deref().unwrap_or("-").to_string();
    let body: String = body
        .to_string()
        .chars()
        .take(CONTROL_LINE_BODY_CHARS)
        .collect();
    Some(format!(
        "[live control] {} POST {path} from {} user-agent={:?} referer={:?} origin={:?} body={body}",
        civ6::utc_stamp(now),
        shown(&sender.peer),
        shown(&sender.user_agent),
        shown(&sender.referer),
        shown(&sender.origin),
    ))
}

pub(super) fn request_path(target: &str) -> &str {
    target.split_once('?').map_or(target, |(path, _)| path)
}

/// The viewer's addresses: the root, and the simulator's own pages, which are
/// the viewer at addresses of their own (operator 2026-11-26: "maybe change
/// the url for this to be of the form: civvis.ai/edge-of-tomorrow. the others
/// can be civvis.ai/debugger and civvis.ai/doctor-strange"). The page reads
/// which one it is off its address (`CIVVIS_PAGE_MODE` in web/index.html).
pub(super) fn viewer_path(path: &str) -> bool {
    matches!(
        path,
        "/" | "/index.html"
            | "/rust"
            | "/rust/"
            | "/debugger"
            | "/doctor-strange"
            | "/doctor-strange-debugger"
            | "/edge-of-tomorrow"
            | "/moneyball"
            | "/three-fronts"
            | "/at-worlds-end"
    )
}

/// Where a page of civvis.ai is that this program does not carry. The viewer's
/// menu and its logo lead to them, and until 2026-12-26 each opened a bare
/// `{"error":"not found"}` in the downloaded program. The program itself still
/// asks nobody anything: the browser goes there when a person clicks.
///
/// Only pages of the site and only plain names, so no address made elsewhere
/// is sent on.
pub(super) fn page_of_the_site(path: &str) -> Option<String> {
    let page = path.strip_prefix('/')?;
    let page = page.strip_suffix('/').unwrap_or(page);
    let plain = |name: &str| {
        !name.is_empty()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let known = matches!(
        page,
        "home" | "charts" | "download" | "battle-civvis-ai-in-civ-6" | "steam-mod-civvis-ai-fix"
    ) || page.strip_prefix("charts/").is_some_and(plain);
    known.then(|| format!("https://civvis.ai/{page}"))
}

/// One parameter out of a request target's query, or `None` if the request
/// did not carry the key at all. A key present with an empty value reads as
/// `Some("")`: the page announces itself as a viewer on its very first poll,
/// before it has painted anything to report.
pub(crate) fn query_value<'a>(target: &'a str, key: &str) -> Option<&'a str> {
    let (_, query) = target.split_once('?')?;
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (name == key).then_some(value)
    })
}
