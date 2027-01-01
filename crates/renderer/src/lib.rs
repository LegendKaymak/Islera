//! The one renderer. Components describe what they look like as a `Scene`, a
//! plain list of shapes and words that knows nothing of the platform. Two
//! scenes that are equal need no drawing, which is what keeps an idle island
//! idle. `hdx-platform-windows` draws scenes with Direct2D; `preview` draws
//! them to pictures, so layouts can be looked at and tested anywhere.
#![forbid(unsafe_code)]

pub mod drop;
pub mod icons;
pub mod lens;
pub mod path;
#[cfg(feature = "preview")]
pub mod preview;
pub mod scene;
mod seaside;

pub use drop::Drop;
pub use icons::Icon;
pub use path::Path;
pub use scene::{Align, Cmd, Images, Paint, Picture, Scene, TextStyle};
