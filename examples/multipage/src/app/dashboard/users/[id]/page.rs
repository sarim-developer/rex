use rex::prelude::*;
#[page]
pub fn Page(route:RouteContext)->Element {view! {<main id="user"><p class="eyebrow">"NESTED DYNAMIC ROUTE"</p><h1>"A user, resolved."</h1><output id="user-id">{route.param("id").unwrap_or("").to_owned()}</output><input id="user-page-input" aria-label="User page input" value="user page" /></main>}}
