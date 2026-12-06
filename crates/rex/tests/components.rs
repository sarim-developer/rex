use rex::prelude::*;

#[component]
fn Greeting(name: String, excited: bool) -> Element {
    view! { <h1 class="greeting">{format!("Hello, {name}{}", if excited { "!" } else { "." })}</h1> }
}
#[component]
fn Panel(children: Element) -> Element {
    view! { <section>{children}</section> }
}
#[component]
fn Empty() -> Element {
    view! {}
}

#[test]
fn expands_nested_components_and_typed_properties() {
    let tree = view! { <Panel><Greeting name="Developer" excited={true} /></Panel> };
    assert!(matches!(tree, VNode::Component(_)));
    assert_eq!(
        rex::render_to_string(&tree).unwrap(),
        "<section><h1 class=\"greeting\">Hello, Developer!</h1></section>"
    );
    let tree = rex::render_component::<Greeting>(GreetingProps {
        name: "REX".into(),
        excited: false,
    });
    assert_eq!(
        rex::render_to_string(&tree).unwrap(),
        "<h1 class=\"greeting\">Hello, REX.</h1>"
    );
}
#[test]
fn expands_fragments_conditionals_optional_nodes_and_iteration() {
    let visible = true;
    let maybe = Some("optional");
    let items = [1, 2, 3];
    let tree = view! {
        <>
            {if visible { view! { <p>"visible"</p> } } else { view! {} }}
            {maybe}
            <ul>{items.iter().map(|i| view! { <li key={i}>{*i}</li> }).collect::<Vec<_>>()}</ul>
            <Empty />
        </>
    };
    assert_eq!(
        rex::render_to_string(&tree).unwrap(),
        "<p>visible</p>optional<ul><li>1</li><li>2</li><li>3</li></ul>"
    );
    assert!(rex::vdom::diff(&tree, &tree).unwrap().is_empty());
}
#[test]
fn handles_boolean_optional_hyphenated_attributes_and_dom_properties() {
    let tree = view! { <input aria-label="Name" disabled={false} required title={None::<String>} prop:value={"REX"} prop:checked={true} /> };
    assert_eq!(
        rex::render_to_string(&tree).unwrap(),
        "<input aria-label=\"Name\" checked=\"\" required=\"\" value=\"REX\">"
    );
}
#[test]
fn keys_are_identity_metadata_not_html_attributes() {
    let a = view! { <Greeting key="a" name="REX" excited={true} /> };
    let b = view! { <Greeting key="b" name="REX" excited={true} /> };
    assert!(matches!(
        rex::vdom::diff(&a, &b).unwrap().as_slice(),
        [rex::vdom::Patch::ReplaceNode { .. }]
    ));
    assert!(!rex::render_to_string(&a).unwrap().contains("key="));
}
#[test]
fn supports_component_paths_and_custom_html_elements() {
    mod nested {
        use rex::prelude::*;
        #[component]
        pub fn Child() -> Element {
            view! { <rex-label data-kind="custom">"hello"</rex-label> }
        }
    }
    assert_eq!(
        rex::render_to_string(&view! { <nested::Child /> }).unwrap(),
        "<rex-label data-kind=\"custom\">hello</rex-label>"
    );
}

#[test]
fn event_macro_binds_rust_callbacks_without_serializing_them() {
    use std::{cell::Cell, rc::Rc};
    let calls = Rc::new(Cell::new(0));
    let c = calls.clone();
    fn noop(_: UiEvent) {}
    let tree = view! { <button on:click={move |e| { assert_eq!(e.kind,"click"); c.set(c.get()+1); }} on:focus=noop>"Click"</button> };
    let VNode::Element(element) = &tree else {
        panic!()
    };
    element.events["click"].emit(UiEvent::new("click"));
    assert_eq!(calls.get(), 1);
    assert_eq!(
        rex::render_to_string(&tree).unwrap(),
        "<button>Click</button>"
    );
}
