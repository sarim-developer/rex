use rex::prelude::*;
#[layout]
pub fn Layout(children:Element,layout:LayoutContext)->Element {
    let demo=layout.reactive("demo",crate::reactive_demo::render).expect("reactive view");
    view!{<section id="reactive-layout">{demo}<div>{children}</div></section>}
}
