//! The drawing side of the shell. Containers live in the system compositor, which animates
//! them on its own; what is inside them is painted with Direct2D only when it changes.
pub mod butter;
#[cfg(test)]
mod costs;
pub mod curtain;
mod cut;
pub mod effect;
pub mod flick;
pub mod flip;
pub mod float;
pub mod gfx;
pub mod glass;
pub mod letters;
pub mod melt;
pub mod pace;
pub mod painter;
pub mod parts;
pub mod pieces;
pub mod play;
pub mod pour;
pub mod progress;
pub mod rich;
pub mod swing;
pub mod table;
pub mod talk;
pub mod tally;
pub mod thumbs;
#[cfg(test)]
mod told;
pub mod track;
pub mod voice;

pub use gfx::{Begun, Gfx, Layer, Mosaic, Part, Source, FAILS};
pub use glass::{Backdrop, Glass, GlassStyle, Shape};
pub use painter::{Align, Bitmap, Drawing, Painter, TextStyle};
pub use rich::{Rich, Run, Voice};
pub use thumbs::Thumbs;
