//! Command-line interface.

mod mcp;
mod par;

use mathreel::api::{self, Format};
use mathreel::color::ThemeKind;
use mathreel::encode::gif::{GifWriter, Palette};
use mathreel::encode::ApngWriter;
use mathreel::json::Json;
use mathreel::lang::{Options, ScriptError};
use mathreel::scene::{Aspect, Scene};
use std::io::{Read, Write};
use std::process::ExitCode;
use std::time::Instant;

const HELP: &str = "mathreel - math explainer animations from a short script

USAGE:
  mathreel render <script> [-o out.gif] [--format gif|apng|png|frames|svg|html|mp4]
                           [--res N] [--fps N] [--theme dark|light] [--aspect 16:9|1:1|9:16]
  mathreel frame <script> --at <seconds> [-o out.png] [--res N]
  mathreel preview <script> [-o sheet.png] [--res 216] [--cols 4] [--max 12]
  mathreel inspect <script> --at <seconds>
  mathreel lint <script>
  mathreel check <script>
  mathreel tex \"<formula>\" [-o out.png] [--size 96]
  mathreel spec
  mathreel mcp

<script> may be '-' to read from stdin. Add --json to any command for machine-readable output.
Exit codes: 0 ok, 1 script error or lint warnings, 2 usage error, 3 file or encoder error.
";

struct Cli {
    cmd: String,
    input: Option<String>,
    out: Option<String>,
    format: Option<String>,
    res: Option<u32>,
    fps: Option<f64>,
    theme: Option<String>,
    aspect: Option<String>,
    at: Option<f64>,
    cols: usize,
    max: usize,
    size: f64,
    json: bool,
    quiet: bool,
}

fn usage(msg: &str) -> ExitCode {
    eprintln!("error: {msg}\n\n{HELP}");
    ExitCode::from(2)
}

fn parse_args() -> Result<Cli, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut c = Cli {
        cmd: String::new(),
        input: None,
        out: None,
        format: None,
        res: None,
        fps: None,
        theme: None,
        aspect: None,
        at: None,
        cols: 4,
        max: 12,
        size: 96.0,
        json: false,
        quiet: false,
    };
    let mut i = 0;
    let mut positional = Vec::new();
    while i < args.len() {
        let a = &args[i];
        let mut val = |name: &str| -> Result<String, String> {
            i += 1;
            args.get(i).cloned().ok_or_else(|| format!("{name} needs a value"))
        };
        match a.as_str() {
            "-o" | "--out" | "--output" => c.out = Some(val(a)?),
            "-f" | "--format" => c.format = Some(val(a)?),
            "--res" | "--resolution" => c.res = Some(val(a)?.parse().map_err(|_| "--res needs a whole number of pixels")?),
            "--fps" => c.fps = Some(val(a)?.parse().map_err(|_| "--fps needs a number")?),
            "--theme" => c.theme = Some(val(a)?),
            "--aspect" => c.aspect = Some(val(a)?),
            "--at" | "-t" => c.at = Some(val(a)?.parse().map_err(|_| "--at needs a time in seconds")?),
            "--cols" => c.cols = val(a)?.parse().map_err(|_| "--cols needs a number")?,
            "--max" => c.max = val(a)?.parse().map_err(|_| "--max needs a number")?,
            "--size" => c.size = val(a)?.parse().map_err(|_| "--size needs a number")?,
            "--json" => c.json = true,
            "-q" | "--quiet" => c.quiet = true,
            "-h" | "--help" => {
                c.cmd = "help".into();
            }
            "-V" | "--version" => {
                c.cmd = "version".into();
            }
            s if s.starts_with('-') && s != "-" => return Err(format!("unknown option '{s}'")),
            _ => positional.push(a.clone()),
        }
        i += 1;
    }
    if c.cmd.is_empty() {
        if positional.is_empty() {
            c.cmd = "help".into();
        } else {
            c.cmd = positional.remove(0);
        }
    }
    if !positional.is_empty() {
        c.input = Some(positional.remove(0));
    }
    if !positional.is_empty() {
        return Err(format!("unexpected argument '{}'", positional[0]));
    }
    Ok(c)
}

fn read_script(input: &Option<String>) -> Result<(String, String), String> {
    match input.as_deref() {
        None => Err("missing script file (use '-' for stdin)".into()),
        Some("-") => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).map_err(|e| format!("cannot read stdin: {e}"))?;
            Ok((s, "stdin".into()))
        }
        Some(p) => std::fs::read_to_string(p).map(|s| (s, p.to_string())).map_err(|e| format!("cannot read '{p}': {e}")),
    }
}

fn options(c: &Cli) -> Result<Options, String> {
    let theme = match c.theme.as_deref() {
        None => None,
        Some("dark") => Some(ThemeKind::Dark),
        Some("light") => Some(ThemeKind::Light),
        Some(o) => return Err(format!("unknown theme '{o}' (use dark or light)")),
    };
    let aspect = match &c.aspect {
        None => None,
        Some(a) => Some(Aspect::parse(a).ok_or_else(|| format!("unknown aspect '{a}' (use 16:9, 1:1 or 9:16)"))?),
    };
    if let Some(f) = c.fps {
        if !(1.0..=120.0).contains(&f) {
            return Err("--fps must be between 1 and 120".into());
        }
    }
    Ok(Options { theme, aspect, fps: c.fps })
}

fn script_error(c: &Cli, e: &ScriptError, src: &str, name: &str) -> ExitCode {
    if c.json {
        println!("{}", api::error_json(e));
    } else {
        eprintln!("{name}: {}", e.report(src));
    }
    ExitCode::from(1)
}

fn io_error(c: &Cli, msg: &str) -> ExitCode {
    if c.json {
        println!("{}", Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::obj(vec![("message", Json::str(msg))]))]));
    } else {
        eprintln!("error: {msg}");
    }
    ExitCode::from(3)
}

fn main() -> ExitCode {
    let c = match parse_args() {
        Ok(c) => c,
        Err(e) => return usage(&e),
    };
    match c.cmd.as_str() {
        "help" => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        "version" => {
            println!("mathreel {}", api::VERSION);
            ExitCode::SUCCESS
        }
        "spec" => {
            if c.json {
                println!("{}", Json::obj(vec![("spec", Json::str(mathreel::SPEC))]));
            } else {
                print!("{}", mathreel::SPEC);
            }
            ExitCode::SUCCESS
        }
        "mcp" => mcp::serve(),
        "tex" => cmd_tex(&c),
        "render" | "frame" | "preview" | "inspect" | "lint" | "check" => {
            let (src, name) = match read_script(&c.input) {
                Ok(x) => x,
                Err(e) => return usage(&e),
            };
            let opts = match options(&c) {
                Ok(o) => o,
                Err(e) => return usage(&e),
            };
            let t0 = Instant::now();
            let scene = match api::build(&src, &opts) {
                Ok(s) => s,
                Err(e) => return script_error(&c, &e, &src, &name),
            };
            let compile_ms = t0.elapsed().as_secs_f64() * 1000.0;
            match c.cmd.as_str() {
                "render" => cmd_render(&c, &scene, &name, &src, &opts),
                "frame" => cmd_frame(&c, &scene, &name),
                "preview" => cmd_preview(&c, &scene, &name),
                "inspect" => cmd_inspect(&c, &scene),
                "lint" => cmd_lint(&c, &scene, &name),
                _ => {
                    let mut s = api::summary(&scene);
                    if let Json::Obj(v) = &mut s {
                        v.insert(0, ("ok".into(), Json::Bool(true)));
                        v.push(("compile_ms".into(), Json::num((compile_ms * 10.0).round() / 10.0)));
                    }
                    if c.json {
                        println!("{}", s);
                    } else {
                        println!("ok: {:.2}s, {} frames at {} fps, aspect {}", scene.duration, api::frame_times(&scene).len(), scene.fps, scene.aspect.name());
                    }
                    ExitCode::SUCCESS
                }
            }
        }
        other => usage(&format!("unknown command '{other}'")),
    }
}

fn default_out(name: &str, ext: &str) -> String {
    let base = if name == "stdin" { "out".to_string() } else { name.rsplit_once('.').map(|(b, _)| b.to_string()).unwrap_or_else(|| name.to_string()) };
    format!("{base}.{ext}")
}

fn progress_bar(quiet: bool) -> impl FnMut(usize, usize) {
    let mut last = 0usize;
    move |i, n| {
        if quiet || n < 2 {
            return;
        }
        let pct = i * 100 / n;
        if pct / 10 != last / 10 || i == n {
            eprint!("\r  frame {i}/{n} ({pct}%)   ");
            last = pct;
            if i == n {
                eprintln!();
            }
        }
    }
}

fn cmd_render(c: &Cli, scene: &Scene, name: &str, src: &str, opts: &Options) -> ExitCode {
    let fmt = match (&c.format, &c.out) {
        (Some(f), _) => match Format::parse(f) {
            Some(f) => f,
            None => return usage(&format!("unknown format '{f}' (use gif, apng, png, frames, svg, html or mp4)")),
        },
        (None, Some(o)) => Format::from_path(o).unwrap_or(Format::Gif),
        (None, None) => Format::Gif,
    };
    let ext = match fmt {
        Format::Gif => "gif",
        Format::Apng => "png",
        Format::Png => "png",
        Format::Svg => "svg",
        Format::Html => "html",
        Format::Mp4 => "mp4",
        Format::Frames => "frames",
    };
    let out = c.out.clone().unwrap_or_else(|| default_out(name, ext));
    let res = c.res.unwrap_or(fmt.default_res());
    let t0 = Instant::now();
    let quiet = c.quiet || c.json;
    let (w, h) = scene.aspect.pixels(res.clamp(16, 4320) & !1);
    let frames = api::frame_times(scene).len();
    let result: Result<u64, String> = match fmt {
        Format::Gif => gif(src, opts, scene, res, quiet).and_then(|b| write(&out, &b)),
        Format::Apng => apng(src, opts, scene, res, quiet).and_then(|b| write(&out, &b)),
        Format::Png => write(&out, &api::png_at(scene, c.at.unwrap_or(scene.duration), res)),
        Format::Svg => write(&out, api::svg(scene, c.fps.unwrap_or(scene.fps.min(30.0))).as_bytes()),
        Format::Html => write(&out, api::html(scene, c.fps.unwrap_or(scene.fps.min(30.0)), name).as_bytes()),
        Format::Frames => write_frames(&out, src, opts, scene, res, quiet),
        Format::Mp4 => mp4(&out, src, opts, scene, res, quiet),
    };
    let bytes = match result {
        Ok(b) => b,
        Err(e) => return io_error(c, &e),
    };
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if c.json {
        let j = Json::obj(vec![
            ("ok", Json::Bool(true)),
            ("output", Json::str(out.clone())),
            ("format", Json::str(format!("{fmt:?}").to_lowercase())),
            ("bytes", Json::num(bytes as f64)),
            ("width", Json::num(w as f64)),
            ("height", Json::num(h as f64)),
            ("frames", Json::num(if matches!(fmt, Format::Png) { 1.0 } else { frames as f64 })),
            ("duration", Json::num((scene.duration * 100.0).round() / 100.0)),
            ("ms", Json::num(ms.round())),
        ]);
        println!("{}", j);
    } else if !c.quiet {
        println!(
            "wrote {out} ({w}x{h}, {} frames, {:.2}s, {}) in {:.2}s",
            if matches!(fmt, Format::Png) { 1 } else { frames },
            scene.duration,
            human(bytes),
            ms / 1000.0
        );
    }
    ExitCode::SUCCESS
}

fn human(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1u64 << 20) as f64)
    } else if b >= 1024 {
        format!("{:.0} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

fn write(path: &str, bytes: &[u8]) -> Result<u64, String> {
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            return Err(format!("folder '{}' does not exist", parent.display()));
        }
    }
    std::fs::write(path, bytes).map_err(|e| format!("cannot write '{path}': {e}"))?;
    Ok(bytes.len() as u64)
}

fn size(scene: &Scene, res: u32) -> (u32, u32) {
    let v = api::Renderer::new(scene, res).view;
    (v.w, v.h)
}

fn gif(src: &str, opts: &Options, scene: &Scene, res: u32, quiet: bool) -> Result<Vec<u8>, String> {
    let times = api::frame_times(scene);
    let (w, h) = size(scene, res);
    let mut samples = Vec::new();
    par::frames(
        src,
        opts,
        res,
        &api::palette_times(&times),
        |r, t| r.rgba(t),
        |_, px| {
            samples.push(px);
            Ok(())
        },
    )?;
    let refs: Vec<&[u8]> = samples.iter().map(|s| s.as_slice()).collect();
    let pal = Palette::build(&refs);
    drop(samples);
    let mut enc = GifWriter::new(w, h, pal, scene.fps);
    let mut prog = progress_bar(quiet);
    par::frames(
        src,
        opts,
        res,
        &times,
        |r, t| r.rgba(t),
        |i, px| {
            enc.add(&px);
            prog(i + 1, times.len());
            Ok(())
        },
    )?;
    Ok(enc.finish())
}

fn apng(src: &str, opts: &Options, scene: &Scene, res: u32, quiet: bool) -> Result<Vec<u8>, String> {
    let times = api::frame_times(scene);
    let (w, h) = size(scene, res);
    let mut enc = ApngWriter::new(w, h, times.len() as u32, scene.fps);
    let mut prog = progress_bar(quiet);
    par::frames(
        src,
        opts,
        res,
        &times,
        |r, t| r.rgba(t),
        |i, px| {
            enc.add(&px);
            prog(i + 1, times.len());
            Ok(())
        },
    )?;
    Ok(enc.finish())
}

fn write_frames(dir: &str, src: &str, opts: &Options, scene: &Scene, res: u32, quiet: bool) -> Result<u64, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create folder '{dir}': {e}"))?;
    let times = api::frame_times(scene);
    let mut total = 0;
    let mut prog = progress_bar(quiet);
    let png = |r: &mut api::Renderer, t: f64| {
        let px = r.rgba(t);
        mathreel::encode::png(r.view.w, r.view.h, &px)
    };
    par::frames(src, opts, res, &times, png, |i, bytes| {
        let path = format!("{}/frame_{:05}.png", dir.trim_end_matches(['/', '\\']), i);
        total += write(&path, &bytes)?;
        prog(i + 1, times.len());
        Ok(())
    })?;
    Ok(total)
}

fn mp4(out: &str, src: &str, opts: &Options, scene: &Scene, res: u32, quiet: bool) -> Result<u64, String> {
    use std::process::{Command, Stdio};
    let ok = Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err("MP4 output needs ffmpeg on PATH, and it was not found. Install ffmpeg, or render a GIF, APNG, HTML or PNG frames instead (--format gif|apng|html|frames).".into());
    }
    let (w, h) = size(scene, res);
    let mut child = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &format!("{}", scene.fps), "-i", "-"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-preset", "medium", "-movflags", "+faststart", out])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start ffmpeg: {e}"))?;
    let times = api::frame_times(scene);
    let mut prog = progress_bar(quiet);
    {
        let stdin = child.stdin.as_mut().ok_or("cannot write to ffmpeg")?;
        par::frames(
            src,
            opts,
            res,
            &times,
            |r, t| r.rgba(t),
            |i, px| {
                stdin.write_all(&px).map_err(|e| format!("ffmpeg stopped reading: {e}"))?;
                prog(i + 1, times.len());
                Ok(())
            },
        )?;
    }
    let res = child.wait_with_output().map_err(|e| format!("ffmpeg failed: {e}"))?;
    if !res.status.success() {
        return Err(format!("ffmpeg failed: {}", String::from_utf8_lossy(&res.stderr).trim()));
    }
    std::fs::metadata(out).map(|m| m.len()).map_err(|e| format!("ffmpeg wrote no file: {e}"))
}

fn cmd_frame(c: &Cli, scene: &Scene, name: &str) -> ExitCode {
    let t = c.at.unwrap_or(scene.duration);
    let out = c.out.clone().unwrap_or_else(|| default_out(name, "png"));
    let res = c.res.unwrap_or(1080);
    match write(&out, &api::png_at(scene, t, res)) {
        Ok(b) => {
            if c.json {
                println!("{}", Json::obj(vec![("ok", Json::Bool(true)), ("output", Json::str(out)), ("time", Json::num(t)), ("bytes", Json::num(b as f64))]));
            } else if !c.quiet {
                println!("wrote {out} (t={t:.2}s, {})", human(b));
            }
            ExitCode::SUCCESS
        }
        Err(e) => io_error(c, &e),
    }
}

fn cmd_preview(c: &Cli, scene: &Scene, name: &str) -> ExitCode {
    let out = c.out.clone().unwrap_or_else(|| default_out(name, "preview.png"));
    let res = c.res.unwrap_or(216);
    let png = api::contact_sheet(scene, res, c.cols, c.max.max(1));
    match write(&out, &png) {
        Ok(b) => {
            if c.json {
                let times: Vec<Json> = api::preview_times(scene, c.max.max(1))
                    .into_iter()
                    .map(|(t, l)| Json::obj(vec![("time", Json::num((t * 100.0).round() / 100.0)), ("label", Json::str(l))]))
                    .collect();
                println!(
                    "{}",
                    Json::obj(vec![("ok", Json::Bool(true)), ("output", Json::str(out)), ("bytes", Json::num(b as f64)), ("thumbnails", Json::Arr(times))])
                );
            } else if !c.quiet {
                println!("wrote {out} ({})", human(b));
            }
            ExitCode::SUCCESS
        }
        Err(e) => io_error(c, &e),
    }
}

fn cmd_inspect(c: &Cli, scene: &Scene) -> ExitCode {
    let t = match c.at {
        Some(t) => t,
        None => return usage("inspect needs --at <seconds>"),
    };
    let j = api::inspect(scene, t);
    if c.json {
        println!("{}", j);
    } else {
        print!("{}", api::inspect_text(&j));
    }
    ExitCode::SUCCESS
}

fn cmd_lint(c: &Cli, scene: &Scene, name: &str) -> ExitCode {
    let issues = api::lint(scene);
    let warnings = issues.iter().filter(|i| i.level != "info").count();
    if c.json {
        println!("{}", Json::obj(vec![("ok", Json::Bool(warnings == 0)), ("issues", Json::Arr(issues.iter().map(|i| i.to_json()).collect()))]));
    } else if issues.is_empty() {
        println!("{name}: no issues");
    } else {
        for i in &issues {
            println!("{name}: {}", i.text());
        }
    }
    if warnings > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_tex(c: &Cli) -> ExitCode {
    let formula = match &c.input {
        Some(f) => f.clone(),
        None => return usage("tex needs a formula, e.g. mathreel tex \"\\frac{a}{b}\""),
    };
    let opts = match options(c) {
        Ok(o) => o,
        Err(e) => return usage(&e),
    };
    match api::tex_png(&formula, c.size, &opts, c.res.unwrap_or(1080)) {
        Ok(png) => {
            let out = c.out.clone().unwrap_or_else(|| "tex.png".into());
            match write(&out, &png) {
                Ok(b) => {
                    if c.json {
                        println!("{}", Json::obj(vec![("ok", Json::Bool(true)), ("output", Json::str(out)), ("bytes", Json::num(b as f64))]));
                    } else if !c.quiet {
                        println!("wrote {out} ({})", human(b));
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => io_error(c, &e),
            }
        }
        Err(e) => {
            let src = format!("tex(\"{}\")", formula.replace('"', "\\\""));
            script_error(c, &e, &src, "formula")
        }
    }
}
