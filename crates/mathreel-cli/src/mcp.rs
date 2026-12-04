//! Model Context Protocol server over stdio (JSON-RPC 2.0, one message per line).

use mathreel::api::{self, Format};
use mathreel::color::ThemeKind;
use mathreel::json::Json;
use mathreel::lang::Options;
use mathreel::scene::Aspect;
use std::io::{BufRead, Write};
use std::process::ExitCode;

const PROTOCOL: &str = "2024-11-05";

fn tools() -> Json {
    let script = || Json::obj(vec![("type", Json::str("string")), ("description", Json::str("Scene script (see the spec tool)"))]);
    let opts = |extra: Vec<(&str, Json)>| {
        let mut props = vec![
            ("script", script()),
            ("path", Json::obj(vec![("type", Json::str("string")), ("description", Json::str("Read the script from this file instead"))])),
            ("theme", Json::obj(vec![("type", Json::str("string")), ("enum", Json::Arr(vec![Json::str("dark"), Json::str("light")]))])),
            ("aspect", Json::obj(vec![("type", Json::str("string")), ("enum", Json::Arr(vec![Json::str("16:9"), Json::str("1:1"), Json::str("9:16")]))])),
        ];
        props.extend(extra);
        Json::obj(vec![("type", Json::str("object")), ("properties", Json::obj(props))])
    };
    let num = |d: &str| Json::obj(vec![("type", Json::str("number")), ("description", Json::str(d))]);
    let tool = |name: &str, desc: &str, schema: Json| Json::obj(vec![("name", Json::str(name)), ("description", Json::str(desc)), ("inputSchema", schema)]);
    Json::Arr(vec![
        tool(
            "spec",
            "The scene language reference (read this first). Returns about 600 tokens of text.",
            Json::obj(vec![("type", Json::str("object")), ("properties", Json::obj(vec![]))]),
        ),
        tool(
            "render",
            "Render a script to a file: gif, apng, png (last frame or at=), svg, html, mp4 (needs ffmpeg). Returns the output path and size.",
            opts(vec![
                ("output", Json::obj(vec![("type", Json::str("string")), ("description", Json::str("Output file path; the extension picks the format"))])),
                (
                    "format",
                    Json::obj(vec![
                        ("type", Json::str("string")),
                        ("enum", Json::Arr(["gif", "apng", "png", "svg", "html", "mp4"].iter().map(|s| Json::str(*s)).collect())),
                    ]),
                ),
                ("res", num("Short side in pixels (default depends on format)")),
                ("at", num("Time in seconds for png")),
            ]),
        ),
        tool(
            "preview",
            "Look at the animation: a contact sheet of key moments (default) or one frame at time 'at', returned as a PNG image.",
            opts(vec![("at", num("Time in seconds for a single frame")), ("res", num("Thumbnail short side in pixels (default 216)"))]),
        ),
        tool("inspect", "List what is on screen at time 'at': names, kinds, positions, colours, text, and values.", opts(vec![("at", num("Time in seconds"))])),
        tool("lint", "Check a script: errors with line, column and hint; overlapping text, off-frame objects, small or brief text.", opts(vec![])),
    ])
}

fn text_result(s: String, is_error: bool) -> Json {
    Json::obj(vec![("content", Json::Arr(vec![Json::obj(vec![("type", Json::str("text")), ("text", Json::str(s))])])), ("isError", Json::Bool(is_error))])
}

fn image_result(png: &[u8], caption: String) -> Json {
    Json::obj(vec![
        (
            "content",
            Json::Arr(vec![
                Json::obj(vec![("type", Json::str("image")), ("data", Json::str(base64(png))), ("mimeType", Json::str("image/png"))]),
                Json::obj(vec![("type", Json::str("text")), ("text", Json::str(caption))]),
            ]),
        ),
        ("isError", Json::Bool(false)),
    ])
}

pub fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

fn get_str<'a>(a: &'a Json, k: &str) -> Option<&'a str> {
    a.get(k).and_then(|v| v.as_str())
}

fn call_tool(name: &str, args: &Json) -> Json {
    if name == "spec" {
        return text_result(mathreel::SPEC.to_string(), false);
    }
    let src = match (get_str(args, "script"), get_str(args, "path")) {
        (Some(s), _) => s.to_string(),
        (None, Some(p)) => match std::fs::read_to_string(p) {
            Ok(s) => s,
            Err(e) => return text_result(format!("cannot read '{p}': {e}"), true),
        },
        _ => return text_result("give the scene as 'script' (text) or 'path' (file)".into(), true),
    };
    let theme = match get_str(args, "theme") {
        Some("light") => Some(ThemeKind::Light),
        Some("dark") => Some(ThemeKind::Dark),
        _ => None,
    };
    let aspect = get_str(args, "aspect").and_then(Aspect::parse);
    let opts = Options { theme, aspect, fps: None };
    let scene = match api::build(&src, &opts) {
        Ok(s) => s,
        Err(e) => return text_result(e.report(&src), true),
    };
    let at = args.get("at").and_then(|v| v.as_f64());
    let res = args.get("res").and_then(|v| v.as_f64()).map(|r| r.clamp(32.0, 2160.0) as u32);
    match name {
        "lint" => {
            let issues = api::lint(&scene);
            let mut out = format!("compiled: {:.2}s, {} steps\n", scene.duration, scene.marks.len());
            if issues.is_empty() {
                out.push_str("no issues");
            }
            for i in &issues {
                out.push_str(&i.text());
                out.push('\n');
            }
            text_result(out, false)
        }
        "inspect" => {
            let j = api::inspect(&scene, at.unwrap_or(scene.duration));
            text_result(api::inspect_text(&j), false)
        }
        "preview" => match at {
            Some(t) => image_result(&api::png_at(&scene, t, res.unwrap_or(360)), format!("frame at t={t:.2}s of {:.2}s", scene.duration)),
            None => {
                let times = api::preview_times(&scene, 12);
                let labels: Vec<String> = times.iter().enumerate().map(|(i, (t, l))| format!("{}: t={t:.2}s {l}", i + 1)).collect();
                image_result(&api::contact_sheet(&scene, res.unwrap_or(216), 4, 12), format!("{:.2}s total. {}", scene.duration, labels.join("; ")))
            }
        },
        "render" => {
            let output = get_str(args, "output").map(|s| s.to_string());
            let fmt = match (get_str(args, "format"), &output) {
                (Some(f), _) => Format::parse(f),
                (None, Some(o)) => Format::from_path(o),
                _ => Some(Format::Gif),
            };
            let Some(fmt) = fmt else { return text_result("unknown format; use gif, apng, png, svg, html or mp4".into(), true) };
            let Some(out) = output else { return text_result("give 'output', the file path to write".into(), true) };
            let res = res.unwrap_or(fmt.default_res());
            let bytes: Result<Vec<u8>, String> = match fmt {
                Format::Gif => Ok(api::gif(&scene, res, &mut |_, _| {})),
                Format::Apng => Ok(api::apng(&scene, res, &mut |_, _| {})),
                Format::Png => Ok(api::png_at(&scene, at.unwrap_or(scene.duration), res)),
                Format::Svg => Ok(api::svg(&scene, scene.fps.min(30.0)).into_bytes()),
                Format::Html => Ok(api::html(&scene, scene.fps.min(30.0), "mathreel").into_bytes()),
                Format::Mp4 | Format::Frames => {
                    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "mathreel".into());
                    return text_result(
                        format!(
                            "{} output is available from the command line: {exe} render <script> -o {out}",
                            if fmt == Format::Mp4 { "MP4" } else { "Frame" }
                        ),
                        true,
                    );
                }
            };
            match bytes {
                Ok(b) => match std::fs::write(&out, &b) {
                    Ok(()) => text_result(format!("wrote {out} ({} bytes, {:.2}s, {} frames)", b.len(), scene.duration, api::frame_times(&scene).len()), false),
                    Err(e) => text_result(format!("cannot write '{out}': {e}"), true),
                },
                Err(e) => text_result(e, true),
            }
        }
        other => text_result(format!("unknown tool '{other}'"), true),
    }
}

fn respond(out: &mut impl Write, id: &Json, result: Result<Json, (i64, String)>) {
    let msg = match result {
        Ok(r) => Json::obj(vec![("jsonrpc", Json::str("2.0")), ("id", id.clone()), ("result", r)]),
        Err((code, m)) => Json::obj(vec![
            ("jsonrpc", Json::str("2.0")),
            ("id", id.clone()),
            ("error", Json::obj(vec![("code", Json::num(code as f64)), ("message", Json::str(m))])),
        ]),
    };
    let _ = writeln!(out, "{}", msg);
    let _ = out.flush();
}

pub fn serve() -> ExitCode {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let msg = match Json::parse(&line) {
            Ok(m) => m,
            Err(e) => {
                respond(&mut stdout, &Json::Null, Err((-32700, format!("parse error: {e}"))));
                continue;
            }
        };
        let id = msg.get("id").cloned();
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let Some(id) = id else { continue }; // notifications need no reply
        let params = msg.get("params").cloned().unwrap_or(Json::Obj(vec![]));
        let result = match method {
            "initialize" => {
                let proto = params.get("protocolVersion").and_then(|v| v.as_str()).unwrap_or(PROTOCOL).to_string();
                Ok(Json::obj(vec![
                    ("protocolVersion", Json::str(proto)),
                    ("capabilities", Json::obj(vec![("tools", Json::obj(vec![]))])),
                    ("serverInfo", Json::obj(vec![("name", Json::str("mathreel")), ("version", Json::str(api::VERSION))])),
                    ("instructions", Json::str("Call spec once, write a script, check it with lint and preview, then render.")),
                ]))
            }
            "ping" => Ok(Json::obj(vec![])),
            "tools/list" => Ok(Json::obj(vec![("tools", tools())])),
            "tools/call" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(Json::Obj(vec![]));
                Ok(call_tool(name, &args))
            }
            other => Err((-32601, format!("method not found: {other}"))),
        };
        respond(&mut stdout, &id, result);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
    #[test]
    fn has_at_most_five_tools() {
        if let Json::Arr(t) = tools() {
            assert!(t.len() <= 5);
        } else {
            panic!()
        }
    }
}
