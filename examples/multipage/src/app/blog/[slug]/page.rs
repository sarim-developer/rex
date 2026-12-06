use rex::prelude::*;
#[page]
pub fn Page(route:RouteContext)->Element {
    view! {<main id="blog"><p class="eyebrow">"DYNAMIC ROUTE / BLOG"</p><h1>"A parameter, resolved."</h1><p>"slug"</p><output id="slug">{route.param("slug").unwrap_or("").to_owned()}</output><p>"Query"</p><output id="search">{route.search}</output><p>"Fragment"</p><output id="hash">{route.hash}</output><Link href="/blog/new">"Open static /blog/new →"</Link></main>}
}
