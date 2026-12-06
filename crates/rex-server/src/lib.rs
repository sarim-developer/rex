//! Native HTTP SSR and public asset serving. Browser targets compile no server implementation.
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
