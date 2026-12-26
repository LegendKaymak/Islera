//! Islera: puts the parts together and runs them on one thread.
#![windows_subsystem = "windows"]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod dock;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod start;

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Islera runs on Windows 10 and 11. Other systems are planned; see ARCHITECTURE.md.");
    std::process::exit(1);
}
