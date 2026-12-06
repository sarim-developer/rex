use rex::prelude::*;
#[page]
pub fn Page(route:RouteContext)->Element {view! {<main id="files"><p class="eyebrow">"optional catch-all"</p><h1>"Zero or more segments."</h1><output id="segments">{route.param("path").unwrap_or("").to_owned()}</output></main>}}
