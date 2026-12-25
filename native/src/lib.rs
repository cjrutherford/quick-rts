//! FRB bridge, used for the desktop (FFI) target.

#[cfg(feature = "frb")]
pub mod api;
#[cfg(feature = "frb")]
mod frb_generated;

/// Hand-written wasm-bindgen facade, used for the browser target. See
/// `web_api` for why this exists instead of the FRB bridge.
#[cfg(all(target_arch = "wasm32", not(feature = "frb")))]
pub mod web_api;

pub mod assets;
pub mod content;
pub mod coords;
pub mod diagnostics;
pub mod economy;
pub mod game;
pub mod livery;
pub mod meshes;
pub mod migrations;
pub mod missions;
mod models;
pub mod renderer;
pub mod skins;
pub mod terrain;
pub mod world;
