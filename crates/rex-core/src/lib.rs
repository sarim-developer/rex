//! Component contracts; no browser or native server dependencies.
pub use rex_vdom::{IntoVNode, VNode};
pub type Element = VNode;

/// A stateless render definition. The router owns persistent state scopes for file layouts.
pub trait Component: 'static {
    type Props;
    fn render(props: Self::Props) -> Element;
}

/// Evaluate a component into an immutable, identity-bearing render snapshot.
pub fn render_component<C: Component>(props: C::Props) -> Element {
    VNode::Component(rex_vdom::VComponent {
        identity: std::any::type_name::<C>(),
        key: None,
        rendered: Box::new(C::render(props)),
    })
}
