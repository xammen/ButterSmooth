//! Colours, palettes, rectangles and their corners, outlines: the vocabulary shared by the drawing code and the shell.
pub mod color;
pub mod corner;
pub mod geom;
pub mod path;

pub use corner::{inner, outer, Corner};
pub use geom::{rect, Rect};
