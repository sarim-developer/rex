use rex::prelude::*;
#[page]
pub fn Page(route:RouteContext)->Element {
    let count=route.layout("dashboard/layout.rs").unwrap().state("count",||0usize).unwrap();let increment=count.clone();
    view! {<main id="dashboard-home" data-renders={crate::record_page_render("dashboard-home")}><p class="eyebrow">"PERSISTENT NESTED LAYOUT"</p><h1>"State stays. Pages change."</h1><p class="intro">"Increment the dashboard counter, type in the sidebar, then open Settings. The layout instance and its DOM stay mounted."</p><p>"Shared dashboard state: "<output id="page-shared-count">{count.get()}</output></p><button id="page-increment" on:click={move |_|increment.update(|n|*n+=1).unwrap()}>"Update shared state from page"</button><input id="page-input" aria-label="Page input" value="dashboard page" /></main>}
}
