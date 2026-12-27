//! The app: an egui interface over the crates below. Only `web` knows about the browser, so everything
//! else, the interface included, is tested natively.

mod app;
mod camera;
mod display;
mod field;
mod panels;
mod platform;
mod render;
mod rim_panel;
mod sketch_panel;
mod sketch_phone;
mod sketcher;
mod strings;
#[cfg(test)]
mod tests;
mod theme;
mod viewport;
#[cfg(target_arch = "wasm32")]
mod web;

pub use app::App;
pub use platform::{Inbox, IncomingFile, Platform};
