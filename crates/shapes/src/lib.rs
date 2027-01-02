//! Colours, palettes, rectangles and their corners, outlines, what a hand draws: the vocabulary shared by the drawing code and the shell.
pub mod color;
pub mod corner;
pub mod fill;
pub mod geom;
pub mod ink;
pub mod path;

pub use corner::{inner, outer, Corner};
pub use geom::{rect, Rect};
