use rex::prelude::*;
#[component]
pub fn NotFound(route:RouteContext)->Element {view! {<main id="not-found"><p class="eyebrow">"NO MATCH"</p><h1>"404"</h1><p>{route.pathname}</p><Link href="/">"Back home →"</Link></main>}}
