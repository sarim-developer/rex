use rex::prelude::*;
#[layout]
pub fn Layout(children:Element,layout:LayoutContext)->Element {
    let count=layout.serializable_state("count",||0usize).unwrap();let increment=count.clone();
    layout.on_cleanup("metrics",||crate::record_cleanup("users")).unwrap();
    view! {<section id="users-layout" data-instance={layout.instance_id().unwrap()} data-renders={layout.render_count().unwrap()}><div class="layout-state"><span>"Users layout"</span><output id="users-count">{count.get()}</output><button id="users-increment" on:click={move |_|increment.update(|n|*n+=1).unwrap()}>"Users +"</button><Link href="/dashboard/users/42">"Open 42"</Link><Link href="/dashboard/users/43">"Open 43"</Link></div><div id="users-slot">{children}</div></section>}
}
