//! REX's browser DOM backend. No browser bindings are compiled on native targets.
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::{DomError, HydrationReport, Mount};
