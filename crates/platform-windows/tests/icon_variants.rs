//! File-name selection requires no Windows APIs. On Windows the same tests
//! are part of the package icon reader's unit tests.
#[cfg(not(windows))]
#[path = "../src/icon_variant.rs"]
mod variant;
