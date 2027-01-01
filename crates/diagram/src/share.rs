//! `evocaslab-atlas-diagram share` (behind the `cli` feature, so the wasm engine sources stay untouched): render the interactive page once and serve only that one page, read-only.
//!
//! It answers `GET` and `HEAD` of `/` and `/index.html` and nothing else (every other path is 404, every other
//! method 405), has no write route and no token, and binds `127.0.0.1` unless told otherwise. The page carries its own
//! Content-Security-Policy; the server adds `nosniff`, `no-referrer` and `no-store`. With Tailscale the page is
//! reached through `tailscale serve` ([`Tailscale`]).

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::html::{self, Documents};
use crate::{RenderError, edits, fold, layout, select, svg, validate};

/// The largest request head the server reads.
const MAX_HEAD: usize = 16 * 1024;
/// The HTTPS port `tailscale serve` listens on for the page (not 443, so another serve config stays untouched).
pub const TAILSCALE_HTTPS_PORT: u16 = 8443;

/// What to share.
#[derive(Debug, Clone)]
pub struct Options {
    /// The YAML model file.
    pub model: std::path::PathBuf,
    /// Audience view.
    pub view: String,
    /// Tokens to leave out (see [`select::hide`]).
    pub hide: Vec<String>,
    /// Containers to fold into one box.
    pub fold: Vec<String>,
    /// Which document contents the page carries.
    pub documents: Documents,
}

/// Render the read-only page (no server token: nothing can be saved from it).
///
/// # Errors
///
/// When the model does not load, validate, or lay out.
pub fn render_page(opts: &Options) -> Result<String, RenderError> {
    let model = edits::load_model(&opts.model, None, false)?;
    let problems = validate::validate(&model);
    if !problems.is_empty() {
        return Err(RenderError::Invalid(problems));
    }
    let model = select::hide(&model, &opts.hide)?;
    let model = fold::fold(&model, &opts.fold)?;
    let placed = layout::layout(&model, &opts.view)?;
    let svg_text = svg::render(&placed);
    Ok(html::page(&model, &placed, &svg_text, opts.documents))
}

/// Bind the listener.
///
/// # Errors
///
/// When the address cannot be bound.
pub fn bind(addr: IpAddr, port: u16) -> Result<TcpListener, RenderError> {
    TcpListener::bind((addr, port)).map_err(|e| RenderError::Io(addr.to_string(), e))
}

/// Serve `page` on `listener` until `until` passes or `stop` is set.
///
/// # Errors
///
/// When the listener cannot be switched to polling mode.
pub fn run(
    listener: &TcpListener,
    page: &str,
    until: Option<Instant>,
    stop: &AtomicBool,
) -> Result<(), RenderError> {
    listener
        .set_nonblocking(true)
        .map_err(|e| RenderError::Io("listener".to_owned(), e))?;
    std::thread::scope(|scope| {
        while !stop.load(Ordering::Relaxed) && until.is_none_or(|t| Instant::now() < t) {
            match listener.accept() {
                Ok((stream, _)) => {
                    scope.spawn(move || handle(stream, page));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(40)),
            }
        }
    });
    Ok(())
}

fn handle(mut stream: TcpStream, page: &str) {
    stream.set_nonblocking(false).unwrap_or_default();
    let timeout = Some(Duration::from_secs(5));
    stream.set_read_timeout(timeout).unwrap_or_default();
    stream.set_write_timeout(timeout).unwrap_or_default();
    let Some((method, path)) = read_head(&mut stream) else {
        return;
    };
    let (status, kind, body, allow) = answer(&method, &path, page);
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n",
        body.len()
    );
    if allow {
        head.push_str("Allow: GET, HEAD\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).unwrap_or_default();
    if method != "HEAD" {
        stream.write_all(body.as_bytes()).unwrap_or_default();
    }
}

/// Status, content type, body, and whether to send `Allow`.
fn answer<'a>(
    method: &str,
    path: &str,
    page: &'a str,
) -> (&'static str, &'static str, &'a str, bool) {
    const TEXT: &str = "text/plain; charset=utf-8";
    if method != "GET" && method != "HEAD" {
        return ("405 Method Not Allowed", TEXT, "read-only", true);
    }
    let path = path.split_once('?').map_or(path, |(p, _)| p);
    if path == "/" || path == "/index.html" {
        ("200 OK", "text/html; charset=utf-8", page, false)
    } else {
        ("404 Not Found", TEXT, "not found", false)
    }
}

/// Method and target of the request line; the body is never read.
fn read_head(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        if buf.len() > MAX_HEAD {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(chunk.get(..n)?);
    }
    let text = String::from_utf8_lossy(&buf);
    let mut first = text.lines().next()?.split(' ');
    let method = first.next()?.to_owned();
    let target = first.next()?.to_owned();
    Some((method, target))
}

/// The addresses to print for a listener bound to `bind`; `host` is used only when it is bound to every interface.
#[must_use]
pub fn urls(bind: IpAddr, port: u16, host: &[String]) -> Vec<String> {
    // `SocketAddr` puts an IPv6 address in brackets.
    let url = |ip: IpAddr| format!("http://{}/", SocketAddr::new(ip, port));
    if !bind.is_unspecified() {
        return vec![url(bind)];
    }
    let local = match bind {
        IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
    };
    std::iter::once(url(local))
        .chain(host.iter().filter_map(|a| a.parse().ok()).map(url))
        .collect()
}

/// The IPv4 addresses of this machine (`hostname -I`: LAN and Tailscale), best effort.
#[must_use]
pub fn host_addresses() -> Vec<String> {
    Command::new("hostname")
        .arg("-I")
        .output()
        .ok()
        .map_or_default(|o| {
            String::from_utf8_lossy(&o.stdout)
                .split_whitespace()
                .filter(|a| !a.contains(':'))
                .map(str::to_owned)
                .collect()
        })
}

/// `tailscale serve` for the one port, started by us and switched off again only by us.
///
/// Dropping it runs `tailscale serve --https=PORT off` for the port it set up, never `reset`, so a serve config
/// that was there before stays. A detached guard shell does the same if this process is killed (Ctrl+C, SIGTERM).
#[derive(Debug)]
pub struct Tailscale {
    guard: Option<Child>,
    https: u16,
}

impl Tailscale {
    /// Start `tailscale serve --bg` for the local `port`; returns the handle and the https URL.
    ///
    /// # Errors
    ///
    /// When `tailscale` is missing or not running, the HTTPS port is already in use, or the command fails
    /// (the message says HTTPS certificates may be off for the tailnet).
    pub fn start(port: u16) -> Result<(Self, String), RenderError> {
        let https = TAILSCALE_HTTPS_PORT;
        let state = status_json()?;
        if serve_urls(&state)
            .iter()
            .any(|u| u.ends_with(&format!(":{https}0/")))
        {
            return Err(RenderError::Parse(format!(
                "tailscale serve already uses https port {https}; run `tailscale serve --https={https} off` if it is yours"
            )));
        }
        let out = Command::new("tailscale")
            .args(["serve", "--bg", "--yes", &format!("--https={https}")])
            .arg(format!("http://127.0.0.1:{port}"))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| RenderError::Io("tailscale".to_owned(), e))?;
        if !out.status.success() {
            return Err(RenderError::Parse(format!(
                "`tailscale serve` failed (MagicDNS and HTTPS certificates must be on for the tailnet): {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        let ours = Self {
            guard: spawn_guard(https),
            https,
        };
        let url = serve_urls(&status_json()?)
            .into_iter()
            .find(|u| u.ends_with(&format!(":{https}/")))
            .ok_or_else(|| {
                RenderError::Parse("`tailscale serve status` shows no URL for the page".to_owned())
            })?;
        Ok((ours, url))
    }
}

impl Drop for Tailscale {
    fn drop(&mut self) {
        if let Some(mut g) = self.guard.take() {
            g.kill().unwrap_or_default();
            g.wait().unwrap_or_default();
        }
        Command::new("tailscale")
            .args(["serve", &format!("--https={}", self.https), "off"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_or_default(|_| ());
    }
}

/// A shell that ignores Ctrl+C, waits until this process is gone, and then switches the serve off.
fn spawn_guard(https: u16) -> Option<Child> {
    Command::new("sh")
        .arg("-c")
        .arg(
            "trap '' INT HUP; while kill -0 \"$1\" 2>/dev/null; do sleep 1; done; tailscale serve \"--https=$2\" off >/dev/null 2>&1",
        )
        .arg("atlas-diagram-share-guard")
        .arg(std::process::id().to_string())
        .arg(https.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

fn status_json() -> Result<serde_json::Value, RenderError> {
    let out = Command::new("tailscale")
        .args(["serve", "status", "--json"])
        .output()
        .map_err(|e| RenderError::Io("tailscale (is it installed?)".to_owned(), e))?;
    if !out.status.success() {
        return Err(RenderError::Parse(format!(
            "`tailscale serve status` failed (is tailscaled running and logged in?): {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| RenderError::Parse(e.to_string()))
}

/// `https://host:port/` for each web entry of a `tailscale serve status --json` document.
fn serve_urls(state: &serde_json::Value) -> Vec<String> {
    state
        .get("Web")
        .and_then(serde_json::Value::as_object)
        .map_or_default(|m| {
            m.keys()
                .map(|k| {
                    let host = k.strip_suffix(":443").unwrap_or(k);
                    format!("https://{host}/")
                })
                .collect()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_page_is_answered_and_only_for_get_and_head() {
        let page = "<html></html>";
        assert_eq!(answer("GET", "/", page).0, "200 OK");
        assert_eq!(answer("HEAD", "/index.html?x=1", page).0, "200 OK");
        assert_eq!(answer("GET", "/model", page).0, "404 Not Found");
        assert_eq!(answer("POST", "/", page).0, "405 Method Not Allowed");
        assert_eq!(answer("PUT", "/model", page).0, "405 Method Not Allowed");
    }

    #[test]
    fn printed_urls_name_the_bound_address() {
        let of = |bind: &str| {
            let host = ["192.0.2.7".to_owned()];
            urls(bind.parse().expect("an address"), 80, &host)
        };
        assert_eq!(of("192.0.2.7"), ["http://192.0.2.7:80/"]);
        assert_eq!(of("::1"), ["http://[::1]:80/"]);
        assert_eq!(of("2001:db8::1"), ["http://[2001:db8::1]:80/"]);
        assert_eq!(
            of("0.0.0.0"),
            ["http://127.0.0.1:80/", "http://192.0.2.7:80/"]
        );
        assert_eq!(of("::"), ["http://[::1]:80/", "http://192.0.2.7:80/"]);
    }

    #[test]
    fn tailscale_status_becomes_urls() {
        // `example` hosts: a real tailnet name must never be in the repo, not even in a test
        let v =
            serde_json::json!({"Web": {"a.example.ts.net:8443": {}, "b.example.ts.net:443": {}}});
        let urls = serve_urls(&v);
        assert!(urls.contains(&"https://a.example.ts.net:8443/".to_owned()));
        assert!(urls.contains(&"https://b.example.ts.net/".to_owned()));
        assert_eq!(serve_urls(&serde_json::json!({})), Vec::<String>::new());
    }
}
