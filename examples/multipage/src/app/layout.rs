use rex::prelude::*;
#[layout]
pub fn Layout(children:Element,layout:LayoutContext)->Element {
    let count=layout.serializable_state("count",||0usize).expect("root state");
    layout.on_cleanup("metrics",||crate::record_cleanup("root")).unwrap();
    let message=layout.serializable_state("message",||"Shared Rust state".to_owned()).unwrap();
    let increment=count.clone();
    view! {<div id="root-layout" data-instance={layout.instance_id().unwrap()} data-renders={layout.render_count().unwrap()}>
        <header><a class="brand" href="/">"REX"</a><span>"MILESTONE 06 / SERVER + WASM"</span><nav><Link href="/">"Home"</Link><Link href="/about">"About"</Link><Link href="/blog/new">"Static"</Link><Link href="/dashboard">"Dashboard"</Link><Link href="/dashboard/users/42">"User 42"</Link><Link href="/reactivity">"Reactivity"</Link></nav></header>
        <section class="layout-state"><span>"Root layout"</span><output id="root-count">{count.get()}</output><button id="root-increment" on:click={move |_|increment.update(|n|*n+=1).unwrap()}>"Root +"</button><input id="root-input" aria-label="Root layout input" placeholder="Root input survives navigation" /></section>
        <p id="server-message" class="server-message">{message.get()}</p><div id="root-slot">{children}</div>
    </div>}
}
