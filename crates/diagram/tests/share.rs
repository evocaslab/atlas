//! `evocaslab-atlas-diagram share` end to end: the real binary and real sockets; one page, read-only, with security headers.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.child.kill().unwrap_or_default();
        self.child.wait().unwrap_or_default();
    }
}

fn fixtures() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn start(dir: &std::path::Path) -> Server {
    let model = dir.join("model.yaml");
    std::fs::copy(fixtures().join("model.diagram.yaml"), &model).unwrap();
    let examples = dir.join("examples");
    std::fs::create_dir_all(&examples).unwrap();
    for f in std::fs::read_dir(fixtures().join("examples")).unwrap() {
        let f = f.unwrap();
        std::fs::copy(f.path(), examples.join(f.file_name())).unwrap();
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .arg("share")
        .arg(&model)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let rest = line.trim().strip_prefix("http://127.0.0.1:").unwrap();
    let port = rest.strip_suffix('/').unwrap().parse().unwrap();
    Server { child, port }
}

fn request(s: &Server, method: &str, path: &str) -> (String, String, String) {
    let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    write!(c, "{method} {path} HTTP/1.1\r\nHost: anything\r\n\r\n").unwrap();
    let mut out = Vec::new();
    c.read_to_end(&mut out).unwrap();
    let text = String::from_utf8_lossy(&out).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let (status, headers) = head.split_once("\r\n").unwrap();
    (status.to_owned(), headers.to_owned(), body.to_owned())
}

#[test]
fn tailscale_refuses_a_bind_other_than_loopback() {
    let dir = tempfile::tempdir().unwrap();
    // An empty PATH: no real `tailscale` may run, whatever the command does.
    let out = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .arg("share")
        .arg(fixtures().join("model.diagram.yaml"))
        .args(["--tailscale", "--bind", "0.0.0.0", "--for", "1"])
        .env("PATH", dir.path())
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        err.contains("--tailscale serves from loopback; drop --bind"),
        "{err}"
    );
}

#[test]
fn a_request_head_over_the_limit_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());

    let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    // One byte over 16 KiB, no end of head, and the write half stays open.
    c.write_all(&vec![b'a'; 16 * 1024 + 1]).unwrap();
    // Shorter than the server's own read timeout of 5 s, which would close the connection anyway.
    c.set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    let mut out = Vec::new();
    assert_eq!(c.read_to_end(&mut out).unwrap(), 0);
    assert!(request(&s, "GET", "/").0.contains("200"));
}

#[test]
fn serves_only_the_one_page_read_only_with_security_headers() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());

    for path in ["/", "/index.html"] {
        let (status, headers, body) = request(&s, "GET", path);
        assert!(status.contains("200"), "{status}");
        assert!(body.contains("<svg") && body.contains("Content-Security-Policy"));
        assert!(
            body.contains("const SERVER=null"),
            "no write server in the page"
        );
        for h in [
            "X-Content-Type-Options: nosniff",
            "Referrer-Policy: no-referrer",
            "Cache-Control: no-store",
        ] {
            assert!(headers.contains(h), "{h} missing in {headers}");
        }
    }
    let (status, _, body) = request(&s, "HEAD", "/");
    assert!(status.contains("200") && body.is_empty());

    for path in ["/x", "/model", "/version", "/../model.yaml", "/edits"] {
        assert!(request(&s, "GET", path).0.contains("404"), "{path}");
    }
    for method in ["POST", "PUT", "DELETE"] {
        let (status, headers, _) = request(&s, method, "/");
        assert!(status.contains("405"), "{method}: {status}");
        assert!(headers.contains("Allow: GET, HEAD"));
    }
    let yaml = std::fs::read_to_string(dir.path().join("model.yaml")).unwrap();
    let orig = std::fs::read_to_string(fixtures().join("model.diagram.yaml")).unwrap();
    assert_eq!(yaml, orig, "the model on disk is untouched");
}
