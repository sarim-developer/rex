use rex::prelude::*;
#[page]
pub fn Page(route:RouteContext)->Element {view! {<main id="docs"><p class="eyebrow">"REQUIRED CATCH-ALL"</p><h1>"Many segments. One page."</h1><output id="segments">{route.param("path").unwrap_or("").to_owned()}</output></main>}}
