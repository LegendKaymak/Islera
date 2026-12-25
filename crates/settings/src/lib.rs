//! The settings program: what can be set (`pages`), the window's contents
//! (`Settings`) and the steps shown at the first start (`welcome`,
//! with the sea they sail over in `voyage`). Every control works on the live `Config`; the island follows
//! at once, so the preview is the real thing.
#![forbid(unsafe_code)]

mod pages;
mod voyage;
mod welcome;
mod window;

pub use pages::{Command, Page};
pub use window::{Change, Key, Settings, WINDOW};
