//! mathreel: a small math animation engine.
//!
//! The library is free of I/O: it turns a scene script into a [`scene::Scene`], renders
//! frames to pixels and encodes them to bytes. The command-line tool, the MCP server and
//! the WebAssembly module are thin layers on top.

/// The scene language in brief (printed by `mathreel spec`).
pub const SPEC: &str = include_str!("spec.txt");

pub mod api;
pub mod color;
pub mod ease;
pub mod encode;
pub mod font;
pub mod geom;
pub mod json;
pub mod lang;
pub mod m;
pub mod raster;
pub mod render;
pub mod scene;
pub mod shapes;
pub mod tex;
pub mod text;
