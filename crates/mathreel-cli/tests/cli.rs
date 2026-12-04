use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn exe() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mathreel"))
}

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mathreel-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

const SCRIPT: &str = "c = circle(1, color=teal, fill=[blue, purple])\nt = tex(\"\\frac{a}{b}\", right_of=c)\ncreate(c)\nwrite(t)\nrotate(c, 90)";

fn script_file(name: &str) -> PathBuf {
    let p = tmp(name);
    std::fs::write(&p, SCRIPT).unwrap();
    p
}

#[test]
fn parallel_render_matches_single_thread() {
    let src = script_file("par.reel");
    for (fmt, ext) in [("gif", "gif"), ("apng", "png")] {
        let a = tmp(&format!("a.{ext}"));
        let b = tmp(&format!("b.{ext}"));
        let ok = exe().args(["render", src.to_str().unwrap(), "-o", a.to_str().unwrap(), "--format", fmt, "--res", "120", "-q"]).status().unwrap();
        assert!(ok.success());
        let ok = exe()
            .env("MATHREEL_THREADS", "1")
            .args(["render", src.to_str().unwrap(), "-o", b.to_str().unwrap(), "--format", fmt, "--res", "120", "-q"])
            .status()
            .unwrap();
        assert!(ok.success());
        assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap(), "{fmt} differs");
    }
}

#[test]
fn frames_are_numbered_pngs() {
    let src = script_file("frames.reel");
    let dir = tmp("frames");
    let out = exe()
        .args(["render", src.to_str().unwrap(), "--format", "frames", "-o", dir.to_str().unwrap(), "--res", "64", "--fps", "10", "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let j = String::from_utf8(out.stdout).unwrap();
    let n: usize = std::fs::read_dir(&dir).unwrap().count();
    assert!(j.contains(&format!("\"frames\":{n}")), "{j}");
    assert!(dir.join("frame_00000.png").exists());
}

#[test]
fn script_errors_exit_1_with_json() {
    let p = tmp("bad.reel");
    std::fs::write(&p, "c = circle(1)\nplay(fadein(c))").unwrap();
    let out = exe().args(["check", p.to_str().unwrap(), "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let j = String::from_utf8(out.stdout).unwrap();
    assert!(j.contains("\"line\":2") && j.contains("fade_in"), "{j}");
}

#[test]
fn usage_errors_exit_2() {
    let out = exe().args(["render"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = exe().args(["frobnicate"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn stdin_script_and_inspect() {
    let mut child = exe().args(["inspect", "-", "--at", "3", "--json"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(SCRIPT.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let j = String::from_utf8(out.stdout).unwrap();
    assert!(j.contains("\"name\":\"c\"") && j.contains("\"name\":\"t\""), "{j}");
}

#[test]
fn mcp_lists_five_tools_and_renders_a_preview() {
    let mut child = exe().arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let req = format!(
        "{}\n{}\n{}\n",
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"preview","arguments":{"script":"c = circle(1)\ncreate(c)"}}}"#
    );
    child.stdin.take().unwrap().write_all(req.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert_eq!(lines[1].matches("\"inputSchema\"").count(), 5);
    assert!(lines[2].contains("\"type\":\"image\"") && lines[2].contains("image/png"));
}
