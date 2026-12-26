#[cfg(target_os = "macos")]
mod app;
mod core;
#[cfg(target_os = "macos")]
mod discord;
#[allow(dead_code)] // receiving input is the helper's half
mod link;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod terminal;
#[cfg(all(target_os = "macos", feature = "probe"))]
mod probe;

#[cfg(target_os = "macos")]
fn main() {
    app::run();
}

#[cfg(not(target_os = "macos"))]
compile_error!("myosaic uses macOS's own WebKit and AppKit");
