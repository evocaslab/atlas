//! `evocaslab-atlas-diagram serve`: a local server that renders the model on every request and saves what the page sends back.
//!
//! It is one thread per connection on `std::net` (routes run one at a time behind a lock), bound to `127.0.0.1`, and every request needs the random token printed at start
//! (so another web page cannot write your files) and a loopback `Host` header (so DNS rebinding cannot either). It
//! writes only the model file and the files attached to it in `<model>-files/`: the page's edits become line patches
//! of the YAML ([`crate::merge`]); an old `<model>.edits.json` is merged into the YAML at start. A YAML that does not
//! parse, load or validate is refused, so the file on disk stays renderable.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::html::{self, Documents};
use crate::merge::{self, sidecar, write_atomic};
use crate::svg::esc;
use crate::{RenderError, diff, edits, fold, layout, patch, select, svg, validate};

/// The largest request body the server reads (YAML or edits with embedded files).
const MAX_BODY: usize = 24 * 1024 * 1024;
/// The largest request head.
const MAX_HEAD: usize = 128 * 1024;

/// What to serve.
#[derive(Debug, Clone)]
pub struct Options {
    /// The YAML model file.
    pub model: PathBuf,
    /// Audience view.
    pub view: String,
    /// Tokens to leave out (see [`select::hide`]).
    pub hide: Vec<String>,
    /// Containers to fold into one box (see [`crate::fold::fold`]).
    pub fold: Vec<String>,
    /// Which document contents the page carries.
    pub documents: Documents,
    /// Port; 0 lets the system pick one.
    pub port: u16,
}

/// One parsed request.
#[derive(Debug)]
struct Request {
    method: String,
    path: String,
    query: String,
    host: String,
    body: Vec<u8>,
}

/// A response: status line, content type and body.
struct Reply(&'static str, &'static str, Vec<u8>);

impl Reply {
    fn text(status: &'static str, text: impl Into<String>) -> Self {
        Self(
            status,
            "text/plain; charset=utf-8",
            text.into().into_bytes(),
        )
    }
    fn html(status: &'static str, text: String) -> Self {
        Self(status, "text/html; charset=utf-8", text.into_bytes())
    }
}

/// A random token as 32 hex digits, from the system's random source.
///
/// # Errors
///
/// When `/dev/urandom` cannot be read.
pub fn token() -> Result<String, RenderError> {
    let mut bytes = [0_u8; 16];
    let path = "/dev/urandom";
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| RenderError::Io(path.to_owned(), e))?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        write!(out, "{b:02x}").unwrap_or_default();
    }
    Ok(out)
}

/// Merge an old edits file into the YAML, bind, print the address through `announce`, and serve until the process
/// stops.
///
/// # Errors
///
/// When the old edits file cannot be merged, the port cannot be bound or the token cannot be made.
pub fn serve(opts: &Options, announce: &dyn Fn(&str)) -> Result<(), RenderError> {
    merge::merge_legacy(&opts.model)?;
    let listener = TcpListener::bind(("127.0.0.1", opts.port))
        .map_err(|e| RenderError::Io("127.0.0.1".to_owned(), e))?;
    let port = listener
        .local_addr()
        .map_err(|e| RenderError::Io("local address".to_owned(), e))?
        .port();
    let token = token()?;
    announce(&format!("http://127.0.0.1:{port}/?t={token}"));
    // One thread per connection, so a client that stalls only holds its own thread (until the read timeout). The
    // routes read and write the model file, so they run one at a time behind this lock.
    let gate = Mutex::new(());
    std::thread::scope(|scope| {
        for stream in listener.incoming().flatten() {
            let (token, gate) = (&token, &gate);
            scope.spawn(move || handle(stream, opts, token, port, gate));
        }
    });
    Ok(())
}

fn handle(mut stream: TcpStream, opts: &Options, token: &str, port: u16, gate: &Mutex<()>) {
    let timeout = Some(Duration::from_secs(10));
    stream.set_read_timeout(timeout).unwrap_or_default();
    stream.set_write_timeout(timeout).unwrap_or_default();
    let Some(req) = read_request(&mut stream) else {
        return;
    };
    let reply = {
        // A poisoned lock only means another request panicked; the guard holds no data.
        let _one_at_a_time = gate.lock().unwrap_or_else(PoisonError::into_inner);
        route(&req, opts, token, port)
    };
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        reply.0,
        reply.1,
        reply.2.len()
    );
    stream.write_all(head.as_bytes()).unwrap_or_default();
    stream.write_all(&reply.2).unwrap_or_default();
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 8192];
    let head_end = loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEAD {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(chunk.get(..n)?);
    };
    let head = String::from_utf8_lossy(buf.get(..head_end)?).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let target = first.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut host = String::new();
    let mut length = 0_usize;
    for line in lines {
        let (name, value) = line.split_once(':')?;
        match name.trim().to_ascii_lowercase().as_str() {
            "host" => value.trim().clone_into(&mut host),
            "content-length" => length = value.trim().parse().ok()?,
            _ => {}
        }
    }
    if length > MAX_BODY {
        return None;
    }
    let mut body = buf.get(head_end + 4..)?.to_vec();
    while body.len() < length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(chunk.get(..n)?);
    }
    body.truncate(length);
    Some(Request {
        method,
        path: path.to_owned(),
        query: query.to_owned(),
        host,
        body,
    })
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn route(req: &Request, opts: &Options, token: &str, port: u16) -> Reply {
    let local = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if !local.contains(&req.host) {
        return Reply::text("403 Forbidden", "host not allowed");
    }
    let given = req
        .query
        .split('&')
        .find_map(|kv| kv.strip_prefix("t="))
        .unwrap_or("");
    if given != token {
        return Reply::text("403 Forbidden", "missing or wrong token");
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") => match page(opts, token) {
            Ok(p) => Reply::html("200 OK", p),
            Err(e) => Reply::html("200 OK", error_page(opts, token, &e)),
        },
        ("GET", "/diff") => get_diff(opts, &query_param(&req.query, "rev")),
        ("GET", "/version") => Reply::text("200 OK", version(opts)),
        ("GET", "/model") => match std::fs::read_to_string(&opts.model) {
            Ok(t) => Reply::text("200 OK", t),
            Err(e) => Reply::text("500 Internal Server Error", e.to_string()),
        },
        ("PUT", "/model") => put_model(&opts.model, &req.body),
        ("POST", "/patch") => post_patch(&opts.model, &req.body),
        ("POST", "/undo") => step_history(&opts.model, true),
        ("POST", "/redo") => step_history(&opts.model, false),
        ("PUT", "/edits") => put_edits(opts, &req.body),
        ("DELETE", "/edits") => match std::fs::remove_file(sidecar(&opts.model)) {
            Ok(()) => Reply::text("200 OK", "ok"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Reply::text("200 OK", "ok"),
            Err(e) => Reply::text("500 Internal Server Error", e.to_string()),
        },
        _ => Reply::text("404 Not Found", "not found"),
    }
}

/// The value of a query parameter, percent-decoded (`+` is a space); empty when absent.
fn query_param(query: &str, name: &str) -> String {
    let raw = query
        .split('&')
        .find_map(|kv| {
            let r = kv.strip_prefix(name)?;
            r.strip_prefix('=')
        })
        .unwrap_or("");
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b, hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `GET /diff?rev=REV`: the working model against its file at a git revision (empty `rev` means `HEAD`), as JSON:
/// `{"svg": marked picture, "text": change list, "count": number of changes}`. Hide, fold and view are the served ones.
fn get_diff(opts: &Options, rev: &str) -> Reply {
    let rev = if rev.trim().is_empty() {
        "HEAD"
    } else {
        rev.trim()
    };
    let result = (|| {
        let old = diff::load_at_rev(rev, &opts.model)?;
        let new = edits::load_model(&opts.model, None, false)?;
        let (old, new) = diff::narrow(&old, &new, &opts.hide, &opts.fold)?;
        let (_, placed, d) = diff::layout_marked(&old, &new, &opts.view, new.start_orientation())?;
        Ok::<_, RenderError>(serde_json::json!({
            "svg": svg::render(&placed),
            "text": d.text(),
            "count": d.count(),
            "rev": rev,
        }))
    })();
    match result {
        Ok(v) => Reply(
            "200 OK",
            "application/json; charset=utf-8",
            v.to_string().into_bytes(),
        ),
        Err(e) => failure(&e),
    }
}

/// Render the whole page from the files on disk.
fn page(opts: &Options, token: &str) -> Result<String, RenderError> {
    let model = edits::load_model(&opts.model, None, false)?;
    let problems = validate::validate(&model);
    if !problems.is_empty() {
        return Err(RenderError::Invalid(problems));
    }
    let model = select::hide(&model, &opts.hide)?;
    let model = fold::fold(&model, &opts.fold)?;
    let placed = layout::layout(&model, &opts.view)?;
    let svg_text = svg::render(&placed);
    let page = html::page_with(&model, &placed, &svg_text, opts.documents, Some(token));
    merge::clear_backup(&opts.model);
    let stamp = format!(
        "<script>window.VER={};</script></body>",
        json_str(&version(opts))
    );
    Ok(page.replacen("</body>", &stamp, 1))
}

fn json_str(text: &str) -> String {
    serde_json::Value::String(text.to_owned()).to_string()
}

/// A fingerprint of everything a render reads: the model text and the name, size and time of every file beside it
/// (examples, attachments, the edits file). The page polls it and offers a refresh when it changes.
fn version(opts: &Options) -> String {
    let text = std::fs::read_to_string(&opts.model).unwrap_or_default();
    let mut seen = vec![text];
    if let Some(mut dir) = opts.model.parent() {
        // A bare file name has the parent "", which `read_dir` refuses.
        if dir.as_os_str().is_empty() {
            dir = Path::new(".");
        }
        let mut stack = vec![(dir.to_path_buf(), 0_u8)];
        while let Some((d, depth)) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in entries.flatten() {
                let Ok(meta) = e.metadata() else { continue };
                if meta.is_dir() {
                    if depth < 3 && seen.len() < 4000 {
                        stack.push((e.path(), depth + 1));
                    }
                } else {
                    let stamp = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |t| t.as_nanos());
                    seen.push(format!("{}:{}:{stamp}", e.path().display(), meta.len()));
                }
            }
        }
    }
    seen[1..].sort_unstable();
    html::checksum(&seen.join("\n"))
}

/// Apply one structural edit (JSON, see [`patch::Op`]) to the model's text; the result must pass the same check as
/// a pasted YAML, otherwise the file stays unchanged.
fn post_patch(path: &Path, body: &[u8]) -> Reply {
    let op: patch::Op = match serde_json::from_slice(body) {
        Ok(o) => o,
        Err(e) => return Reply::text("422 Unprocessable Entity", format!("edit: {e}")),
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => return Reply::text("500 Internal Server Error", e.to_string()),
    };
    match patch::apply(&text, &op) {
        Ok(new) => {
            let reply = put_model(path, new.as_bytes());
            if let (patch::Op::Rename { id, to }, true) = (&op, reply.0.starts_with("200")) {
                rename_in_sidecar(&sidecar(path), id, to);
            }
            reply
        }
        Err(e) => Reply::text("422 Unprocessable Entity", e.to_string()),
    }
}

/// Keep the edits file in step with a renamed id (boxes by key, lines as `from>to`).
fn rename_in_sidecar(file: &Path, old: &str, new: &str) {
    let Ok(text) = std::fs::read_to_string(file) else {
        return;
    };
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let re = |k: &str| {
        k.split('>')
            .map(|p| if p == old { new } else { p })
            .collect::<Vec<_>>()
            .join(">")
    };
    if let Some(top) = v.as_object_mut() {
        for bucket in ["nodes", "divisions", "groups", "edges"] {
            if let Some(m) = top.get_mut(bucket).and_then(|b| b.as_object_mut()) {
                let moved: serde_json::Map<String, serde_json::Value> = std::mem::take(m)
                    .into_iter()
                    .map(|(k, x)| (re(&k), x))
                    .collect();
                *m = moved;
            }
        }
    }
    if let Ok(out) = serde_json::to_string_pretty(&v) {
        write_atomic(file, out.as_bytes()).unwrap_or_default();
    }
}

/// The status for a refused or failed write: I/O is the server's fault, anything else the text's.
fn failure(e: &RenderError) -> Reply {
    let status = if matches!(e, RenderError::Io(..)) {
        "500 Internal Server Error"
    } else {
        "422 Unprocessable Entity"
    };
    let msg = if let RenderError::Invalid(problems) = e {
        let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
        format!("{} problem(s):\n{}", lines.len(), lines.join("\n"))
    } else {
        e.to_string()
    };
    Reply::text(status, msg)
}

/// Check new YAML where it will live (relative attachments resolve there), then replace the model file.
fn put_model(path: &Path, body: &[u8]) -> Reply {
    let Ok(text) = std::str::from_utf8(body) else {
        return Reply::text("422 Unprocessable Entity", "not UTF-8");
    };
    let before = std::fs::read_to_string(path).ok();
    match merge::write_checked(path, text) {
        Ok(()) => {
            if let Some(b) = before.filter(|b| b != text) {
                record(b);
            }
            Reply::text("200 OK", "ok")
        }
        Err(e) => failure(&e),
    }
}

/// The model texts before each save (`undo`) and the ones undone (`redo`), newest last. In memory: they last as long
/// as the server and hold at most [`HISTORY`] steps.
static UNDO: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static REDO: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
const HISTORY: usize = 50;

/// Remember the text a save replaced; a new save ends the redo line.
fn record(before: String) {
    if let Ok(mut u) = UNDO.lock() {
        u.push(before);
        if u.len() > HISTORY {
            u.remove(0);
        }
    }
    if let Ok(mut r) = REDO.lock() {
        r.clear();
    }
}

/// Go one step back (`undo`) or forward (`redo`) in the saved texts.
fn step_history(path: &Path, undo: bool) -> Reply {
    let (from, to) = if undo { (&UNDO, &REDO) } else { (&REDO, &UNDO) };
    let Some(text) = from.lock().ok().and_then(|mut v| v.pop()) else {
        return Reply::text(
            "409 Conflict",
            if undo {
                "nothing to undo"
            } else {
                "nothing to redo"
            },
        );
    };
    let now = std::fs::read_to_string(path).unwrap_or_default();
    match merge::write_checked(path, &text) {
        Ok(()) => {
            if let Ok(mut v) = to.lock() {
                v.push(now);
            }
            Reply::text("200 OK", "ok")
        }
        Err(e) => {
            if let Ok(mut v) = from.lock() {
                v.push(text);
            }
            failure(&e)
        }
    }
}

/// The page's edits (JSON, see [`edits::Edits`]) become line patches of the YAML; added files go to
/// `<model>-files/`. Nothing changes when the result is refused.
fn put_edits(opts: &Options, body: &[u8]) -> Reply {
    let Ok(text) = std::str::from_utf8(body) else {
        return Reply::text("422 Unprocessable Entity", "not UTF-8");
    };
    let before = std::fs::read_to_string(&opts.model).ok().map(|text| {
        let files = merge::existing_files(&opts.model, &text);
        (text, files)
    });
    match edits::Edits::parse(text).and_then(|e| merge::apply_edits(&opts.model, &e)) {
        Ok(()) => {
            if let Some((b, files)) = before
                && std::fs::read_to_string(&opts.model).is_ok_and(|now| now != b)
            {
                // A removed attachment deletes its file, so no saved text from before can come back.
                if files.iter().all(|f| f.is_file()) {
                    record(b);
                } else {
                    forget_history();
                }
            }
            Reply::text("200 OK", "ok")
        }
        Err(e) => failure(&e),
    }
}

/// Drop every undo and redo step.
fn forget_history() {
    for history in [&UNDO, &REDO] {
        if let Ok(mut h) = history.lock() {
            h.clear();
        }
    }
}

/// The page shown when the files on disk do not render: the error, the YAML to fix, and a way to drop the edits.
fn error_page(opts: &Options, token: &str, error: &RenderError) -> String {
    let mut msg = error.to_string();
    if let RenderError::Invalid(problems) = error {
        for p in problems {
            msg.push_str("\n  ");
            msg.push_str(&p.to_string());
        }
    }
    let yaml = std::fs::read_to_string(&opts.model).unwrap_or_default();
    let tok = serde_json::Value::String(token.to_owned()).to_string();
    format!(
        "<!doctype html><html lang=\"uk\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Помилка моделі</title>\
<style>body{{font:16px system-ui;margin:16px;max-width:1100px}}pre{{white-space:pre-wrap;background:#FDECEA;border:1px solid #B42318;padding:8px}}\
textarea{{width:100%;min-height:50vh;font:14px ui-monospace,monospace}}button{{font:inherit;min-height:44px;margin:8px 8px 0 0}}</style></head><body>\
<h1>Модель не показується</h1><pre role=\"alert\">{}</pre>\
<p>Виправте YAML тут і збережіть, або видаліть файл правок, якщо проблема в ньому.</p>\
<textarea id=\"y\" aria-label=\"YAML моделі\">{}</textarea><div><button type=\"button\" id=\"s\">Перевірити й зберегти YAML</button>\
<button type=\"button\" id=\"d\">Видалити файл правок</button></div><pre id=\"m\" hidden></pre>\
<script>const T={tok};const m=document.getElementById(\"m\");\
async function call(method,path,body){{const r=await fetch(path+\"?t=\"+T,{{method,body}});const t=await r.text();if(r.ok){{location.reload()}}else{{m.hidden=false;m.textContent=t}}}}\
document.getElementById(\"s\").onclick=()=>call(\"PUT\",\"/model\",document.getElementById(\"y\").value);\
document.getElementById(\"d\").onclick=()=>call(\"DELETE\",\"/edits\");\
const V0={ver};setInterval(async()=>{{try{{const r=await fetch(\"/version?t=\"+T);if(r.ok&&(await r.text())!==V0)location.reload()}}catch(e){{}}}},2500);</script></body></html>\n",
        esc(&msg),
        esc(&yaml),
        ver = json_str(&version(opts))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(model: PathBuf) -> Options {
        Options {
            model,
            view: "full".to_owned(),
            hide: Vec::new(),
            fold: Vec::new(),
            documents: Documents::All,
            port: 0,
        }
    }

    #[test]
    fn the_page_carries_a_version_that_changes_with_the_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let model = dir.path().join("model.yaml");
        let fixture =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pipeline");
        let yaml = std::fs::read_to_string(fixture.join("model.diagram.yaml")).expect("fixture");
        std::fs::write(&model, &yaml).expect("write model");
        std::fs::create_dir_all(dir.path().join("examples")).expect("examples dir");
        for e in std::fs::read_dir(fixture.join("examples")).expect("fixture examples") {
            let e = e.expect("entry");
            std::fs::copy(e.path(), dir.path().join("examples").join(e.file_name())).expect("copy");
        }
        let o = opts(model.clone());
        let v1 = version(&o);
        assert_eq!(v1, version(&o), "stable while nothing changes");
        let first = page(&o, "tok").expect("renders");
        assert!(first.contains(&format!("window.VER={};", json_str(&v1))));
        std::fs::write(&model, yaml.replacen("Weekly digest", "Weekly digest 2", 1))
            .expect("edit model");
        assert_ne!(v1, version(&o), "a changed YAML changes the version");
        std::fs::write(dir.path().join("note.txt"), "x").expect("add file");
        let v2 = version(&o);
        std::fs::write(dir.path().join("note.txt"), "xyz").expect("change file");
        assert_ne!(
            v2,
            version(&o),
            "a changed neighbour file changes the version"
        );
    }
}
