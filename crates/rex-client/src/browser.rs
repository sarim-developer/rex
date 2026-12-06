use rex_dom::{DomError, Mount};
use rex_vdom::VNode;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::{Rc, Weak},
};

#[derive(Debug)]
pub enum ClientError {
    Disposed,
    Busy,
    OverlappingUpdates,
    Mount(DomError),
}
impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "REX client error: {self:?}")
    }
}
impl std::error::Error for ClientError {}
struct State {
    mount: Mount,
    pending: BTreeMap<Vec<usize>, VNode>,
    scheduled: bool,
    last_error: Option<String>,
    commits: usize,
}
/// Retain this owner for the application lifetime. Drop cancels queued work and unmounts.
pub struct App(Rc<RefCell<State>>);
/// Weak by design: event callbacks cannot form a reference cycle with their mounted tree.
#[derive(Clone)]
pub struct AppHandle(Weak<RefCell<State>>);
impl App {
    pub fn mount(host: &web_sys::Element, tree: VNode) -> Result<Self, ClientError> {
        let mount = Mount::new(host, tree).map_err(ClientError::Mount)?;
        Ok(Self(Rc::new(RefCell::new(State {
            mount,
            pending: BTreeMap::new(),
            scheduled: false,
            last_error: None,
            commits: 0,
        }))))
    }
    pub fn handle(&self) -> AppHandle {
        AppHandle(Rc::downgrade(&self.0))
    }
    pub fn take_error(&self) -> Option<String> {
        self.0.borrow_mut().last_error.take()
    }
    pub fn commits(&self) -> usize {
        self.0.borrow().commits
    }
}
impl AppHandle {
    /// Coalesces snapshots until the next microtask. Event callbacks finish before patches run.
    pub fn update(&self, next: VNode) -> Result<(), ClientError> {
        self.update_at(vec![], next)
    }
    /// Queue an explicit component/subtree snapshot. Sibling updates can share a commit tick.
    pub fn update_at(&self, path: Vec<usize>, next: VNode) -> Result<(), ClientError> {
        let owner = self.0.upgrade().ok_or(ClientError::Disposed)?;
        let mut state = owner.try_borrow_mut().map_err(|_| ClientError::Busy)?;
        if state
            .pending
            .keys()
            .any(|p| p != &path && (p.starts_with(&path) || path.starts_with(p)))
        {
            return Err(ClientError::OverlappingUpdates);
        }
        state.pending.insert(path, next);
        if state.scheduled {
            return Ok(());
        }
        state.scheduled = true;
        let weak = self.0.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(owner) = weak.upgrade() else {
                return;
            };
            let mut state = owner.borrow_mut();
            state.scheduled = false;
            let pending = std::mem::take(&mut state.pending);
            for (path, next) in pending {
                match state.mount.update_at(&path, next) {
                    Ok(_) => state.commits += 1,
                    Err(error) => {
                        state.last_error = Some(error.to_string());
                        web_sys::console::error_1(&error.to_string().into());
                    }
                }
            }
        });
        Ok(())
    }
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() != 0
    }
}
