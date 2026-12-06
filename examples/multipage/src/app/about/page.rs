use rex::prelude::*;
#[page]
pub fn Page(route:RouteContext) -> Element {
    view! { <main id="about"><p class="eyebrow">"STATIC ROUTE / ABOUT"</p><h1>"A navigation. Not a reload."</h1><p class="intro">"History API navigation reconciles the page outlet. Your browser document stays the same."</p><output id="search">{route.search}</output><output id="hash">{route.hash}</output><div class="actions"><Link href="/">"Return home"</Link><Link href="/about#details">"Details ↓"</Link></div><div class="spacer"/><section id="details"><h2>"Details"</h2><p>"This anchor is reached after the destination DOM has been patched."</p></section></main> }
}
