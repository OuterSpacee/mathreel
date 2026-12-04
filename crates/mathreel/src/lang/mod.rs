//! The scene language: a small declarative script that builds a [`crate::scene::Scene`].

pub mod anims;
pub mod ast;
pub mod builtins;
pub mod error;
pub mod interp;
pub mod lexer;
pub mod mathobj;
pub mod parser;
pub mod value;

pub use error::ScriptError;
pub use interp::{compile, Options};
