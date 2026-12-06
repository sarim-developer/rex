#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(all(target_arch = "wasm32", feature = "test-api"))]
mod checks;
#[cfg(target_arch = "wasm32")]
fn main() {
    browser::start().expect("REX demo startup failed");
}
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    println!("Run this WASM example with: cd examples/counter && trunk serve");
}
