use rex::prelude::*;
#[page]
pub fn Page(route:RouteContext)->Element {view! {<main id="activity" data-renders={crate::record_page_render("activity")}><p class="eyebrow">"FOUR MOUNTED LAYOUT LEVELS"</p><h1>"Activity stays in context."</h1><output id="activity-user">{route.param("id").unwrap_or("").to_owned()}</output></main>}}
