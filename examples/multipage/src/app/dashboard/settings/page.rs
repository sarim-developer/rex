use rex::prelude::*;
#[page]
pub fn Page(route:RouteContext)->Element {
    let count=route.layout("dashboard/layout.rs").unwrap().state("count",||0usize).unwrap();
    view! {<main id="settings" data-renders={crate::record_page_render("settings")}><p class="eyebrow">"SIBLING PAGE / SAME LAYOUT"</p><h1>"Same shell. New page."</h1><p>"Shared dashboard state: "<output id="settings-shared-count">{count.get()}</output></p><input id="page-input" aria-label="Page input" value="settings page" /></main>}
}
