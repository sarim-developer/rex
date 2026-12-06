//! Persistent layout scopes and route composition, independent of browser bindings.
use crate::{RouteContext, RouteError, RouteRegistry};
use rex_vdom::{VComponent, VNode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
};

const OUTLET: &str = "rex_router::LayoutOutlet";
type SerializedSlots = BTreeMap<String, Value>;
type SlotSerializer = Box<dyn Fn() -> Result<Value, LayoutError>>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SerializedLayout {
    pub id: String,
    pub params: BTreeMap<String, String>,
    pub instance: u64,
    pub revision: u64,
    pub renders: usize,
    pub values: SerializedSlots,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HydrationState {
    pub version: u32,
    pub pathname: String,
    pub search: String,
    pub layouts: Vec<SerializedLayout>,
}
impl HydrationState {
    pub fn validate(&self) -> Result<(), RouteError> {
        if self.version != 1 || self.layouts.len() > 128 || !self.pathname.starts_with('/') {
            return Err(route_error("unsupported/invalid hydration state"));
        }
        let mut ids = std::collections::BTreeSet::new();
        for layout in &self.layouts {
            if layout.instance == 0
                || layout.instance == u64::MAX
                || layout.renders == 0
                || !ids.insert(layout.instance)
            {
                return Err(route_error("invalid hydration layout identity"));
            }
        }
        Ok(())
    }
}

type Dependencies = BTreeMap<u64, (Weak<Scope>, u64)>;
thread_local! {
    static NEXT_ID:Cell<u64>=const {Cell::new(1)};
    static READS:RefCell<Option<Dependencies>>=const {RefCell::new(None)};
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    Disposed,
    TypeMismatch(String),
    MutationDuringRender,
    InvalidOutlet(String),
    Serialization(String),
}
impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "REX layout error: {self:?}")
    }
}
impl std::error::Error for LayoutError {}
fn route_error(error: impl std::fmt::Display) -> RouteError {
    RouteError::InvalidLayout(error.to_string())
}
struct Scope {
    id: u64,
    name: &'static str,
    params: BTreeMap<String, String>,
    parents: Vec<LayoutContext>,
    values: RefCell<BTreeMap<String, Rc<dyn Any>>>,
    cleanup: RefCell<BTreeMap<String, Box<dyn FnOnce()>>>,
    seed: RefCell<SerializedSlots>,
    serialization_error: RefCell<Option<String>>,
    serializers: RefCell<BTreeMap<String, SlotSerializer>>,
    revision: Cell<u64>,
    renders: Cell<usize>,
    alive: Cell<bool>,
    notify: Rc<dyn Fn()>,
    reactive: RefCell<BTreeMap<String, Rc<rex_reactive::ViewTree>>>,
}
impl Drop for Scope {
    fn drop(&mut self) {
        self.alive.set(false);
        self.reactive.get_mut().clear();
        for (_, cleanup) in std::mem::take(self.cleanup.get_mut()) {
            cleanup();
        }
    }
}
/// Weak view of one mounted layout scope. Capturing it in handlers cannot retain the instance.
#[derive(Clone)]
pub struct LayoutContext(Weak<Scope>);
impl std::fmt::Debug for LayoutContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LayoutContext")
            .field(&self.0.upgrade().map(|s| (s.name, s.id)))
            .finish()
    }
}
impl PartialEq for LayoutContext {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}
impl Eq for LayoutContext {}
impl LayoutContext {
    fn owner(&self) -> Result<Rc<Scope>, LayoutError> {
        self.0
            .upgrade()
            .filter(|s| s.alive.get())
            .ok_or(LayoutError::Disposed)
    }
    pub fn name(&self) -> Option<&'static str> {
        self.0.upgrade().map(|s| s.name)
    }
    pub fn instance_id(&self) -> Result<u64, LayoutError> {
        Ok(self.owner()?.id)
    }
    pub fn render_count(&self) -> Result<usize, LayoutError> {
        Ok(self.owner()?.renders.get())
    }
    pub fn param(&self, name: &str) -> Option<String> {
        self.0.upgrade().and_then(|s| s.params.get(name).cloned())
    }
    pub fn ancestor(&self, id: &str) -> Option<Self> {
        self.0.upgrade().and_then(|s| {
            s.parents
                .iter()
                .find(|p| p.0.upgrade().is_some_and(|s| s.name == id))
                .cloned()
        })
    }
    pub fn take_reactive_errors(
        &self,
        key: &str,
    ) -> Result<Vec<rex_reactive::ReactiveError>, LayoutError> {
        let scope = self.owner()?;
        let result = scope
            .reactive
            .borrow()
            .get(key)
            .map(|tree| tree.runtime().take_errors())
            .unwrap_or_default();
        Ok(result)
    }
    /// Retain a dependency-tracked component tree for this layout's lifetime.
    /// Use a dedicated nested layout when the tree should be disposed on page exit.
    pub fn reactive(
        &self,
        key: &str,
        render: impl Fn(&rex_reactive::ViewContext) -> Result<VNode, rex_reactive::ErrorInfo> + 'static,
    ) -> Result<VNode, LayoutError> {
        let scope = self.owner()?;
        READS.with(|reads| {
            if let Some(reads) = reads.borrow_mut().as_mut() {
                reads.insert(scope.id, (Rc::downgrade(&scope), scope.revision.get()));
            }
        });
        let existing = scope.reactive.borrow().get(key).cloned();
        let tree = if let Some(tree) = existing {
            tree
        } else {
            let tree = Rc::new(rex_reactive::ViewTree::new(render));
            scope.reactive.borrow_mut().insert(key.into(), tree.clone());
            #[cfg(target_arch = "wasm32")]
            {
                let weak = Rc::downgrade(&scope);
                tree.runtime().set_scheduler(move || {
                    if let Some(scope) = weak.upgrade().filter(|s| s.alive.get()) {
                        scope.revision.set(scope.revision.get().wrapping_add(1));
                        (scope.notify)();
                    }
                });
            }
            tree
        };
        tree.runtime()
            .flush_computations()
            .map_err(|e| LayoutError::InvalidOutlet(e.to_string()))?;
        Ok(VNode::Component(VComponent {
            identity: "rex_router::ReactiveTree",
            key: None,
            rendered: Box::new(tree.snapshot()),
        }))
    }
    /// The initializer runs once per named slot in this mounted instance.
    pub fn state<T: 'static>(
        &self,
        key: &str,
        init: impl FnOnce() -> T,
    ) -> Result<LayoutState<T>, LayoutError> {
        let scope = self.owner()?;
        let existing = scope.values.borrow().get(key).cloned();
        let value = if let Some(value) = existing {
            value
                .downcast::<RefCell<T>>()
                .map_err(|_| LayoutError::TypeMismatch(key.into()))?
        } else {
            if scope.seed.borrow_mut().remove(key).is_some() {
                *scope.serialization_error.borrow_mut() =
                    Some(format!("slot {key} must use serializable_state"));
            }
            let value = Rc::new(RefCell::new(init()));
            scope.values.borrow_mut().insert(key.into(), value.clone());
            value
        };
        Ok(LayoutState {
            value,
            owner: Rc::downgrade(&scope),
        })
    }
    /// Explicitly opt this slot into server-to-browser state transfer.
    pub fn serializable_state<T: Serialize + DeserializeOwned + 'static>(
        &self,
        key: &str,
        init: impl FnOnce() -> T,
    ) -> Result<LayoutState<T>, LayoutError> {
        let scope = self.owner()?;
        let existing = scope.values.borrow().get(key).cloned();
        let value = if let Some(value) = existing {
            value
                .downcast::<RefCell<T>>()
                .map_err(|_| LayoutError::TypeMismatch(key.into()))?
        } else {
            let seed = scope.seed.borrow_mut().remove(key);
            let initial = if let Some(value) = seed {
                match serde_json::from_value(value) {
                    Ok(value) => value,
                    Err(error) => {
                        *scope.serialization_error.borrow_mut() =
                            Some(format!("slot {key}: {error}"));
                        init()
                    }
                }
            } else {
                init()
            };
            let value = Rc::new(RefCell::new(initial));
            scope.values.borrow_mut().insert(key.into(), value.clone());
            value
        };
        let weak = Rc::downgrade(&value);
        scope
            .serializers
            .borrow_mut()
            .entry(key.into())
            .or_insert_with(|| {
                Box::new(move || {
                    let value = weak.upgrade().ok_or(LayoutError::Disposed)?;
                    let serialized = serde_json::to_value(&*value.borrow())
                        .map_err(|e| LayoutError::Serialization(e.to_string()));
                    serialized
                })
            });
        Ok(LayoutState {
            value,
            owner: Rc::downgrade(&scope),
        })
    }
    /// A keyed cleanup is registered once, even when the layout renders again.
    pub fn on_cleanup(
        &self,
        key: &str,
        cleanup: impl FnOnce() + 'static,
    ) -> Result<(), LayoutError> {
        self.owner()?
            .cleanup
            .borrow_mut()
            .entry(key.into())
            .or_insert_with(|| Box::new(cleanup));
        Ok(())
    }
    pub fn is_alive(&self) -> bool {
        self.0.upgrade().is_some_and(|s| s.alive.get())
    }
}
pub struct LayoutState<T> {
    value: Rc<RefCell<T>>,
    owner: Weak<Scope>,
}
impl<T> Clone for LayoutState<T> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            owner: self.owner.clone(),
        }
    }
}
impl<T> LayoutState<T> {
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        if let Some(owner) = self.owner.upgrade() {
            READS.with(|reads| {
                if let Some(reads) = reads.borrow_mut().as_mut() {
                    reads.insert(owner.id, (Rc::downgrade(&owner), owner.revision.get()));
                }
            });
        }
        self.value.borrow().clone()
    }
    pub fn update(&self, change: impl FnOnce(&mut T)) -> Result<(), LayoutError> {
        if READS.with(|reads| reads.borrow().is_some()) {
            return Err(LayoutError::MutationDuringRender);
        }
        let owner = self
            .owner
            .upgrade()
            .filter(|s| s.alive.get())
            .ok_or(LayoutError::Disposed)?;
        change(&mut self.value.borrow_mut());
        owner.revision.set(
            owner
                .revision
                .get()
                .checked_add(1)
                .expect("layout revision exhausted"),
        );
        (owner.notify)();
        Ok(())
    }
    pub fn set(&self, value: T) -> Result<(), LayoutError> {
        self.update(|old| *old = value)
    }
    pub fn is_alive(&self) -> bool {
        self.owner.upgrade().is_some_and(|s| s.alive.get())
    }
}
struct ReadGuard(Option<Dependencies>);
impl Drop for ReadGuard {
    fn drop(&mut self) {
        READS.with(|reads| *reads.borrow_mut() = self.0.take());
    }
}
fn capture<T>(render: impl FnOnce() -> T) -> (T, Dependencies) {
    let previous = READS.with(|reads| reads.borrow_mut().replace(BTreeMap::new()));
    let _guard = ReadGuard(previous);
    let value = render();
    let dependencies = READS.with(|reads| reads.borrow_mut().take().unwrap());
    (value, dependencies)
}
fn dirty(dependencies: &Dependencies) -> bool {
    dependencies.values().any(|(scope, revision)| {
        scope
            .upgrade()
            .is_none_or(|scope| scope.revision.get() != *revision)
    })
}

#[derive(Clone, Copy)]
pub struct LayoutDefinition {
    pub id: &'static str,
    pub pattern: &'static str,
    pub render: fn(VNode, LayoutContext) -> VNode,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Identity {
    id: &'static str,
    params: BTreeMap<String, String>,
}
struct Template {
    node: VNode,
    path: Vec<usize>,
    signature: Vec<String>,
    revision: u64,
    deps: Dependencies,
}
struct Instance {
    identity: Identity,
    definition: LayoutDefinition,
    scope: Rc<Scope>,
    template: RefCell<Option<Template>>,
}
// Drop partially prepared chains in lifecycle order even when preparation returns early.
struct CandidateInstances(Vec<Rc<Instance>>);
impl std::ops::Deref for CandidateInstances {
    type Target = Vec<Rc<Instance>>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for CandidateInstances {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Drop for CandidateInstances {
    fn drop(&mut self) {
        while let Some(instance) = self.0.pop() {
            drop(instance);
        }
    }
}
impl Instance {
    fn template(&self) -> Result<VNode, RouteError> {
        let mut cached = self.template.borrow_mut();
        let redraw = cached
            .as_ref()
            .is_none_or(|t| t.revision != self.scope.revision.get() || dirty(&t.deps));
        if redraw {
            self.scope.renders.set(self.scope.renders.get() + 1);
            let (node, deps) = capture(|| {
                (self.definition.render)(outlet(), LayoutContext(Rc::downgrade(&self.scope)))
            });
            let mut paths = vec![];
            find_outlets(&node, &mut vec![], &mut paths);
            if paths.len() != 1 {
                return Err(route_error(LayoutError::InvalidOutlet(format!(
                    "{} must render children exactly once",
                    self.identity.id
                ))));
            }
            let path = paths.pop().unwrap();
            let signature = signature(&node, &path)?;
            if cached
                .as_ref()
                .is_some_and(|old| old.path != path || old.signature != signature)
            {
                return Err(route_error(LayoutError::InvalidOutlet(format!(
                    "{} changed the mounted outlet ancestry/location",
                    self.identity.id
                ))));
            }
            *cached = Some(Template {
                node,
                path,
                signature,
                revision: self.scope.revision.get(),
                deps,
            });
        }
        Ok(cached.as_ref().unwrap().node.clone())
    }
}
fn outlet() -> VNode {
    VNode::Component(VComponent {
        identity: OUTLET,
        key: None,
        rendered: Box::new(VNode::fragment([])),
    })
}
fn find_outlets(node: &VNode, path: &mut Vec<usize>, paths: &mut Vec<Vec<usize>>) {
    if matches!(node,VNode::Component(c) if c.identity==OUTLET) {
        paths.push(path.clone());
        return;
    }
    for (i, child) in node.children().iter().enumerate() {
        path.push(i);
        find_outlets(child, path, paths);
        path.pop();
    }
}
fn signature(node: &VNode, path: &[usize]) -> Result<Vec<String>, RouteError> {
    let kind = match node {
        VNode::Element(e) => format!("element:{}:{:?}", e.tag, e.key),
        VNode::Component(c) => format!("component:{}:{:?}", c.identity, c.key),
        VNode::Fragment { key, .. } => format!("fragment:{key:?}"),
        VNode::Text(_) => "text".into(),
    };
    let mut result = vec![kind];
    if !path.is_empty() {
        result.extend(signature(
            node.children()
                .get(path[0])
                .ok_or_else(|| route_error("missing layout outlet"))?,
            &path[1..],
        )?);
    }
    Ok(result)
}
fn fill(node: &mut VNode, child: &VNode) {
    if let VNode::Component(c) = node {
        if c.identity == OUTLET {
            *c.rendered = child.clone();
            return;
        }
    }
    match node {
        VNode::Element(e) => {
            for n in &mut e.children {
                fill(n, child)
            }
        }
        VNode::Fragment { children, .. } => {
            for n in children {
                fill(n, child)
            }
        }
        VNode::Component(c) => fill(&mut c.rendered, child),
        VNode::Text(_) => {}
    }
}
fn compose(instances: &[Rc<Instance>], page: &VNode) -> Result<VNode, RouteError> {
    let mut child = page.clone();
    for instance in instances.iter().rev() {
        let mut node = instance.template()?;
        fill(&mut node, &child);
        child = node.with_key(format!(
            "layout:{}:{}",
            instance.identity.id, instance.scope.id
        ));
    }
    Ok(child)
}
pub struct PreparedRoute {
    pub context: RouteContext,
    pub tree: VNode,
    instances: Vec<Rc<Instance>>,
    page: VNode,
    deps: Dependencies,
    renderer: fn(RouteContext) -> VNode,
    versions: BTreeMap<u64, u64>,
}
/// Owns active layout instances. Preparing a transition does not dispose the active chain.
pub struct LayoutSession {
    active: Vec<Rc<Instance>>,
    page: Option<VNode>,
    context: Option<RouteContext>,
    deps: Dependencies,
    renderer: Option<fn(RouteContext) -> VNode>,
    versions: BTreeMap<u64, u64>,
    notify: Rc<dyn Fn()>,
    hydration: Option<HydrationState>,
    initial: BTreeMap<String, SerializedSlots>,
}
impl Default for LayoutSession {
    fn default() -> Self {
        Self::new()
    }
}
impl LayoutSession {
    pub fn new() -> Self {
        Self {
            active: vec![],
            page: None,
            context: None,
            deps: BTreeMap::new(),
            renderer: None,
            versions: BTreeMap::new(),
            notify: Rc::new(|| {}),
            hydration: None,
            initial: BTreeMap::new(),
        }
    }
    pub fn from_hydration(state: HydrationState) -> Result<Self, RouteError> {
        state.validate()?;
        let mut session = Self::new();
        session.hydration = Some(state);
        Ok(session)
    }
    /// Request-local server values. Only serializable_state slots may consume them.
    pub fn seed_state(&mut self, layout: &str, key: &str, value: Value) {
        self.initial
            .entry(layout.into())
            .or_default()
            .insert(key.into(), value);
    }
    pub fn hydration_state(&self) -> Result<HydrationState, RouteError> {
        let context = self
            .context
            .as_ref()
            .ok_or_else(|| route_error("no active route"))?;
        let mut layouts = vec![];
        for instance in &self.active {
            let mut values = BTreeMap::new();
            for (key, serialize) in instance.scope.serializers.borrow().iter() {
                values.insert(key.clone(), serialize().map_err(route_error)?);
            }
            layouts.push(SerializedLayout {
                id: instance.identity.id.into(),
                params: instance.identity.params.clone(),
                instance: instance.scope.id,
                revision: instance.scope.revision.get(),
                renders: instance.scope.renders.get(),
                values,
            });
        }
        Ok(HydrationState {
            version: 1,
            pathname: context.pathname.clone(),
            search: context.search.clone(),
            layouts,
        })
    }
    /// Set before preparing the first route. The callback must not retain this session's owner.
    pub fn set_invalidator(&mut self, notify: impl Fn() + 'static) {
        self.notify = Rc::new(notify);
    }
    pub fn prepare(
        &self,
        registry: &RouteRegistry,
        context: RouteContext,
    ) -> Result<PreparedRoute, RouteError> {
        let crate::ResolvedRoute {
            mut context,
            renderer,
            layouts: definitions,
        } = registry.resolve(context)?;
        if let Some(seed) = &self.hydration {
            if seed.pathname != context.pathname
                || seed.search != context.search
                || seed.layouts.len() != definitions.len()
            {
                return Err(route_error(
                    "hydration route/build does not match this document",
                ));
            }
        }
        let mut instances = CandidateInstances(vec![]);
        let mut parents = vec![];
        let mut reuse = true;
        for (i, definition) in definitions.iter().enumerate() {
            let pattern = crate::RoutePattern::parse(definition.pattern)?;
            let mut params = BTreeMap::new();
            for name in pattern.parameter_names() {
                params.insert(
                    name.to_owned(),
                    context
                        .params
                        .get(name)
                        .cloned()
                        .ok_or_else(|| route_error(format!("missing layout parameter {name}")))?,
                );
            }
            let identity = Identity {
                id: definition.id,
                params,
            };
            let instance = if reuse
                && self
                    .active
                    .get(i)
                    .is_some_and(|old| old.identity == identity)
            {
                self.active[i].clone()
            } else {
                reuse = false;
                let seed = self.hydration.as_ref().and_then(|seed| seed.layouts.get(i));
                if seed.is_some_and(|seed| seed.id != identity.id || seed.params != identity.params)
                {
                    return Err(route_error(
                        "hydration layout chain does not match registry",
                    ));
                }
                let id = if let Some(seed) = seed {
                    NEXT_ID.with(|next| next.set(next.get().max(seed.instance + 1)));
                    seed.instance
                } else {
                    NEXT_ID.with(|id| {
                        let value = id.get();
                        id.set(value.checked_add(1).expect("layout instance ids exhausted"));
                        value
                    })
                };
                let scope = Rc::new(Scope {
                    id,
                    name: definition.id,
                    params: identity.params.clone(),
                    parents: parents.clone(),
                    values: RefCell::new(BTreeMap::new()),
                    cleanup: RefCell::new(BTreeMap::new()),
                    seed: RefCell::new(
                        seed.map(|s| s.values.clone())
                            .or_else(|| self.initial.get(definition.id).cloned())
                            .unwrap_or_default(),
                    ),
                    serializers: RefCell::new(BTreeMap::new()),
                    serialization_error: RefCell::new(None),
                    revision: Cell::new(seed.map_or(0, |s| s.revision)),
                    renders: Cell::new(seed.map_or(0, |s| s.renders - 1)),
                    alive: Cell::new(true),
                    notify: self.notify.clone(),
                    reactive: RefCell::new(BTreeMap::new()),
                });
                Rc::new(Instance {
                    identity,
                    definition: *definition,
                    scope,
                    template: RefCell::new(None),
                })
            };
            // Initialize parent scopes/templates before descendants/page read shared state.
            instance.template()?;
            if let Some(error) = instance.scope.serialization_error.borrow().as_ref() {
                return Err(route_error(error));
            }
            if !instance.scope.seed.borrow().is_empty() {
                return Err(route_error("unconsumed serialized layout state"));
            }
            parents.push(LayoutContext(Rc::downgrade(&instance.scope)));
            instances.push(instance);
        }
        context.layouts = parents;
        let (page, deps) = capture(|| renderer(context.clone()).with_key(context.pathname.clone()));
        if instances.iter().any(|i| !i.scope.seed.borrow().is_empty()) {
            return Err(route_error("unconsumed initial state"));
        }
        let tree = compose(&instances, &page)?;
        let versions = instances
            .iter()
            .map(|i| (i.scope.id, i.scope.revision.get()))
            .collect();
        Ok(PreparedRoute {
            context,
            tree,
            instances: std::mem::take(&mut instances.0),
            page,
            deps,
            renderer,
            versions,
        })
    }
    pub fn refresh(&self) -> Result<Option<PreparedRoute>, RouteError> {
        if !self
            .active
            .iter()
            .any(|i| self.versions.get(&i.scope.id) != Some(&i.scope.revision.get()))
        {
            return Ok(None);
        }
        for instance in &self.active {
            instance.template()?;
        }
        let context = self.context.clone().expect("active layout context");
        let renderer = self.renderer.unwrap();
        let (page, deps) = if dirty(&self.deps) {
            capture(|| renderer(context.clone()).with_key(context.pathname.clone()))
        } else {
            (self.page.clone().unwrap(), self.deps.clone())
        };
        let tree = compose(&self.active, &page)?;
        let versions = self
            .active
            .iter()
            .map(|i| (i.scope.id, i.scope.revision.get()))
            .collect();
        Ok(Some(PreparedRoute {
            context,
            tree,
            instances: self.active.clone(),
            page,
            deps,
            renderer,
            versions,
        }))
    }
    /// Run browser effects only after the corresponding DOM commit.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn flush_reactive_effects(&self) -> Result<(), RouteError> {
        let trees = self
            .active
            .iter()
            .flat_map(|i| {
                i.scope
                    .reactive
                    .borrow()
                    .values()
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        for tree in trees {
            tree.runtime().flush_effects().map_err(route_error)?;
        }
        Ok(())
    }
    /// Call only after the destination tree was applied successfully to the DOM.
    pub fn commit(&mut self, mut prepared: PreparedRoute) {
        self.hydration = None;
        self.initial.clear();
        let previous = std::mem::replace(&mut self.active, std::mem::take(&mut prepared.instances));
        self.page = Some(std::mem::replace(&mut prepared.page, VNode::fragment([])));
        self.context = Some(std::mem::take(&mut prepared.context));
        self.deps = std::mem::take(&mut prepared.deps);
        self.renderer = Some(prepared.renderer);
        self.versions = std::mem::take(&mut prepared.versions);
        for instance in &self.active {
            for tree in instance.scope.reactive.borrow().values() {
                tree.commit();
            }
        }
        for instance in previous.into_iter().rev() {
            drop(instance);
        }
    }
}

impl Drop for LayoutSession {
    fn drop(&mut self) {
        while let Some(instance) = self.active.pop() {
            drop(instance);
        }
    }
}
impl Drop for PreparedRoute {
    fn drop(&mut self) {
        while let Some(instance) = self.instances.pop() {
            drop(instance);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RouteDefinition;
    use rex_vdom::VElement;
    thread_local! {static PAGES:Cell<usize>=const {Cell::new(0)};}
    fn root(children: VNode, layout: LayoutContext) -> VNode {
        let count = layout.state("count", || 0usize).unwrap();
        VElement::new("div")
            .child(format!("root={}", count.get()))
            .child(children)
            .build()
    }
    fn shell(children: VNode, layout: LayoutContext) -> VNode {
        let count = layout.state("count", || 0usize).unwrap();
        VElement::new("section")
            .child(format!("shell={}", count.get()))
            .child(children)
            .build()
    }
    fn page(route: RouteContext) -> VNode {
        PAGES.with(|n| n.set(n.get() + 1));
        let root = route
            .layout("root")
            .unwrap()
            .state("count", || 0usize)
            .unwrap();
        VNode::text(format!("page-root={}", root.get()))
    }
    const ROOT: LayoutDefinition = LayoutDefinition {
        id: "root",
        pattern: "/",
        render: root,
    };
    const DASH: LayoutDefinition = LayoutDefinition {
        id: "dash",
        pattern: "/dashboard",
        render: shell,
    };
    const USERS: LayoutDefinition = LayoutDefinition {
        id: "users",
        pattern: "/dashboard/users",
        render: shell,
    };
    const USER: LayoutDefinition = LayoutDefinition {
        id: "user",
        pattern: "/dashboard/users/:id",
        render: shell,
    };
    static ROUTES: &[RouteDefinition] = &[
        RouteDefinition {
            pattern: "/",
            render: page,
        },
        RouteDefinition {
            pattern: "/dashboard",
            render: page,
        },
        RouteDefinition {
            pattern: "/dashboard/settings",
            render: page,
        },
        RouteDefinition {
            pattern: "/dashboard/users/:id",
            render: page,
        },
        RouteDefinition {
            pattern: "/dashboard/users/:id/activity",
            render: page,
        },
    ];
    fn registry() -> RouteRegistry {
        RouteRegistry::with_layouts(
            ROUTES,
            page,
            &[
                &[ROOT],
                &[ROOT, DASH],
                &[ROOT, DASH],
                &[ROOT, DASH, USERS, USER],
                &[ROOT, DASH, USERS, USER],
            ],
            &[ROOT],
        )
        .unwrap()
    }
    fn context(path: &str) -> RouteContext {
        RouteContext {
            pathname: path.into(),
            ..Default::default()
        }
    }
    fn text(node: &VNode) -> String {
        match node {
            VNode::Text(s) => s.clone(),
            _ => node.children().iter().map(text).collect(),
        }
    }
    fn go(session: &mut LayoutSession, registry: &RouteRegistry, path: &str) -> RouteContext {
        let next = session.prepare(registry, context(path)).unwrap();
        let context = next.context.clone();
        session.commit(next);
        context
    }
    #[test]
    fn sibling_navigation_reuses_scopes_and_does_not_render_shared_shells() {
        let registry = registry();
        let mut session = LayoutSession::new();
        let first = go(&mut session, &registry, "/dashboard");
        let root = first.layout("root").unwrap();
        let dash = first.layout("dash").unwrap();
        let state = dash.state("count", || 99usize).unwrap();
        state.set(7).unwrap();
        session.commit(session.refresh().unwrap().unwrap());
        let renders = dash.render_count().unwrap();
        let next = go(&mut session, &registry, "/dashboard/settings");
        assert_eq!(next.layout("root").unwrap(), root);
        assert_eq!(next.layout("dash").unwrap(), dash);
        assert_eq!(dash.render_count().unwrap(), renders);
        assert_eq!(state.get(), 7);
        assert_eq!(root.render_count().unwrap(), 1);
    }
    #[test]
    fn dynamic_parameter_changes_replace_only_the_suffix_and_dispose_after_commit() {
        let registry = registry();
        let mut session = LayoutSession::new();
        let old = go(&mut session, &registry, "/dashboard/users/42");
        let user = old.layout("user").unwrap();
        let count = user.state("count", || 0usize).unwrap();
        count.set(9).unwrap();
        let drops = Rc::new(Cell::new(0));
        let d = drops.clone();
        user.on_cleanup("probe", move || d.set(d.get() + 1))
            .unwrap();
        let same = go(&mut session, &registry, "/dashboard/users/42/activity");
        assert_eq!(same.layout("user").unwrap(), user);
        assert_eq!(count.get(), 9);
        let next = session
            .prepare(&registry, context("/dashboard/users/43"))
            .unwrap();
        assert_eq!(drops.get(), 0);
        assert!(user.is_alive());
        for name in ["root", "dash", "users"] {
            assert_eq!(next.context.layout(name), old.layout(name));
        }
        assert_ne!(next.context.layout("user").unwrap(), user);
        session.commit(next);
        assert_eq!(drops.get(), 1);
        assert!(!user.is_alive());
        assert_eq!(count.set(3), Err(LayoutError::Disposed));
        let returned = go(&mut session, &registry, "/dashboard/users/42");
        assert_eq!(
            returned
                .layout("user")
                .unwrap()
                .state("count", || 0usize)
                .unwrap()
                .get(),
            0
        );
    }
    #[test]
    fn dependency_reads_refresh_only_the_consumers_and_preserve_page_snapshot_otherwise() {
        PAGES.with(|n| n.set(0));
        let registry = registry();
        let mut session = LayoutSession::new();
        let route = go(&mut session, &registry, "/dashboard");
        let root = route.layout("root").unwrap();
        let dash = route.layout("dash").unwrap();
        root.state("count", || 0usize).unwrap().set(4).unwrap();
        let next = session.refresh().unwrap().unwrap();
        assert!(text(&next.tree).contains("page-root=4"));
        session.commit(next);
        assert_eq!(PAGES.with(Cell::get), 2);
        assert_eq!(root.render_count().unwrap(), 2);
        assert_eq!(dash.render_count().unwrap(), 1);
        dash.state("count", || 0usize).unwrap().set(8).unwrap();
        session.commit(session.refresh().unwrap().unwrap());
        assert_eq!(PAGES.with(Cell::get), 2);
        assert_eq!(root.render_count().unwrap(), 2);
        assert_eq!(dash.render_count().unwrap(), 2);
        assert!(session.refresh().unwrap().is_none());
    }
    #[test]
    fn fallback_keeps_root_and_exits_nested_scopes() {
        let registry = registry();
        let mut session = LayoutSession::new();
        let old = go(&mut session, &registry, "/dashboard");
        let root = old.layout("root").unwrap();
        let dash = old.layout("dash").unwrap();
        root.state("count", || 0usize).unwrap().set(5).unwrap();
        let next = go(&mut session, &registry, "/missing");
        assert_eq!(next.layout("root").unwrap(), root);
        assert!(!dash.is_alive());
        assert_eq!(root.state("count", || 0usize).unwrap().get(), 5);
    }
    #[test]
    fn slots_are_typed_cleanup_is_once_and_handles_do_not_keep_instances_alive() {
        let registry = registry();
        let mut session = LayoutSession::new();
        let route = go(&mut session, &registry, "/dashboard");
        let layout = route.layout("dash").unwrap();
        assert!(matches!(
            layout.state("count", String::new),
            Err(LayoutError::TypeMismatch(_))
        ));
        let calls = Rc::new(Cell::new(0));
        let c = calls.clone();
        layout
            .on_cleanup("same", move || c.set(c.get() + 1))
            .unwrap();
        let c = calls.clone();
        layout
            .on_cleanup("same", move || c.set(c.get() + 100))
            .unwrap();
        let state = layout.state("count", || 0usize).unwrap();
        drop(session);
        assert_eq!(calls.get(), 1);
        assert!(!layout.is_alive());
        assert!(!state.is_alive());
    }
    #[test]
    fn invalid_or_moving_outlets_are_rejected_without_disposing_active_scopes() {
        fn bad(_children: VNode, _layout: LayoutContext) -> VNode {
            VNode::text("missing")
        }
        fn moving(children: VNode, layout: LayoutContext) -> VNode {
            let toggle = layout.state("toggle", || false).unwrap();
            VElement::new(if toggle.get() { "section" } else { "div" })
                .child(children)
                .build()
        }
        static ROUTES: &[RouteDefinition] = &[
            RouteDefinition {
                pattern: "/ok",
                render: page,
            },
            RouteDefinition {
                pattern: "/bad",
                render: page,
            },
        ];
        let registry = RouteRegistry::with_layouts(
            ROUTES,
            page,
            &[
                &[
                    ROOT,
                    LayoutDefinition {
                        id: "moving",
                        pattern: "/",
                        render: moving,
                    },
                ],
                &[
                    ROOT,
                    LayoutDefinition {
                        id: "bad",
                        pattern: "/",
                        render: bad,
                    },
                ],
            ],
            &[ROOT],
        )
        .unwrap();
        let mut session = LayoutSession::new();
        let ctx = go(&mut session, &registry, "/ok");
        let root = ctx.layout("root").unwrap();
        assert!(session.prepare(&registry, context("/bad")).is_err());
        assert!(root.is_alive());
        let state = ctx
            .layout("moving")
            .unwrap()
            .state("toggle", || false)
            .unwrap();
        state.set(true).unwrap();
        assert!(session.refresh().is_err());
        state.set(false).unwrap();
        assert!(session.refresh().unwrap().is_some());
    }
    #[test]
    fn cleanup_runs_from_descendants_to_ancestors() {
        let registry = registry();
        let mut session = LayoutSession::new();
        let context = go(&mut session, &registry, "/dashboard/users/42");
        let order = Rc::new(RefCell::new(Vec::new()));
        for name in ["root", "dash", "users", "user"] {
            let order = order.clone();
            context
                .layout(name)
                .unwrap()
                .on_cleanup("order", move || order.borrow_mut().push(name))
                .unwrap();
        }
        go(&mut session, &registry, "/");
        assert_eq!(*order.borrow(), ["user", "users", "dash"]);
        drop(session);
        assert_eq!(*order.borrow(), ["user", "users", "dash", "root"]);
    }
    #[test]
    fn mutation_during_render_is_rejected() {
        fn checked(children: VNode, layout: LayoutContext) -> VNode {
            let state = layout.state("count", || 0usize).unwrap();
            assert_eq!(state.set(1), Err(LayoutError::MutationDuringRender));
            children
        }
        static ROUTES: &[RouteDefinition] = &[RouteDefinition {
            pattern: "/",
            render: |_| VNode::text("page"),
        }];
        let registry = RouteRegistry::with_layouts(
            ROUTES,
            |_| VNode::text("404"),
            &[&[LayoutDefinition {
                id: "checked",
                pattern: "/",
                render: checked,
            }]],
            &[],
        )
        .unwrap();
        let mut session = LayoutSession::new();
        go(&mut session, &registry, "/");
    }
}

#[cfg(test)]
mod depth_tests {
    use super::*;
    use crate::RouteDefinition;
    fn shell(children: VNode, layout: LayoutContext) -> VNode {
        let _ = layout.state("value", || 0usize).unwrap();
        children
    }
    const A: LayoutDefinition = LayoutDefinition {
        id: "a",
        pattern: "/",
        render: shell,
    };
    const B: LayoutDefinition = LayoutDefinition {
        id: "b",
        pattern: "/",
        render: shell,
    };
    const C: LayoutDefinition = LayoutDefinition {
        id: "c",
        pattern: "/",
        render: shell,
    };
    const D: LayoutDefinition = LayoutDefinition {
        id: "d",
        pattern: "/",
        render: shell,
    };
    const E: LayoutDefinition = LayoutDefinition {
        id: "e",
        pattern: "/",
        render: shell,
    };
    const F: LayoutDefinition = LayoutDefinition {
        id: "f",
        pattern: "/",
        render: shell,
    };
    const G: LayoutDefinition = LayoutDefinition {
        id: "g",
        pattern: "/",
        render: shell,
    };
    const H: LayoutDefinition = LayoutDefinition {
        id: "h",
        pattern: "/",
        render: shell,
    };
    #[test]
    fn nesting_is_not_limited_to_the_demo_depth() {
        static ROUTES: &[RouteDefinition] = &[
            RouteDefinition {
                pattern: "/one",
                render: |_| VNode::text("one"),
            },
            RouteDefinition {
                pattern: "/two",
                render: |_| VNode::text("two"),
            },
        ];
        let registry = RouteRegistry::with_layouts(
            ROUTES,
            |_| VNode::text("404"),
            &[&[A, B, C, D, E, F, G, H], &[A, B, C, D, E, F, G, H]],
            &[],
        )
        .unwrap();
        let mut session = LayoutSession::new();
        let first = session
            .prepare(
                &registry,
                RouteContext {
                    pathname: "/one".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        let original = first.context.layouts.clone();
        session.commit(first);
        let next = session
            .prepare(
                &registry,
                RouteContext {
                    pathname: "/two".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(next.context.layouts, original);
        assert_eq!(next.context.layouts.len(), 8);
        session.commit(next);
        for ctx in original {
            assert_eq!(ctx.render_count().unwrap(), 1);
        }
    }
}

#[cfg(test)]
mod preparation_cleanup_tests {
    use super::*;
    use crate::RouteDefinition;
    thread_local! {static ORDER:RefCell<Vec<&'static str>>=const {RefCell::new(Vec::new())};}
    fn initialize(children: VNode, layout: LayoutContext) -> VNode {
        let name = layout.name().unwrap();
        layout
            .on_cleanup("order", move || {
                ORDER.with(|order| order.borrow_mut().push(name))
            })
            .unwrap();
        if name == "fail" {
            VNode::text("missing outlet")
        } else {
            children
        }
    }
    #[test]
    fn early_preparation_failure_also_disposes_candidates_child_first() {
        ORDER.with(|order| order.borrow_mut().clear());
        static ROUTES: &[RouteDefinition] = &[RouteDefinition {
            pattern: "/",
            render: |_| VNode::text("page"),
        }];
        let registry = RouteRegistry::with_layouts(
            ROUTES,
            |_| VNode::text("404"),
            &[&[
                LayoutDefinition {
                    id: "root",
                    pattern: "/",
                    render: initialize,
                },
                LayoutDefinition {
                    id: "middle",
                    pattern: "/",
                    render: initialize,
                },
                LayoutDefinition {
                    id: "fail",
                    pattern: "/",
                    render: initialize,
                },
            ]],
            &[],
        )
        .unwrap();
        assert!(LayoutSession::new()
            .prepare(
                &registry,
                RouteContext {
                    pathname: "/".into(),
                    ..Default::default()
                }
            )
            .is_err());
        ORDER.with(|order| assert_eq!(*order.borrow(), ["fail", "middle", "root"]));
    }
}

#[cfg(test)]
mod hydration_tests {
    use super::*;
    use crate::RouteDefinition;
    fn shell(children: VNode, layout: LayoutContext) -> VNode {
        let count = layout.serializable_state("count", || 0usize).unwrap();
        let _private = layout
            .state("server-resource", || "database-password".to_owned())
            .unwrap();
        rex_vdom::VElement::new("div")
            .child(count.get())
            .child(children)
            .build()
    }
    fn registry() -> RouteRegistry {
        static ROUTES: &[RouteDefinition] = &[RouteDefinition {
            pattern: "/",
            render: |_| VNode::text("page"),
        }];
        RouteRegistry::with_layouts(
            ROUTES,
            |_| VNode::text("404"),
            &[&[LayoutDefinition {
                id: "layout.rs",
                pattern: "/",
                render: shell,
            }]],
            &[],
        )
        .unwrap()
    }
    #[test]
    fn explicit_state_and_identity_round_trip_without_private_resources() {
        let registry = registry();
        let mut server = LayoutSession::new();
        server.seed_state("layout.rs", "count", serde_json::json!(7));
        let prepared = server
            .prepare(
                &registry,
                RouteContext {
                    pathname: "/".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        server.commit(prepared);
        let state = server.hydration_state().unwrap();
        let json = serde_json::to_string(&state).unwrap();
        assert!(!json.contains("database-password"));
        assert!(!json.contains("server-resource"));
        let mut client =
            LayoutSession::from_hydration(serde_json::from_str(&json).unwrap()).unwrap();
        let prepared = client
            .prepare(
                &registry,
                RouteContext {
                    pathname: "/".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        let layout = prepared.context.layout("layout.rs").unwrap();
        assert_eq!(layout.instance_id().unwrap(), state.layouts[0].instance);
        assert_eq!(layout.state("count", || 0usize).unwrap().get(), 7);
        client.commit(prepared);
        layout.state("count", || 0usize).unwrap().set(8).unwrap();
        client.commit(client.refresh().unwrap().unwrap());
        assert_eq!(
            client.hydration_state().unwrap().layouts[0].values["count"],
            serde_json::json!(8)
        );
    }
    #[test]
    fn version_route_shape_unused_slots_and_wrong_types_are_rejected() {
        let registry = registry();
        let mut server = LayoutSession::new();
        let prepared = server
            .prepare(
                &registry,
                RouteContext {
                    pathname: "/".into(),
                    ..Default::default()
                },
            )
            .unwrap();
        server.commit(prepared);
        let state = server.hydration_state().unwrap();
        let mut wrong = state.clone();
        wrong.version = 2;
        assert!(LayoutSession::from_hydration(wrong).is_err());
        for mutate in [0, 1, 2, 3, 4] {
            let mut wrong = state.clone();
            match mutate {
                0 => wrong.pathname = "/other".into(),
                1 => wrong.layouts[0].id = "other".into(),
                2 => {
                    wrong.layouts[0]
                        .values
                        .insert("extra".into(), serde_json::json!(1));
                }
                4 => {
                    wrong.layouts[0].values.insert(
                        "server-resource".into(),
                        serde_json::json!("must not transfer"),
                    );
                }
                _ => {
                    wrong.layouts[0]
                        .values
                        .insert("count".into(), serde_json::json!("wrong type"));
                }
            }
            let client = LayoutSession::from_hydration(wrong).unwrap();
            assert!(client
                .prepare(
                    &registry,
                    RouteContext {
                        pathname: "/".into(),
                        ..Default::default()
                    }
                )
                .is_err());
        }
    }
}
