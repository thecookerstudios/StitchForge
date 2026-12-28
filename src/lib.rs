//! StitchForge engine: shared by the command-line tool and the desktop app.
//!
//! Built clean-room from the StitchForge spec, public format documentation
//! and general embroidery practice.

pub mod applique;
#[cfg(not(target_arch = "wasm32"))]
pub mod catalog;
pub mod colour_plan;
#[cfg(not(target_arch = "wasm32"))]
pub mod compare;
#[cfg(not(target_arch = "wasm32"))]
pub mod emb;
pub mod cut;
pub mod design;
pub mod texture;
pub mod drops;
pub mod fills;
pub mod flow;
pub mod skeleton;
pub mod vector;
pub mod vfs;
pub mod dst;
pub mod export;
pub mod formats;
pub mod geom;
pub mod import;
pub mod pdf;
pub mod pdfsheet;
pub mod project;
pub mod sampler;
pub mod settings;
pub mod sheet;
pub mod stitch;
pub mod thread;
pub mod trace;
pub mod unstitch;
