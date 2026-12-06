//! WASM application ownership and queued VDOM updates. Includes dependency-tracked component scheduling.
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::{App, AppHandle, ClientError};

#[cfg(target_arch = "wasm32")]
mod reactive;
#[cfg(target_arch = "wasm32")]
pub use reactive::{load_resource, ReactiveApp};
