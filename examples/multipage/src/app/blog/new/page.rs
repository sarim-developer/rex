use rex::prelude::*;
#[page]
pub fn Page()->Element {view! {<main id="new"><p class="eyebrow">"STATIC PRECEDENCE"</p><h1>"Static wins."</h1><p>"/blog/new matches this file before /blog/:slug."</p></main>}}
