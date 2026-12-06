//! Owned, browser-independent render snapshots and reconciliation operations.
use std::collections::BTreeMap;

mod diff;
mod event;
pub use diff::{diff, DiffError, Patch, Path};
pub use event::{EventHandler, UiEvent};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key(pub String);
impl<T: ToString> From<T> for Key {
    fn from(value: T) -> Self {
        Self(value.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertyValue {
    Text(String),
    Bool(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VElement {
    pub tag: String,
    pub key: Option<Key>,
    pub attributes: BTreeMap<String, String>,
    pub properties: BTreeMap<String, PropertyValue>,
    pub events: BTreeMap<String, EventHandler>,
    pub children: Vec<VNode>,
}
impl VElement {
    pub fn new(tag: impl Into<String>) -> Self {
        Self {
            tag: tag.into(),
            key: None,
            attributes: BTreeMap::new(),
            properties: BTreeMap::new(),
            events: BTreeMap::new(),
            children: vec![],
        }
    }
    pub fn attr(mut self, name: impl Into<String>, value: impl ToString) -> Self {
        self.attributes.insert(name.into(), value.to_string());
        self
    }
    pub fn bool_attr(self, name: impl Into<String>, enabled: bool) -> Self {
        self.attribute(name, enabled)
    }
    pub fn property(mut self, name: impl Into<String>, value: PropertyValue) -> Self {
        self.properties.insert(name.into(), value);
        self
    }
    pub fn on(mut self, name: impl Into<String>, handler: impl Fn(UiEvent) + 'static) -> Self {
        self.events.insert(name.into(), EventHandler::new(handler));
        self
    }
    pub fn event(mut self, name: impl Into<String>, handler: EventHandler) -> Self {
        self.events.insert(name.into(), handler);
        self
    }
    pub fn child(mut self, child: impl IntoVNode) -> Self {
        self.children.push(child.into_vnode());
        self
    }
    pub fn build(self) -> VNode {
        VNode::Element(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VComponent {
    /// Fully qualified Rust type name, not a user-visible label.
    pub identity: &'static str,
    pub key: Option<Key>,
    pub rendered: Box<VNode>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VNode {
    Element(VElement),
    Text(String),
    Fragment {
        key: Option<Key>,
        children: Vec<VNode>,
    },
    Component(VComponent),
}
impl VNode {
    pub fn text(value: impl ToString) -> Self {
        Self::Text(value.to_string())
    }
    pub fn fragment(children: impl IntoIterator<Item = VNode>) -> Self {
        Self::Fragment {
            key: None,
            children: children.into_iter().collect(),
        }
    }
    pub fn key(&self) -> Option<&Key> {
        match self {
            Self::Element(e) => e.key.as_ref(),
            Self::Fragment { key, .. } => key.as_ref(),
            Self::Component(c) => c.key.as_ref(),
            Self::Text(_) => None,
        }
    }
    pub fn with_key(mut self, key: impl Into<Key>) -> Self {
        let key = Some(key.into());
        match &mut self {
            Self::Element(e) => e.key = key,
            Self::Fragment { key: k, .. } => *k = key,
            Self::Component(c) => c.key = key,
            Self::Text(_) => {
                return Self::Fragment {
                    key,
                    children: vec![self],
                }
            }
        }
        self
    }
    pub fn children(&self) -> &[VNode] {
        match self {
            Self::Element(e) => &e.children,
            Self::Fragment { children, .. } => children,
            Self::Component(c) => std::slice::from_ref(&c.rendered),
            Self::Text(_) => &[],
        }
    }
}

/// Expressions in `view!` convert through this trait. Iterators should be collected into a Vec.
pub trait IntoVNode {
    fn into_vnode(self) -> VNode;
}
impl IntoVNode for VNode {
    fn into_vnode(self) -> VNode {
        self
    }
}
impl IntoVNode for VElement {
    fn into_vnode(self) -> VNode {
        self.build()
    }
}
impl IntoVNode for &str {
    fn into_vnode(self) -> VNode {
        VNode::text(self)
    }
}
impl IntoVNode for String {
    fn into_vnode(self) -> VNode {
        VNode::Text(self)
    }
}
impl IntoVNode for &String {
    fn into_vnode(self) -> VNode {
        VNode::text(self)
    }
}
impl<T: IntoVNode> IntoVNode for Option<T> {
    fn into_vnode(self) -> VNode {
        VNode::fragment(self.into_iter().map(IntoVNode::into_vnode))
    }
}
impl<T: IntoVNode> IntoVNode for Vec<T> {
    fn into_vnode(self) -> VNode {
        VNode::fragment(self.into_iter().map(IntoVNode::into_vnode))
    }
}
macro_rules! text_values { ($($t:ty),*) => { $(impl IntoVNode for $t { fn into_vnode(self) -> VNode { VNode::text(self) } })* }; }
text_values!(bool, char, u8, u16, u32, u64, usize, i8, i16, i32, i64, isize, f32, f64);

pub trait IntoAttribute {
    fn into_attribute(self) -> Option<String>;
}
impl IntoAttribute for String {
    fn into_attribute(self) -> Option<String> {
        Some(self)
    }
}
impl IntoAttribute for &str {
    fn into_attribute(self) -> Option<String> {
        Some(self.to_owned())
    }
}
impl IntoAttribute for &String {
    fn into_attribute(self) -> Option<String> {
        Some(self.clone())
    }
}
impl IntoAttribute for bool {
    fn into_attribute(self) -> Option<String> {
        self.then(String::new)
    }
}
impl<T: IntoAttribute> IntoAttribute for Option<T> {
    fn into_attribute(self) -> Option<String> {
        self.and_then(IntoAttribute::into_attribute)
    }
}
impl VElement {
    pub fn attribute(mut self, name: impl Into<String>, value: impl IntoAttribute) -> Self {
        let name = name.into();
        if let Some(value) = value.into_attribute() {
            self.attributes.insert(name, value);
        } else {
            self.attributes.remove(&name);
        }
        self
    }
}
impl From<String> for PropertyValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}
impl From<&str> for PropertyValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}
impl From<bool> for PropertyValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

macro_rules! numeric_attributes {
    ($($t:ty),*) => { $(impl IntoAttribute for $t {
        fn into_attribute(self) -> Option<String> { Some(self.to_string()) }
    })* };
}
numeric_attributes!(char, u8, u16, u32, u64, usize, i8, i16, i32, i64, isize, f32, f64);
