//! pptx-base's presentation engine.
//!
//! - `xml`: an element tree that remembers byte spans, escaping, relationships
//! - `zip`, `package`: reading and writing the package, part by part
//! - `el`: editing one element's attributes and children in schema order
//! - `color`: theme colours, the colour map, colour modifiers
//! - `text`: text bodies (paragraphs, runs) read, edited and written back
//! - `shape`: shapes in a shape tree; position, fill and outline edits
//! - `pres`: import (following relationships) and export (only what changed)
//! - `ops`: every change as versioned JSON with its undo
//! - `cmd`: editor commands built from operations
//! - `view`: the JSON the browser draws, with inheritance resolved
//! - `template`: the blank presentation and new slides' and notes' XML
//! - `json`: JSON without dependencies
//! - `ffi`: the WebAssembly interface

pub mod cmd;
pub mod color;
pub mod el;
pub mod ffi;
pub mod json;
pub mod ops;
pub mod rebase;
pub mod package;
pub mod pres;
pub mod shape;
pub mod template;
pub mod text;
pub mod view;
pub mod xml;
pub mod zip;
