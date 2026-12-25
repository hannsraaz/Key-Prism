//! KeyPrism's Rust library for single-zone lighting on the Acer Aspire 7 A715-79G.
//!
//! The animation engine computes one RGB value for the entire keyboard.
//! Preview mode skips the vendor DLL. Live mode uses the verified InsydeDCHU
//! full-keyboard colour transaction.

pub mod audio;
pub mod color;
mod diagnostics;
pub mod effects;
pub mod engine;
pub mod hardware;
pub mod input;
pub mod settings;
