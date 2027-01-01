//! `evocaslab-atlas-diagram serve` end to end: the real binary, real sockets, a copy of the fixture in a temp folder.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

struct Server {
    child: Child,
    port: u16,
    token: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.child.kill().unwrap_or_default();
        self.child.wait().unwrap_or_default();
    }
}

fn copy_fixture(dir: &std::path::Path) -> std::path::PathBuf {
    let model = dir.join("model.yaml");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/model.diagram.yaml"),
        &model,
    )
    .unwrap();
    let examples = dir.join("examples");
    std::fs::create_dir_all(&examples).unwrap();
    for f in std::fs::read_dir(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/examples"),
    )
    .unwrap()
    {
        let f = f.unwrap();
        std::fs::copy(f.path(), examples.join(f.file_name())).unwrap();
    }
    model
}

fn start(dir: &std::path::Path) -> Server {
    let model = copy_fixture(dir);
    let mut child = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .args(["serve"])
        .arg(&model)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let rest = line.trim().strip_prefix("http://127.0.0.1:").unwrap();
    let (port, token) = rest.split_once("/?t=").unwrap();
    Server {
        port: port.parse().unwrap(),
        token: token.to_owned(),
        child,
    }
}

fn request(
    s: &Server,
    method: &str,
    path: &str,
    token: &str,
    host: &str,
    body: &str,
) -> (String, String) {
    let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    write!(
        c,
        "{method} {path}?t={token} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut out = Vec::new();
    c.read_to_end(&mut out).unwrap();
    let text = String::from_utf8_lossy(&out).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    (head.lines().next().unwrap().to_owned(), body.to_owned())
}

fn call(s: &Server, method: &str, path: &str, body: &str) -> (String, String) {
    let host = format!("127.0.0.1:{}", s.port);
    request(s, method, path, &s.token, &host, body)
}

#[test]
fn a_body_over_the_limit_is_dropped_before_it_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());

    let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    // One byte over 24 MiB is announced and none of it is sent.
    write!(
        c,
        "PUT /model?t={} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: {}\r\n\r\n",
        s.token,
        s.port,
        24 * 1024 * 1024 + 1
    )
    .unwrap();
    // Shorter than the server's own read timeout of 10 s, which would close the connection anyway.
    c.set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    let mut out = Vec::new();
    assert_eq!(c.read_to_end(&mut out).unwrap(), 0);
    assert!(call(&s, "GET", "/", "").0.contains("200"));
}

#[test]
fn serves_the_page_and_saves_yaml_and_edits_safely() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());

    let (status, page) = call(&s, "GET", "/", "");
    assert!(status.contains("200"), "{status}");
    assert!(
        page.contains("const SERVER=\"") && page.contains("<svg"),
        "{}",
        page.split("<pre role")
            .nth(1)
            .unwrap_or("")
            .chars()
            .take(300)
            .collect::<String>()
    );

    // Wrong token and a foreign Host header are refused.
    assert!(
        request(&s, "GET", "/", "nope", &format!("127.0.0.1:{}", s.port), "")
            .0
            .contains("403")
    );
    assert!(
        request(&s, "GET", "/", &s.token, "evil.example", "")
            .0
            .contains("403")
    );

    // Broken YAML is refused and the file on disk is unchanged.
    let before = std::fs::read_to_string(dir.path().join("model.yaml")).unwrap();
    let (status, why) = call(&s, "PUT", "/model", "title: [unclosed");
    assert!(status.contains("422"), "{status} {why}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("model.yaml")).unwrap(),
        before
    );

    // Good YAML (a changed title) is saved and the next page shows it.
    let changed = before.replacen("title:", "title: \"Renamed pipeline\" #", 1);
    let (status, why) = call(&s, "PUT", "/model", &changed);
    assert!(status.contains("200"), "{status} {why}");
    assert!(call(&s, "GET", "/", "").1.contains("Renamed pipeline"));

    // Edits are checked and written into the YAML as line patches; no sidecar appears.
    let (status, _) = call(&s, "PUT", "/edits", r#"{"nodes":{"ghost":{"label":"x"}}}"#);
    assert!(status.contains("422"));
    let (status, why) = call(&s, "PUT", "/edits", r#"{"title":"Edited title"}"#);
    assert!(status.contains("200"), "{status} {why}");
    assert!(!dir.path().join("model.edits.json").exists());
    let yaml = std::fs::read_to_string(dir.path().join("model.yaml")).unwrap();
    assert!(yaml.contains("title: \"Edited title\""), "{yaml}");
    assert!(call(&s, "GET", "/", "").1.contains("Edited title"));
    assert!(call(&s, "DELETE", "/edits", "").0.contains("200"));
    assert!(!dir.path().join("model.yaml.check.yaml").exists());
}

#[test]
fn structural_edits_patch_lines_and_refuse_what_breaks_the_model() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    let path = dir.path().join("model.yaml");
    let before = std::fs::read_to_string(&path).unwrap();

    // Add a box with a source, connect it, and the page shows it; comments stay.
    let add = r#"{"op":"add","section":"nodes","fields":{"id":"newdoc","kind":"document","role":"collector","label":"New report","sources":["wh"]}}"#;
    let (status, why) = call(&s, "POST", "/patch", add);
    assert!(status.contains("200"), "{status} {why}");
    let (status, why) = call(
        &s,
        "POST",
        "/patch",
        r#"{"op":"connect","from":"newdoc","to":"engine","label":"new link"}"#,
    );
    assert!(status.contains("200"), "{status} {why}");
    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("newdoc") && after.contains("new link"));
    assert_eq!(after.lines().next(), before.lines().next());
    assert!(call(&s, "GET", "/", "").1.contains("New report"));

    // A box with no source is refused by the validation; the file stays.
    let same = std::fs::read_to_string(&path).unwrap();
    let bad = r#"{"op":"add","section":"nodes","fields":{"id":"nosrc","kind":"document","role":"collector","label":"No source"}}"#;
    let (status, why) = call(&s, "POST", "/patch", bad);
    assert!(
        status.contains("422") && why.contains("nosrc"),
        "{status} {why}"
    );
    // Moving into a container that does not exist is refused too.
    let (status, _) = call(
        &s,
        "POST",
        "/patch",
        r#"{"op":"move","id":"newdoc","group":"nope"}"#,
    );
    assert!(status.contains("422"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), same);

    // Delete takes the box and its lines.
    let (status, why) = call(&s, "POST", "/patch", r#"{"op":"delete","id":"newdoc"}"#);
    assert!(status.contains("200"), "{status} {why}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    assert!(
        call(&s, "POST", "/patch", r#"{"op":"explode"}"#)
            .0
            .contains("422")
    );
}

/// An upload over the 4 MB limit is refused by name before any file is stored.
#[test]
fn an_upload_over_the_limit_is_refused_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    let model = dir.path().join("model.yaml");
    let before = std::fs::read_to_string(&model).unwrap();
    let id = first_node_id(&before);

    // 5 592 408 base64 characters decode to 4 MiB and two bytes.
    let data = "A".repeat(5_592_408);
    let body = format!(
        r#"{{"nodes":{{"{id}":{{"add_attachments":[{{"name":"big.bin","data":"{data}"}}]}}}}}}"#
    );
    let (status, why) = call(&s, "PUT", "/edits", &body);
    assert!(status.contains("422"), "{status} {why}");
    assert!(why.contains("file `big.bin` is larger than 4 MB"), "{why}");
    assert!(!dir.path().join("model-files").exists());
    assert_eq!(std::fs::read_to_string(&model).unwrap(), before);
}

/// A model that does not parse still answers with a page that shows why and lets it be fixed.
#[test]
fn an_invalid_model_is_served_as_the_recovery_editor() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    std::fs::write(dir.path().join("model.yaml"), "title: [broken\n").unwrap();

    let (status, page) = call(&s, "GET", "/", "");
    assert!(status.contains("200"), "{status}");
    assert!(page.contains("<pre role=\"alert\">"), "{page}");
    assert!(
        page.contains("<textarea id=\"y\"") && page.contains("title: [broken"),
        "{page}"
    );
}

fn first_node_id(yaml: &str) -> String {
    let nodes = yaml.split("\nnodes:").nth(1).unwrap();
    let line = nodes
        .lines()
        .find(|l| l.contains("id:") && !l.contains("kind: source"))
        .unwrap();
    let rest = line.split("id:").nth(1).unwrap();
    rest.split(',')
        .next()
        .unwrap()
        .trim()
        .trim_matches('"')
        .to_owned()
}

#[test]
fn a_label_edit_changes_one_yaml_line_and_an_upload_lands_beside_the_model() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    let model = dir.path().join("model.yaml");
    let before = std::fs::read_to_string(&model).unwrap();
    let id = first_node_id(&before);

    let body = format!(r#"{{"nodes":{{"{id}":{{"label":"New label"}}}}}}"#);
    let (status, why) = call(&s, "PUT", "/edits", &body);
    assert!(status.contains("200"), "{status} {why}");
    let after = std::fs::read_to_string(&model).unwrap();
    let changed: Vec<_> = before
        .lines()
        .zip(after.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(before.lines().count(), after.lines().count());
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert!(changed[0].1.contains("label: \"New label\""), "{changed:?}");
    assert!(!dir.path().join("model.edits.json").exists());

    // "hello" as base64, twice: the second gets a numbered name; the YAML names both, relative.
    let up = format!(
        r#"{{"nodes":{{"{id}":{{"add_attachments":[{{"name":"my note.txt","data":"aGVsbG8=","detail":"d"}},{{"name":"my note.txt","data":"aGVsbG8="}}]}}}}}}"#
    );
    let (status, why) = call(&s, "PUT", "/edits", &up);
    assert!(status.contains("200"), "{status} {why}");
    let files = dir.path().join("model-files");
    assert_eq!(std::fs::read(files.join("my_note.txt")).unwrap(), b"hello");
    assert!(files.join("my_note-2.txt").is_file());
    let yaml = std::fs::read_to_string(&model).unwrap();
    assert!(yaml.contains("file: \"model-files/my_note.txt\""), "{yaml}");
    assert!(!yaml.contains("aGVsbG8"));
    let page = call(&s, "GET", "/", "").1;
    assert!(page.contains("my note.txt") && page.contains("data:text/plain;base64,aGVsbG8="));

    // Removing one deletes its entry and, as nothing else uses it, its file.
    let drop = format!(r#"{{"nodes":{{"{id}":{{"drop_attachments":["my note.txt"]}}}}}}"#);
    let (status, why) = call(&s, "PUT", "/edits", &drop);
    assert!(status.contains("200"), "{status} {why}");
    assert!(!files.join("my_note.txt").exists());
    assert!(!files.join("my_note-2.txt").exists());

    // A refused result leaves no stray file behind.
    let bad = r#"{"nodes":{"ghost":{"add_attachments":[{"name":"z.txt","data":"aGVsbG8="}]}}}"#;
    assert!(call(&s, "PUT", "/edits", bad).0.contains("422"));
    assert!(!files.join("z.txt").exists());
}

#[test]
fn an_old_edits_file_is_merged_into_the_yaml_when_serve_starts() {
    let dir = tempfile::tempdir().unwrap();
    let model = copy_fixture(dir.path());
    let id = first_node_id(&std::fs::read_to_string(&model).unwrap());
    std::fs::write(
        dir.path().join("model.edits.json"),
        format!(r#"{{"title":"From JSON","nodes":{{"{id}":{{"when":"щодня"}}}}}}"#),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .args(["serve"])
        .arg(&model)
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    child.kill().unwrap_or_default();
    child.wait().unwrap_or_default();
    assert!(line.starts_with("http://127.0.0.1:"), "{line}");
    let yaml = std::fs::read_to_string(&model).unwrap();
    assert!(
        yaml.contains("title: \"From JSON\"") && yaml.contains("when: \"щодня\""),
        "{yaml}"
    );
    assert!(!dir.path().join("model.edits.json").exists());
    assert!(dir.path().join("model.edits.json.bak").is_file());
}

#[test]
fn saved_page_edits_can_be_undone() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    let path = dir.path().join("model.yaml");
    let before = std::fs::read_to_string(&path).unwrap();
    let (status, why) = call(
        &s,
        "PUT",
        "/edits",
        r#"{"nodes":{"plan":{"label":"Other name"}}}"#,
    );
    assert!(status.contains("200"), "{status} {why}");
    assert_ne!(std::fs::read_to_string(&path).unwrap(), before);
    let (status, why) = call(&s, "POST", "/undo", "");
    assert!(status.contains("200"), "{status} {why}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

/// Only a save that deletes a file ends the history: a name that had no file before the save does not.
#[test]
fn undo_survives_a_text_that_names_a_file_that_was_never_there() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    for edit in [
        r#""detail":"kept in model-files/gone.txt""#,
        r#""label":"Other name""#,
    ] {
        let body = format!(r#"{{"nodes":{{"plan":{{{edit}}}}}}}"#);
        let (status, why) = call(&s, "PUT", "/edits", &body);
        assert!(status.contains("200"), "{status} {why}");
    }
    let (status, why) = call(&s, "POST", "/undo", "");
    assert!(status.contains("200"), "{status} {why}");
}

/// The removed file is deleted from disk, so undo must not offer a text that names it.
#[test]
fn undo_stops_at_a_save_that_deleted_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    for edit in [
        r#""add_attachments":[{"name":"note.txt","media":"text/plain","data":"aGk="}]"#,
        r#""drop_attachments":["note.txt"]"#,
    ] {
        let body = format!(r#"{{"nodes":{{"plan":{{{edit}}}}}}}"#);
        let (status, why) = call(&s, "PUT", "/edits", &body);
        assert!(status.contains("200"), "{status} {why}");
    }
    assert!(call(&s, "POST", "/undo", "").0.contains("409"));
}

#[test]
fn attachments_sent_for_a_source_are_refused_and_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    let path = dir.path().join("model.yaml");
    let before = std::fs::read_to_string(&path).unwrap();
    let (status, why) = call(
        &s,
        "PUT",
        "/edits",
        r#"{"divisions":{"wh":{"add_attachments":[{"name":"site","url":"https://example.com"}]}}}"#,
    );
    assert!(status.contains("422"), "{status} {why}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

#[test]
fn undo_and_redo_step_through_the_saved_texts() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    let path = dir.path().join("model.yaml");
    let before = std::fs::read_to_string(&path).unwrap();
    assert!(call(&s, "POST", "/undo", "").0.contains("409"));
    let (status, why) = call(
        &s,
        "POST",
        "/patch",
        r#"{"op":"title","value":"Other title"}"#,
    );
    assert!(status.contains("200"), "{status} {why}");
    let changed = std::fs::read_to_string(&path).unwrap();
    assert_ne!(changed, before);
    assert!(call(&s, "POST", "/undo", "").0.contains("200"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    assert!(call(&s, "POST", "/redo", "").0.contains("200"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), changed);
    assert!(call(&s, "POST", "/redo", "").0.contains("409"));
}

#[test]
fn a_failed_undo_or_redo_keeps_its_history_entry() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    let path = dir.path().join("model.yaml");
    let example = dir.path().join("examples/sales-sample.txt");
    let away = dir.path().join("examples/sales-sample.away");
    let before = std::fs::read_to_string(&path).unwrap();
    let (status, why) = call(
        &s,
        "POST",
        "/patch",
        r#"{"op":"title","value":"Other title"}"#,
    );
    assert!(status.contains("200"), "{status} {why}");
    let changed = std::fs::read_to_string(&path).unwrap();
    assert_ne!(changed, before);

    for (step, now, then) in [("/undo", &changed, &before), ("/redo", &before, &changed)] {
        // Both texts name this file, so neither can be written while it is gone.
        std::fs::rename(&example, &away).unwrap();
        let (status, why) = call(&s, "POST", step, "");
        assert!(
            !status.contains("200") && !status.contains("409"),
            "{step} with a missing file: {status} {why}"
        );
        assert_eq!(&std::fs::read_to_string(&path).unwrap(), now);

        std::fs::rename(&away, &example).unwrap();
        let (status, why) = call(&s, "POST", step, "");
        assert!(status.contains("200"), "{step} again: {status} {why}");
        assert_eq!(&std::fs::read_to_string(&path).unwrap(), then);
    }
}

#[test]
fn a_stalled_connection_does_not_block_other_requests() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    // Half a request head: the server waits for the rest (up to its read timeout).
    let mut stalled = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    stalled.write_all(b"GET / HTTP/1.1\r\nHost: 127.0").unwrap();
    let started = std::time::Instant::now();
    let (status, page) = call(&s, "GET", "/", "");
    assert!(status.contains("200"), "{status}");
    assert!(page.contains("<svg"));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(5),
        "second request waited for the stalled one"
    );
    drop(stalled);
}

fn clean_git_env(cmd: &mut Command) {
    // A hook (the gate) sets `GIT_DIR` and friends; the scratch repos must not see them.
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_COMMON_DIR",
        "GIT_PREFIX",
        "GIT_NAMESPACE",
    ] {
        cmd.env_remove(var);
    }
}

#[test]
fn diff_endpoint_marks_the_working_model_against_a_git_revision() {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let mut cmd = Command::new("git");
        clean_git_env(&mut cmd);
        let ok = cmd
            .arg("-C")
            .arg(dir.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    let model = copy_fixture(dir.path());
    git(&["add", "model.yaml"]);
    git(&["commit", "-q", "-m", "m"]);
    let yaml = std::fs::read_to_string(&model).unwrap();
    std::fs::write(
        &model,
        yaml.replacen("Ticket tracker (Excel)", "Ticket tracker 2 (Excel)", 1),
    )
    .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"));
    clean_git_env(&mut cmd);
    let mut child = cmd
        .arg("serve")
        .arg(&model)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let rest = line.trim().strip_prefix("http://127.0.0.1:").unwrap();
    let (port, token) = rest.split_once("/?t=").unwrap();
    let s = Server {
        port: port.parse().unwrap(),
        token: token.to_owned(),
        child,
    };

    let (_, page) = call(&s, "GET", "/", "");
    assert!(
        page.contains("GET /diff"),
        "the page carries the compare block"
    );

    let (status, body) = call(&s, "GET", "/diff", "");
    assert!(status.contains("200"), "{status} {body}");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["rev"], "HEAD");
    assert_eq!(v["count"], 1);
    assert!(
        v["text"]
            .as_str()
            .unwrap()
            .starts_with("~ node tracker: label")
    );
    assert!(v["svg"].as_str().unwrap().contains("diff-outline"));

    // The helper puts its token argument after `?t=`, so extra parameters ride along with it.
    let host = format!("127.0.0.1:{}", s.port);
    let with = |extra: &str| {
        request(
            &s,
            "GET",
            "/diff",
            &format!("{}&{extra}", s.token),
            &host,
            "",
        )
    };
    let (status, body) = with("rev=HEAD~5");
    assert!(status.contains("422"), "{status} {body}");
    let (status, _) = with("rev=--output%3Dx");
    assert!(status.contains("422"), "{status}");
    let (status, body) = with("rev=HEAD");
    assert!(
        status.contains("200") && body.contains("diff-outline"),
        "{status}"
    );
    let (status, _) = request(&s, "GET", "/diff", "wrong", &host, "");
    assert!(status.contains("403"), "{status}");
}

#[test]
fn a_request_head_over_the_limit_closes_the_connection() {
    let dir = tempfile::tempdir().unwrap();
    let s = start(dir.path());
    let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    // One byte over 64 KiB and no end of the head: without the limit the server would wait for the rest.
    let mut head = b"GET / HTTP/1.1\r\nX: ".to_vec();
    head.resize(64 * 1024 + 1, b'a');
    c.write_all(&head).unwrap();
    // Shorter than the server's own read timeout of 10 s.
    c.set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    let mut out = Vec::new();
    assert_eq!(c.read_to_end(&mut out).unwrap(), 0);
    assert!(call(&s, "GET", "/", "").0.contains("200"));
}
