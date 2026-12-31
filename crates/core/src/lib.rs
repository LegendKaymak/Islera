//! Everything Islera knows that has nothing to do with an operating
//! system: geometry, colours, themes, settings, languages, timers, dates.
//! No `unsafe`, no platform crates; the same code will serve Windows 10 and
//! Linux.
#![forbid(unsafe_code)]

pub mod band;
pub mod calendar;
pub mod color;
pub mod config;
pub mod corner;
pub mod dock;
pub mod field;
pub mod find;
pub mod game;
pub mod geom;
pub mod i18n;
pub mod jumps;
pub mod links;
pub mod lists;
pub mod lyrics;
pub mod news;
pub mod panel;
pub mod sampling;
pub mod shelf;
pub mod theme;
pub mod timers;
pub mod update;
pub mod wallpapers;
pub mod weather;

pub use color::Rgba;
pub use geom::{RectF, RectI};
