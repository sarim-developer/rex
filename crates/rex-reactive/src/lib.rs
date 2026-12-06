//! Request/application-local reactive ownership, dependency tracking and scheduling.
use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    rc::{Rc, Weak},
};
pub type Cleanup = Box<dyn FnOnce()>;
type EffectCleanup = Rc<RefCell<Option<Cleanup>>>;
mod view;
pub use view::{ErrorInfo, Retry, ViewContext, ViewTree};
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReactiveError {
    Disposed,
    Busy,
    TypeMismatch(String),
    Cycle,
    MutationDuringComputation,
    Effect(String),
}
impl std::fmt::Display for ReactiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "REX reactive error: {self:?}")
    }
}
impl std::error::Error for ReactiveError {}
thread_local! {static TRACKING:RefCell<Option<Weak<Observer>>>=const {RefCell::new(None)};}
struct Tracking(Option<Weak<Observer>>);
impl Drop for Tracking {
    fn drop(&mut self) {
        TRACKING.with(|v| *v.borrow_mut() = self.0.take());
    }
}
/// Reads in this callback do not subscribe the current computation.
pub fn untrack<T>(f: impl FnOnce() -> T) -> T {
    let _guard = Tracking(TRACKING.with(|v| v.borrow_mut().take()));
    f()
}
#[derive(Clone, Default)]
pub struct Runtime(Rc<RuntimeInner>);
#[derive(Default)]
struct RuntimeInner {
    next: Cell<u64>,
    queue: RefCell<BTreeMap<(u8, u64), Weak<Observer>>>,
    running: Cell<bool>,
    scheduled: Cell<bool>,
    notify: RefCell<Option<Rc<dyn Fn()>>>,
    errors: RefCell<Vec<ReactiveError>>,
    executions: RefCell<HashMap<u64, usize>>,
}
impl Runtime {
    pub fn new() -> Self {
        Self::default()
    }
    fn id(&self) -> u64 {
        let id = self.0.next.get() + 1;
        self.0.next.set(id);
        id
    }
    pub fn owner(&self) -> Owner {
        Owner(Rc::new(OwnerInner {
            runtime: self.clone(),
            alive: Cell::new(true),
            values: RefCell::new(HashMap::new()),
            observers: RefCell::new(vec![]),
            cleanups: RefCell::new(vec![]),
        }))
    }
    pub fn set_scheduler(&self, notify: impl Fn() + 'static) {
        let notify: Rc<dyn Fn()> = Rc::new(notify);
        *self.0.notify.borrow_mut() = Some(notify.clone());
        if !self.0.queue.borrow().is_empty() {
            self.0.scheduled.set(true);
            notify();
        }
    }
    pub fn take_errors(&self) -> Vec<ReactiveError> {
        std::mem::take(&mut *self.0.errors.borrow_mut())
    }
    fn enqueue(&self, observer: &Rc<Observer>) {
        if !observer.alive.get() || observer.dirty.replace(true) {
            return;
        }
        self.0
            .queue
            .borrow_mut()
            .insert((observer.priority, observer.id), Rc::downgrade(observer));
        if !self.0.running.get() && !self.0.scheduled.replace(true) {
            let notify = self.0.notify.borrow().clone();
            if let Some(notify) = notify {
                notify();
            }
        }
    }
    /// Flushes memo/view/effect work in that order; multiple writes coalesce.
    pub fn flush(&self) -> Result<(), ReactiveError> {
        self.flush_phase(2, false)
    }
    pub fn flush_computations(&self) -> Result<(), ReactiveError> {
        self.flush_phase(1, false)
    }
    pub fn flush_effects(&self) -> Result<(), ReactiveError> {
        self.flush_phase(2, true)
    }
    fn flush_phase(&self, maximum: u8, effects_only: bool) -> Result<(), ReactiveError> {
        if self.0.running.replace(true) {
            return Err(ReactiveError::Busy);
        }
        struct Running<'a>(&'a RuntimeInner);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                self.0.running.set(false);
                self.0.scheduled.set(false);
                if self.0.queue.borrow().is_empty() {
                    self.0.executions.borrow_mut().clear();
                }
                if !self.0.queue.borrow().is_empty() {
                    self.0.scheduled.set(true);
                    let notify = self.0.notify.borrow().clone();
                    if let Some(notify) = notify {
                        notify();
                    }
                }
            }
        }
        let _guard = Running(&self.0);
        for _ in 0..10_000 {
            if self
                .0
                .queue
                .borrow()
                .first_key_value()
                .is_some_and(|((priority, _), _)| {
                    *priority > maximum || (effects_only && *priority < 2)
                })
            {
                return Ok(());
            }
            let next = self.0.queue.borrow_mut().pop_first();
            let Some((_, next)) = next else {
                return Ok(());
            };
            if let Some(next) = next.upgrade() {
                let exceeded = {
                    let mut executions = self.0.executions.borrow_mut();
                    let count = executions.entry(next.id).or_default();
                    *count += 1;
                    *count > 100
                };
                if exceeded {
                    next.dirty.set(false);
                    break;
                }
                next.run()?;
            }
        }
        for (_, observer) in std::mem::take(&mut *self.0.queue.borrow_mut()) {
            if let Some(observer) = observer.upgrade() {
                observer.dirty.set(false);
            }
        }
        self.0.errors.borrow_mut().push(ReactiveError::Cycle);
        Err(ReactiveError::Cycle)
    }
}
struct OwnerInner {
    runtime: Runtime,
    alive: Cell<bool>,
    values: RefCell<HashMap<String, Box<dyn Any>>>,
    observers: RefCell<Vec<Rc<Observer>>>,
    cleanups: RefCell<Vec<Box<dyn FnOnce()>>>,
}
/// Strong lifecycle owner. Scope, signal and retry handles do not keep it alive.
pub struct Owner(Rc<OwnerInner>);
#[derive(Clone)]
pub struct Scope(Weak<OwnerInner>);
impl Owner {
    pub fn scope(&self) -> Scope {
        Scope(Rc::downgrade(&self.0))
    }
    pub fn dispose(&self) {
        self.0.dispose();
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        self.dispose();
    }
}
impl OwnerInner {
    fn dispose(&self) {
        if !self.alive.replace(false) {
            return;
        }
        for observer in self.observers.borrow_mut().drain(..) {
            observer.dispose();
        }
        let callbacks = std::mem::take(&mut *self.cleanups.borrow_mut());
        untrack(|| {
            for callback in callbacks.into_iter().rev() {
                callback();
            }
        });
        self.values.borrow_mut().clear();
    }
}
impl Scope {
    fn owner(&self) -> Result<Rc<OwnerInner>, ReactiveError> {
        self.0
            .upgrade()
            .filter(|o| o.alive.get())
            .ok_or(ReactiveError::Disposed)
    }
    pub fn is_alive(&self) -> bool {
        self.owner().is_ok()
    }
    pub fn runtime(&self) -> Result<Runtime, ReactiveError> {
        Ok(self.owner()?.runtime.clone())
    }
    pub fn on_cleanup(&self, f: impl FnOnce() + 'static) -> Result<(), ReactiveError> {
        self.owner()?.cleanups.borrow_mut().push(Box::new(f));
        Ok(())
    }
    pub fn signal<T: Clone + 'static>(
        &self,
        key: &str,
        init: impl FnOnce() -> T,
    ) -> Result<Signal<T>, ReactiveError> {
        let owner = self.owner()?;
        if let Some(value) = owner.values.borrow().get(key) {
            return value
                .downcast_ref::<Signal<T>>()
                .cloned()
                .ok_or_else(|| ReactiveError::TypeMismatch(key.into()));
        }
        let signal = Signal {
            value: Rc::new(RefCell::new(init())),
            source: Rc::new(Source {
                owner: self.0.clone(),
                subscribers: RefCell::new(BTreeMap::new()),
            }),
        };
        owner
            .values
            .borrow_mut()
            .insert(key.into(), Box::new(signal.clone()));
        Ok(signal)
    }
    fn observe(
        &self,
        priority: u8,
        callback: impl FnMut() + 'static,
    ) -> Result<Rc<Observer>, ReactiveError> {
        let owner = self.owner()?;
        let observer = Rc::new(Observer {
            id: owner.runtime.id(),
            priority,
            owner: self.0.clone(),
            alive: Cell::new(true),
            dirty: Cell::new(false),
            running: Cell::new(false),
            dependencies: RefCell::new(vec![]),
            callback: RefCell::new(Box::new(callback)),
        });
        owner.observers.borrow_mut().push(observer.clone());
        Ok(observer)
    }
    /// Effects run after views. A returned cleanup runs before rerun and on disposal.
    pub fn try_effect(
        &self,
        mut f: impl FnMut() -> Result<Option<Box<dyn FnOnce()>>, String> + 'static,
    ) -> Result<(), ReactiveError> {
        let runtime = self.owner()?.runtime.clone();
        self.effect(move || match f() {
            Ok(cleanup) => cleanup,
            Err(error) => {
                runtime
                    .0
                    .errors
                    .borrow_mut()
                    .push(ReactiveError::Effect(error));
                None
            }
        })
    }
    pub fn effect(
        &self,
        mut f: impl FnMut() -> Option<Box<dyn FnOnce()>> + 'static,
    ) -> Result<(), ReactiveError> {
        let cleanup: EffectCleanup = Rc::new(RefCell::new(None));
        let previous = cleanup.clone();
        let observer = self.observe(2, move || {
            if let Some(cleanup) = previous.borrow_mut().take() {
                untrack(cleanup);
            }
            *previous.borrow_mut() = f();
        })?;
        self.on_cleanup(move || {
            if let Some(cleanup) = cleanup.borrow_mut().take() {
                untrack(cleanup);
            }
        })?;
        self.owner()?.runtime.enqueue(&observer);
        Ok(())
    }
    /// Cached, lazy computed value; equal outputs do not notify downstream consumers.
    pub fn memo<T: Clone + PartialEq + 'static>(
        &self,
        key: &str,
        compute: impl FnMut() -> T + 'static,
    ) -> Result<Memo<T>, ReactiveError> {
        let owner = self.owner()?;
        let key = format!("__memo:{key}");
        if let Some(value) = owner.values.borrow().get(&key) {
            let memo = value
                .downcast_ref::<Memo<T>>()
                .cloned()
                .ok_or_else(|| ReactiveError::TypeMismatch(key.clone()))?;
            *memo.compute.borrow_mut() = Box::new(compute);
            owner.runtime.enqueue(&memo.observer);
            return Ok(memo);
        }
        let compute: Rc<RefCell<Box<dyn FnMut() -> T>>> = Rc::new(RefCell::new(Box::new(compute)));
        let callback = compute.clone();
        let value = Rc::new(RefCell::new(None));
        let source = Rc::new(Source {
            owner: self.0.clone(),
            subscribers: RefCell::new(BTreeMap::new()),
        });
        let output = value.clone();
        let notify = source.clone();
        let observer = self.observe(0, move || {
            let next = (callback.borrow_mut())();
            let changed = output.borrow().as_ref() != Some(&next);
            *output.borrow_mut() = Some(next);
            if changed {
                notify.changed();
            }
        })?;
        observer.dirty.set(true);
        let memo = Memo {
            value,
            source,
            observer,
            compute,
        };
        owner
            .values
            .borrow_mut()
            .insert(key, Box::new(memo.clone()));
        Ok(memo)
    }
}
struct Source {
    owner: Weak<OwnerInner>,
    subscribers: RefCell<BTreeMap<usize, Weak<Observer>>>,
}
impl Source {
    fn check(&self) -> Result<(), ReactiveError> {
        self.owner
            .upgrade()
            .filter(|o| o.alive.get())
            .map(|_| ())
            .ok_or(ReactiveError::Disposed)
    }
    fn check_write(&self) -> Result<(), ReactiveError> {
        self.check()?;
        if TRACKING.with(|current| {
            current
                .borrow()
                .as_ref()
                .and_then(Weak::upgrade)
                .is_some_and(|o| o.priority < 2)
        }) {
            return Err(ReactiveError::MutationDuringComputation);
        }
        Ok(())
    }
    fn track(self: &Rc<Self>) {
        TRACKING.with(|tracking| {
            if let Some(observer) = tracking.borrow().as_ref().and_then(Weak::upgrade) {
                self.subscribers
                    .borrow_mut()
                    .insert(Rc::as_ptr(&observer) as usize, Rc::downgrade(&observer));
                observer.dependencies.borrow_mut().push(Rc::downgrade(self));
            }
        });
    }
    fn changed(&self) {
        let observers = self
            .subscribers
            .borrow()
            .values()
            .filter_map(Weak::upgrade)
            .collect::<Vec<_>>();
        self.subscribers
            .borrow_mut()
            .retain(|_, w| w.strong_count() > 0);
        for observer in observers {
            if let Some(owner) = observer.owner.upgrade() {
                owner.runtime.enqueue(&observer);
            }
        }
    }
}
struct Observer {
    id: u64,
    priority: u8,
    owner: Weak<OwnerInner>,
    alive: Cell<bool>,
    dirty: Cell<bool>,
    running: Cell<bool>,
    dependencies: RefCell<Vec<Weak<Source>>>,
    callback: RefCell<Box<dyn FnMut()>>,
}
impl Observer {
    fn detach(&self) {
        for source in self
            .dependencies
            .borrow_mut()
            .drain(..)
            .filter_map(|s| s.upgrade())
        {
            source
                .subscribers
                .borrow_mut()
                .remove(&(self as *const Self as usize));
        }
    }
    fn dispose(&self) {
        self.alive.set(false);
        self.dirty.set(false);
        self.detach();
    }
    fn run(self: &Rc<Self>) -> Result<(), ReactiveError> {
        if !self.alive.get() || !self.dirty.replace(false) {
            return Ok(());
        }
        if self.running.replace(true) {
            return Err(ReactiveError::Cycle);
        }
        struct Reset<'a>(&'a Cell<bool>);
        impl Drop for Reset<'_> {
            fn drop(&mut self) {
                self.0.set(false);
            }
        }
        let _running = Reset(&self.running);
        self.detach();
        let _tracking = Tracking(TRACKING.with(|t| t.replace(Some(Rc::downgrade(self)))));
        (self.callback.borrow_mut())();
        Ok(())
    }
}
#[derive(Clone)]
pub struct Signal<T> {
    value: Rc<RefCell<T>>,
    source: Rc<Source>,
}
impl<T: Clone> Signal<T> {
    pub fn try_get(&self) -> Result<T, ReactiveError> {
        self.source.check()?;
        self.source.track();
        Ok(self
            .value
            .try_borrow()
            .map_err(|_| ReactiveError::Busy)?
            .clone())
    }
    pub fn get(&self) -> T {
        self.try_get().expect("signal read outside its live owner")
    }
    pub fn replace(&self, next: T) -> Result<(), ReactiveError> {
        self.source.check_write()?;
        *self
            .value
            .try_borrow_mut()
            .map_err(|_| ReactiveError::Busy)? = next;
        self.source.changed();
        Ok(())
    }
    pub fn update(&self, f: impl FnOnce(&mut T)) -> Result<(), ReactiveError> {
        self.source.check_write()?;
        f(&mut *self
            .value
            .try_borrow_mut()
            .map_err(|_| ReactiveError::Busy)?);
        self.source.changed();
        Ok(())
    }
}
impl<T: Clone + PartialEq> Signal<T> {
    pub fn set(&self, next: T) -> Result<(), ReactiveError> {
        self.source.check_write()?;
        if *self.value.try_borrow().map_err(|_| ReactiveError::Busy)? != next {
            self.replace(next)?;
        }
        Ok(())
    }
}
#[derive(Clone)]
pub struct Memo<T> {
    value: Rc<RefCell<Option<T>>>,
    source: Rc<Source>,
    observer: Rc<Observer>,
    compute: Rc<RefCell<Box<dyn FnMut() -> T>>>,
}
impl<T: Clone> Memo<T> {
    pub fn try_get(&self) -> Result<T, ReactiveError> {
        self.source.check()?;
        self.observer.run()?;
        self.source.track();
        self.value.borrow().clone().ok_or(ReactiveError::Cycle)
    }
    pub fn get(&self) -> T {
        self.try_get()
            .expect("memo read outside its live owner or reactive cycle")
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceState<T> {
    Idle,
    Pending,
    Ready(T),
    Error(String),
}
#[derive(Clone)]
pub struct Resource<T: Clone> {
    state: Signal<ResourceState<T>>,
    epoch: Rc<Cell<u64>>,
}
pub struct ResourceRequest<T: Clone> {
    resource: Resource<T>,
    epoch: u64,
}
impl<T: Clone + 'static> Resource<T> {
    pub fn new(scope: &Scope, key: &str) -> Result<Self, ReactiveError> {
        let owner = scope.owner()?;
        let storage = format!("__resource:{key}");
        if let Some(value) = owner.values.borrow().get(&storage) {
            return value
                .downcast_ref::<Self>()
                .cloned()
                .ok_or_else(|| ReactiveError::TypeMismatch(storage.clone()));
        }
        let resource = Self {
            state: scope.signal(&format!("__resource-state:{key}"), || ResourceState::Idle)?,
            epoch: Rc::new(Cell::new(0)),
        };
        owner
            .values
            .borrow_mut()
            .insert(storage, Box::new(resource.clone()));
        Ok(resource)
    }
    pub fn get(&self) -> ResourceState<T> {
        self.state.get()
    }
    pub fn begin(&self) -> Result<ResourceRequest<T>, ReactiveError> {
        let epoch = self.epoch.get().wrapping_add(1);
        self.epoch.set(epoch);
        self.state.replace(ResourceState::Pending)?;
        Ok(ResourceRequest {
            resource: self.clone(),
            epoch,
        })
    }
    pub fn cancel(&self) -> Result<(), ReactiveError> {
        self.epoch.set(self.epoch.get().wrapping_add(1));
        self.state.replace(ResourceState::Idle)
    }
}
impl<T: Clone> ResourceRequest<T> {
    pub fn resolve(self, result: Result<T, String>) -> Result<bool, ReactiveError> {
        if self.epoch != self.resource.epoch.get() {
            return Ok(false);
        }
        self.resource.state.replace(match result {
            Ok(v) => ResourceState::Ready(v),
            Err(e) => ResourceState::Error(e),
        })?;
        Ok(true)
    }
}
