//! WebAssembly build with a plain C ABI (no wasm-bindgen, no imports).
//!
//! The host writes a JSON request into memory from `mr_alloc`, calls `mr_run`, then
//! reads the result with `mr_result_ptr` / `mr_result_len`. `mr_run` returns 0 when the
//! result holds the requested bytes (an image, text or JSON) and 1 when it holds a JSON
//! error `{"ok":false,"error":{...}}`.
//!
//! Request fields: `cmd` (render | frame | rgba | preview | inspect | lint | check | spec |
//! tex), `script`, `format`, `res`, `at`, `fps`, `theme`, `aspect`, `cols`, `max`,
//! `size`, `formula`, `title`. A script given once is kept, so later `rgba` calls for
//! other times can leave `script` out.

use mathreel::api::{self, Format};
use mathreel::color::ThemeKind;
use mathreel::json::Json;
use mathreel::lang::Options;
use mathreel::scene::{Aspect, Scene};
use std::cell::RefCell;

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
}

/// Reserve `len` bytes for the host to write into.
#[no_mangle]
pub extern "C" fn mr_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// Free memory from `mr_alloc`.
///
/// # Safety
/// `ptr` and `len` must come from one `mr_alloc` call.
#[no_mangle]
pub unsafe extern "C" fn mr_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
    }
}

#[no_mangle]
pub extern "C" fn mr_result_ptr() -> *const u8 {
    RESULT.with(|r| r.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn mr_result_len() -> usize {
    RESULT.with(|r| r.borrow().len())
}

/// Run a JSON request of `len` bytes at `ptr`.
///
/// # Safety
/// `ptr` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn mr_run(ptr: *const u8, len: usize) -> u32 {
    let bytes = std::slice::from_raw_parts(ptr, len);
    let (code, out) = match std::str::from_utf8(bytes) {
        Ok(s) => match handle(s) {
            Ok(b) => (0, b),
            Err(j) => (1, j.to_string().into_bytes()),
        },
        Err(_) => (1, err_json("request is not UTF-8").to_string().into_bytes()),
    };
    RESULT.with(|r| *r.borrow_mut() = out);
    code
}

fn err_json(msg: &str) -> Json {
    Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::obj(vec![("message", Json::str(msg))]))])
}

fn num(req: &Json, k: &str) -> Option<f64> {
    req.get(k).and_then(|v| v.as_f64())
}

fn options(req: &Json) -> Result<Options, Json> {
    let theme = match req.get("theme").and_then(|v| v.as_str()) {
        None => None,
        Some("dark") => Some(ThemeKind::Dark),
        Some("light") => Some(ThemeKind::Light),
        Some(o) => return Err(err_json(&format!("unknown theme '{o}' (use dark or light)"))),
    };
    let aspect = match req.get("aspect").and_then(|v| v.as_str()) {
        None => None,
        Some(a) => Some(Aspect::parse(a).ok_or_else(|| err_json(&format!("unknown aspect '{a}' (use 16:9, 1:1 or 9:16)")))?),
    };
    let fps = num(req, "fps");
    if let Some(f) = fps {
        if !(1.0..=120.0).contains(&f) {
            return Err(err_json("fps must be between 1 and 120"));
        }
    }
    Ok(Options { theme, aspect, fps })
}

fn handle(s: &str) -> Result<Vec<u8>, Json> {
    let req = Json::parse(s).map_err(|e| err_json(&format!("bad request: {e}")))?;
    let cmd = req.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
    if cmd == "spec" {
        return Ok(mathreel::SPEC.as_bytes().to_vec());
    }
    if cmd == "version" {
        return Ok(api::VERSION.as_bytes().to_vec());
    }
    let opts = options(&req)?;
    if cmd == "tex" {
        let formula = req.get("formula").and_then(|v| v.as_str()).ok_or_else(|| err_json("tex needs 'formula'"))?;
        let size = num(&req, "size").unwrap_or(96.0);
        let res = num(&req, "res").unwrap_or(1080.0) as u32;
        return api::tex_png(formula, size, &opts, res).map_err(|e| api::error_json(&e));
    }
    if let Some(src) = req.get("script").and_then(|v| v.as_str()) {
        let scene = api::build(src, &opts).map_err(|e| {
            let mut j = api::error_json(&e);
            if let Json::Obj(v) = &mut j {
                v.push(("report".into(), Json::str(e.report(src))));
            }
            j
        })?;
        SCENE.with(|c| *c.borrow_mut() = Some(scene));
    }
    SCENE.with(|c| {
        let guard = c.borrow();
        let scene = guard.as_ref().ok_or_else(|| err_json("give a 'script'"))?;
        run_cmd(cmd, &req, scene)
    })
}

fn run_cmd(cmd: &str, req: &Json, scene: &Scene) -> Result<Vec<u8>, Json> {
    let at = num(req, "at");
    let res = num(req, "res").map(|r| r.clamp(16.0, 4320.0) as u32);
    match cmd {
        "check" => {
            let mut s = api::summary(scene);
            if let Json::Obj(v) = &mut s {
                v.insert(0, ("ok".into(), Json::Bool(true)));
                let (w, h) = scene.aspect.pixels(res.unwrap_or(1080) & !1);
                v.push(("width".into(), Json::num(w as f64)));
                v.push(("height".into(), Json::num(h as f64)));
            }
            Ok(s.to_string().into_bytes())
        }
        "render" => {
            let fmt_name = req.get("format").and_then(|v| v.as_str()).unwrap_or("gif");
            let fmt = Format::parse(fmt_name).ok_or_else(|| err_json(&format!("unknown format '{fmt_name}'")))?;
            let res = res.unwrap_or(fmt.default_res());
            let fps = scene.fps.min(30.0);
            match fmt {
                Format::Gif => Ok(api::gif(scene, res, &mut |_, _| {})),
                Format::Apng => Ok(api::apng(scene, res, &mut |_, _| {})),
                Format::Png => Ok(api::png_at(scene, at.unwrap_or(scene.duration), res)),
                Format::Svg => Ok(api::svg(scene, num(req, "fps").unwrap_or(fps)).into_bytes()),
                Format::Html => {
                    let title = req.get("title").and_then(|v| v.as_str()).unwrap_or("mathreel");
                    Ok(api::html(scene, num(req, "fps").unwrap_or(fps), title).into_bytes())
                }
                Format::Mp4 | Format::Frames => Err(err_json("mp4 and frames are produced by the host from 'rgba' frames")),
            }
        }
        "frame" => Ok(api::png_at(scene, at.unwrap_or(scene.duration), res.unwrap_or(1080))),
        "rgba" => {
            let mut r = api::Renderer::new(scene, res.unwrap_or(1080));
            Ok(r.rgba(at.unwrap_or(0.0)))
        }
        "preview" => {
            let cols = num(req, "cols").unwrap_or(4.0).max(1.0) as usize;
            let max = num(req, "max").unwrap_or(12.0).max(1.0) as usize;
            Ok(api::contact_sheet(scene, res.unwrap_or(216), cols, max))
        }
        "inspect" => {
            let j = api::inspect(scene, at.unwrap_or(scene.duration));
            Ok(j.to_string().into_bytes())
        }
        "lint" => {
            let issues = api::lint(scene);
            let warnings = issues.iter().filter(|i| i.level != "info").count();
            let j = Json::obj(vec![("ok", Json::Bool(warnings == 0)), ("issues", Json::Arr(issues.iter().map(|i| i.to_json()).collect()))]);
            Ok(j.to_string().into_bytes())
        }
        "times" => {
            let t = api::frame_times(scene);
            Ok(Json::Arr(t.into_iter().map(Json::num).collect()).to_string().into_bytes())
        }
        other => Err(err_json(&format!("unknown command '{other}'"))),
    }
}
