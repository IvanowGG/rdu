//! rdu: a parallel disk usage analyzer.
//!
//! The library is split into three parts:
//! - [`scan`] walks a directory tree in parallel and builds a size-sorted [`scan::Node`] tree,
//! - [`render`] turns that tree into a text tree with size bars, a top-N list or JSON,
//! - [`size`] formats and parses human-readable sizes.

pub mod cli;
pub mod render;
pub mod scan;
pub mod size;
