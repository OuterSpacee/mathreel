//! Renders frames on all CPU cores and hands them over in order.
//!
//! A compiled scene is not shared between threads, so every worker compiles the script
//! itself (a few milliseconds). A frame depends only on its time, so the result is the
//! same, byte for byte, as rendering on one thread.

use mathreel::api::{self, Renderer};
use mathreel::lang::Options;
use std::collections::BTreeMap;
use std::sync::mpsc;

pub fn threads(frames: usize) -> usize {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let env = std::env::var("MATHREEL_THREADS").ok().and_then(|v| v.parse::<usize>().ok()).filter(|n| *n > 0);
    env.unwrap_or(cores).min(32).min(frames.max(1))
}

/// Runs `work` for every time in `times` and calls `sink(i, output)` in order of `i`.
pub fn frames<W, S>(src: &str, opts: &Options, res: u32, times: &[f64], work: W, mut sink: S) -> Result<(), String>
where
    W: Fn(&mut Renderer, f64) -> Vec<u8> + Sync,
    S: FnMut(usize, Vec<u8>) -> Result<(), String>,
{
    let n = threads(times.len());
    if n <= 1 {
        let scene = api::build(src, opts).map_err(|e| e.msg)?;
        let mut r = Renderer::new(&scene, res);
        for (i, t) in times.iter().enumerate() {
            sink(i, work(&mut r, *t))?;
        }
        return Ok(());
    }
    std::thread::scope(|s| {
        let (tx, rx) = mpsc::sync_channel::<(usize, Vec<u8>)>(n * 2);
        for k in 0..n {
            let tx = tx.clone();
            let work = &work;
            s.spawn(move || {
                let Ok(scene) = api::build(src, opts) else { return };
                let mut r = Renderer::new(&scene, res);
                for i in (k..times.len()).step_by(n) {
                    if tx.send((i, work(&mut r, times[i]))).is_err() {
                        return; // the receiver stopped early
                    }
                }
            });
        }
        drop(tx);
        let mut waiting = BTreeMap::new();
        let mut next = 0;
        for (i, out) in rx {
            waiting.insert(i, out);
            while let Some(out) = waiting.remove(&next) {
                sink(next, out)?;
                next += 1;
            }
        }
        if next == times.len() {
            Ok(())
        } else {
            Err("a render thread stopped early".into())
        }
    })
}
