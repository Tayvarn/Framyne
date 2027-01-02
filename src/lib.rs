//! Framyne — a fast, minimal cross-platform VNC client.
//!
//! The crate is split into transport-agnostic protocol code (URL parsing, DES, RFB state
//! machine, framebuffer, persistent store, secure credential helpers) and a native desktop
//! interface built with [Rune](https://github.com/anomalyco/rune).

pub mod app;
pub mod brand;
pub mod credentials;
pub mod des;
pub mod framebuffer;
pub mod keys;
pub mod paths;
pub mod rfb;
pub mod screen;
pub mod session;
pub mod star;
pub mod store;
pub mod timefmt;
pub mod ui;
pub mod update;
pub mod url;
