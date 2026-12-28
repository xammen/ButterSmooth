//! Everything the shell asks of Windows, one module per feature.
//!
//! Slow or blocking calls run on worker threads and report back through a `Post` closure.
//! Nothing here knows about the interface.
pub mod accounts;
pub mod agents;
pub mod apps;
pub mod audio;
pub mod beat;
pub mod calls;
pub mod chat;
pub mod chime;
pub mod clipboard;
pub mod company;
pub mod devices;
pub mod discord;
pub mod door;
pub mod files;
pub mod footage;
pub(crate) mod hear;
pub mod helper;
pub mod image;
pub mod keeper;
pub mod keys;
pub mod line;
pub mod logitech;
pub mod mail;
pub mod media;
pub mod net;
pub mod notify;
pub mod ocr;
pub mod places;
pub mod power;
pub mod privacy;
pub mod programs;
pub mod projector;
pub mod report;
pub mod room;
pub mod scape;
pub mod secret;
pub mod settings;
pub mod spotify;
pub mod sqlite;
pub mod stage;
pub mod stats;
pub mod tabs;
mod tap;
pub mod taskbar;
pub mod trace;
pub mod tray;
pub mod trumpet;
pub mod tube;
pub mod util;
pub mod wallpaper;
pub mod web;
pub mod wins;
mod wire;

use std::sync::Arc;

/// How a worker thread reports back.
pub type Post<T> = Arc<dyn Fn(T) + Send + Sync>;

pub use windows::core::{Error, Result};
