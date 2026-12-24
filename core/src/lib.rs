//! Reads KiCad boards, schematics, footprints and symbol libraries, and turns them
//! into lines and triangles.
pub mod board;
pub mod camera;
pub mod common;
pub mod document;
pub mod error;
pub mod ffi;
pub mod fill;
pub mod font;
pub mod raster;
pub mod scene;
pub mod schematic;
pub mod sexpr;
pub mod text;
