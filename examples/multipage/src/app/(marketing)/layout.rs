use rex::prelude::*;
#[layout]
pub fn Layout(children:Element,layout:LayoutContext)->Element {
    let count=layout.serializable_state("count",||0usize).unwrap();let increment=count.clone();
    layout.on_cleanup("metrics",||crate::record_cleanup("marketing")).unwrap();
    view! {<section id="marketing-layout" data-instance={layout.instance_id().unwrap()}><div class="layout-state"><span>"Marketing group layout"</span><output id="marketing-count">{count.get()}</output><button id="marketing-increment" on:click={move |_|increment.update(|n|*n+=1).unwrap()}>"Marketing +"</button></div><div>{children}</div></section>}
}
