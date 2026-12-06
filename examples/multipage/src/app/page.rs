use rex::prelude::*;
#[page]
pub fn Page() -> Element {
    view! { <main id="home"><p class="eyebrow">"04 / FILE-BASED ROUTING"</p><h1>"Files become routes."</h1><p class="intro">"Add a page.rs. REX discovers it, generates its registry, and navigates through its own browser runtime."</p><div class="cards"><Link href="/blog/hello-rex"><span>"Dynamic route →"</span></Link><Link href="/docs/guide/installation">"Catch-all →"</Link><Link href="/pricing">"Route group →"</Link></div><div class="actions">{crate::command("push-about","router.push → /about","/about",false)}{crate::command("replace-blog","router.replace → /blog/replaced","/blog/replaced",true)}</div><Link href="/about#details">"Jump to details ↗"</Link><p class="note">"The header is now a real discovered root layout. Open Dashboard to explore four levels of persistent nested layouts."</p></main> }
}
