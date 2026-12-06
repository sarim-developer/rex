use rex::prelude::*;
#[layout]
pub fn Layout(children:Element,layout:LayoutContext)->Element {
    let count=layout.serializable_state("count",||0usize).unwrap();let increment=count.clone();
    let root=layout.ancestor("layout.rs").unwrap().serializable_state("count",||0usize).unwrap();
    layout.on_cleanup("metrics",||crate::record_cleanup("dashboard")).unwrap();
    view! {<section id="dashboard-layout" data-instance={layout.instance_id().unwrap()} data-renders={layout.render_count().unwrap()}>
        <aside id="dashboard-sidebar"><p class="eyebrow">"SHARED DASHBOARD SHELL"</p><nav><Link href="/dashboard">"Overview"</Link><Link href="/dashboard/settings">"Settings"</Link><Link href="/dashboard/users">"Users"</Link><Link href="/dashboard/users/42/activity">"Activity 42"</Link></nav>
        <div class="layout-state"><span>"Dashboard count"</span><output id="dashboard-count">{count.get()}</output><button id="dashboard-increment" on:click={move |_|increment.update(|n|*n+=1).unwrap()}>"Dashboard +"</button><input id="dashboard-input" aria-label="Dashboard input" placeholder="Sidebar keeps this value" /></div>
        <p>"Shared root state: "<span id="sidebar-root-count">{root.get()}</span></p></aside>
        <div id="dashboard-slot">{children}</div>
    </section>}
}
