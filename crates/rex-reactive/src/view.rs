use super::*;
use rex_vdom::{VComponent, VElement, VNode};
use std::collections::BTreeSet;
const IDENTITY: &str = "rex_reactive::View";
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorInfo {
    pub message: String,
}
impl ErrorInfo {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}
impl From<ReactiveError> for ErrorInfo {
    fn from(e: ReactiveError) -> Self {
        Self::new(e.to_string())
    }
}
impl From<String> for ErrorInfo {
    fn from(message: String) -> Self {
        Self { message }
    }
}
type Retired = RefCell<BTreeMap<(u64, String), Rc<Component>>>;
type Render = Rc<dyn Fn(&ViewContext) -> Result<VNode, ErrorInfo>>;
type Fallback = Rc<dyn Fn(&ErrorInfo, Retry) -> VNode>;
struct Component {
    id: u64,
    owner: Owner,
    observer: RefCell<Option<Rc<Observer>>>,
    render: RefCell<Render>,
    fallback: RefCell<Option<Fallback>>,
    parent: Weak<Component>,
    error: RefCell<Option<ErrorInfo>>,
    tree: RefCell<VNode>,
    children: RefCell<BTreeMap<String, Rc<Component>>>,
    seen: RefCell<BTreeSet<String>>,
    effects: RefCell<BTreeSet<String>>,
    renders: Cell<usize>,
    changed: Rc<Cell<bool>>,
    retired: Weak<Retired>,
}
impl Component {
    fn new(
        runtime: &Runtime,
        render: Render,
        fallback: Option<Fallback>,
        parent: Weak<Component>,
        changed: Rc<Cell<bool>>,
        retired: Weak<Retired>,
    ) -> Rc<Self> {
        let component = Rc::new(Self {
            id: runtime.id(),
            owner: runtime.owner(),
            observer: RefCell::new(None),
            render: RefCell::new(render),
            fallback: RefCell::new(fallback),
            parent,
            error: RefCell::new(None),
            tree: RefCell::new(VNode::Text(String::new())),
            children: RefCell::new(BTreeMap::new()),
            seen: RefCell::new(BTreeSet::new()),
            effects: RefCell::new(BTreeSet::new()),
            renders: Cell::new(0),
            changed,
            retired,
        });
        let weak = Rc::downgrade(&component);
        let observer = component
            .owner
            .scope()
            .observe(1, move || {
                if let Some(component) = weak.upgrade() {
                    component.evaluate();
                }
            })
            .expect("new component owner");
        observer.dirty.set(true);
        *component.observer.borrow_mut() = Some(observer.clone());
        observer.run().expect("initial component evaluation");
        component
    }
    fn evaluate(self: &Rc<Self>) {
        self.seen.borrow_mut().clear();
        self.renders.set(self.renders.get() + 1);
        let context = ViewContext(Rc::downgrade(self));
        // Typed errors are the portable browser boundary. Native unwind panics are
        // additionally caught; WASM panic=abort cannot be recovered by catch_unwind.
        let render = self.render.borrow().clone();
        #[cfg(not(target_arch = "wasm32"))]
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render(&context)))
            .unwrap_or_else(|_| Err(ErrorInfo::new("Component rendering failed")));
        #[cfg(target_arch = "wasm32")]
        let result = render(&context);
        let result = result.and_then(|tree| {
            let error = self
                .children
                .borrow()
                .iter()
                .filter(|(key, _)| self.seen.borrow().contains(*key))
                .find_map(|(_, child)| child.error.borrow().clone());
            match error {
                Some(error) => Err(error),
                None => Ok(tree),
            }
        });
        *self.error.borrow_mut() = None;
        let next = match result {
            Ok(tree) => tree,
            Err(error) => {
                self.seen.borrow_mut().clear();
                if let Some(fallback) = self.fallback.borrow().clone() {
                    untrack(|| fallback(&error, Retry(Rc::downgrade(self))))
                } else {
                    *self.error.borrow_mut() = Some(error);
                    if let Some(parent) = self.parent.upgrade() {
                        if let Some(observer) = parent.observer.borrow().as_ref() {
                            if !observer.running.get() {
                                parent.owner.0.runtime.enqueue(observer);
                            }
                        }
                    }
                    VNode::Text(String::new())
                }
            }
        };
        let removed = self
            .children
            .borrow()
            .keys()
            .filter(|key| !self.seen.borrow().contains(*key))
            .cloned()
            .collect::<Vec<_>>();
        for key in removed {
            let child = self.children.borrow_mut().remove(&key).unwrap();
            if let Some(retired) = self.retired.upgrade() {
                retired.borrow_mut().insert((self.id, key), child);
            }
        }
        *self.tree.borrow_mut() = next;
        self.changed.set(true);
    }
    fn snapshot(&self) -> VNode {
        fn materialize(node: &VNode, children: &BTreeMap<String, Rc<Component>>) -> VNode {
            if let VNode::Component(component) = node {
                if component.identity == IDENTITY {
                    if let Some(child) = children
                        .values()
                        .find(|child| Some(child.id.to_string().into()) == component.key)
                    {
                        return child.snapshot();
                    }
                }
            }
            let mut next = node.clone();
            match &mut next {
                VNode::Element(element) => {
                    for child in &mut element.children {
                        *child = materialize(child, children);
                    }
                }
                VNode::Fragment {
                    children: nodes, ..
                } => {
                    for child in nodes {
                        *child = materialize(child, children);
                    }
                }
                VNode::Component(component) => {
                    *component.rendered = materialize(&component.rendered, children)
                }
                VNode::Text(_) => {}
            }
            next
        }
        VNode::Component(VComponent {
            identity: IDENTITY,
            key: Some(self.id.to_string().into()),
            rendered: Box::new(materialize(&self.tree.borrow(), &self.children.borrow())),
        })
    }
}
impl Drop for Component {
    fn drop(&mut self) {
        self.children.get_mut().clear();
        self.owner.dispose();
    }
}
/// Weak render context: capturing it in an event does not retain a removed component.
#[derive(Clone)]
pub struct ViewContext(Weak<Component>);
impl ViewContext {
    pub fn scope(&self) -> Result<Scope, ReactiveError> {
        Ok(self
            .0
            .upgrade()
            .ok_or(ReactiveError::Disposed)?
            .owner
            .scope())
    }
    pub fn signal<T: Clone + 'static>(
        &self,
        key: &str,
        init: impl FnOnce() -> T,
    ) -> Result<Signal<T>, ReactiveError> {
        self.scope()?.signal(key, init)
    }
    pub fn memo<T: Clone + PartialEq + 'static>(
        &self,
        key: &str,
        compute: impl FnMut() -> T + 'static,
    ) -> Result<Memo<T>, ReactiveError> {
        self.scope()?.memo(key, compute)
    }
    pub fn effect(
        &self,
        key: &str,
        callback: impl FnMut() -> Option<Box<dyn FnOnce()>> + 'static,
    ) -> Result<(), ReactiveError> {
        let component = self.0.upgrade().ok_or(ReactiveError::Disposed)?;
        if component.effects.borrow_mut().insert(key.into()) {
            component.owner.scope().effect(callback)?;
        }
        Ok(())
    }
    pub fn renders(&self) -> usize {
        self.0.upgrade().map_or(0, |c| c.renders.get())
    }
    pub fn component(
        &self,
        key: &str,
        render: impl Fn(&ViewContext) -> Result<VNode, ErrorInfo> + 'static,
    ) -> VNode {
        self.render_child(key, None, Rc::new(render))
    }
    pub fn boundary(
        &self,
        key: &str,
        fallback: impl Fn(&ErrorInfo, Retry) -> VNode + 'static,
        render: impl Fn(&ViewContext) -> Result<VNode, ErrorInfo> + 'static,
    ) -> VNode {
        self.render_child(key, Some(Rc::new(fallback)), Rc::new(render))
    }
    fn render_child(&self, key: &str, fallback: Option<Fallback>, render: Render) -> VNode {
        let parent = self.0.upgrade().expect("component called after disposal");
        parent.seen.borrow_mut().insert(key.into());
        let existing = parent.children.borrow().get(key).cloned().or_else(|| {
            parent
                .retired
                .upgrade()
                .and_then(|retired| retired.borrow_mut().remove(&(parent.id, key.into())))
        });
        let child = if let Some(child) = existing {
            *child.render.borrow_mut() = render;
            *child.fallback.borrow_mut() = fallback;
            let observer = child.observer.borrow().as_ref().unwrap().clone();
            observer.dirty.set(true);
            observer.run().expect("child render cycle");
            child
        } else {
            let child = Component::new(
                &parent.owner.0.runtime,
                render,
                fallback,
                Rc::downgrade(&parent),
                parent.changed.clone(),
                parent.retired.clone(),
            );
            parent
                .children
                .borrow_mut()
                .insert(key.into(), child.clone());
            child
        };
        parent
            .children
            .borrow_mut()
            .insert(key.into(), child.clone());
        untrack(|| child.snapshot())
    }
}
#[derive(Clone)]
pub struct Retry(Weak<Component>);
impl Retry {
    pub fn retry(&self) -> Result<(), ReactiveError> {
        let component = self.0.upgrade().ok_or(ReactiveError::Disposed)?;
        let observer = component.observer.borrow().as_ref().unwrap().clone();
        component.owner.0.runtime.enqueue(&observer);
        Ok(())
    }
}
/// Retained component tree shared by SSR and browser adapters. Only tracked views rerender.
pub struct ViewTree {
    runtime: Runtime,
    root: Rc<Component>,
    changed: Rc<Cell<bool>>,
    retired: Rc<Retired>,
}
impl ViewTree {
    pub fn new(render: impl Fn(&ViewContext) -> Result<VNode, ErrorInfo> + 'static) -> Self {
        let runtime = Runtime::new();
        let changed = Rc::new(Cell::new(false));
        let retired = Rc::new(RefCell::new(BTreeMap::new()));
        let root = Component::new(
            &runtime,
            Rc::new(render),
            Some(Rc::new(|_, _| {
                VElement::new("main")
                    .attr("role", "alert")
                    .child("Something went wrong.")
                    .build()
            })),
            Weak::new(),
            changed.clone(),
            Rc::downgrade(&retired),
        );
        Self {
            runtime,
            root,
            changed,
            retired,
        }
    }
    /// Dispose removed scopes only after the new tree has actually committed.
    pub fn commit(&self) {
        for (_, component) in std::mem::take(&mut *self.retired.borrow_mut())
            .into_iter()
            .rev()
        {
            drop(component);
        }
    }
    pub fn runtime(&self) -> Runtime {
        self.runtime.clone()
    }
    pub fn snapshot(&self) -> VNode {
        fn normalize(node: &mut VNode) {
            let children = match node {
                VNode::Element(e) => &mut e.children,
                VNode::Fragment { children, .. } => children,
                VNode::Component(c) => {
                    normalize(&mut c.rendered);
                    return;
                }
                VNode::Text(_) => return,
            };
            if children.iter().any(|c| c.key().is_some()) {
                for (index, child) in children.iter_mut().enumerate() {
                    if child.key().is_none() {
                        *child = child.clone().with_key(format!("__rex_static:{index}"));
                    }
                }
            }
            for child in children {
                normalize(child);
            }
        }
        let mut node = self.root.snapshot();
        normalize(&mut node);
        node
    }
    pub fn flush_views(&self) -> Result<Option<VNode>, ReactiveError> {
        self.runtime.flush_computations()?;
        Ok(if self.changed.replace(false) {
            Some(self.snapshot())
        } else {
            None
        })
    }
    pub fn flush(&self) -> Result<Option<VNode>, ReactiveError> {
        self.runtime.flush_computations()?;
        self.commit();
        self.runtime.flush()?;
        Ok(if self.changed.replace(false) {
            Some(self.snapshot())
        } else {
            None
        })
    }
    pub fn renders(&self) -> usize {
        self.root.renders.get()
    }
}
