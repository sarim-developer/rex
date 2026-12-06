use rex::prelude::*;
#[layout]
pub fn Layout(children:Element,layout:LayoutContext)->Element {
    let count=layout.serializable_state("count",||0usize).unwrap();let increment=count.clone();
    layout.on_cleanup("metrics",||crate::record_cleanup("user")).unwrap();
    let id=layout.param("id").unwrap();
    view! {<section id="user-layout" data-instance={layout.instance_id().unwrap()} data-user={id.clone()} data-renders={layout.render_count().unwrap()}><div class="layout-state"><span>{format!("User {id} layout")}</span><output id="user-count">{count.get()}</output><button id="user-increment" on:click={move |_|increment.update(|n|*n+=1).unwrap()}>"User +"</button><Link href={format!("/dashboard/users/{id}/activity")}>"User activity"</Link></div><div id="user-slot">{children}</div></section>}
}
