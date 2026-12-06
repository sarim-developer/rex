use crate::ClientError;
use rex_dom::{HydrationReport, Mount};
use rex_reactive::{ErrorInfo, ReactiveError, Resource, ViewContext, ViewTree};
use std::{cell::RefCell, rc::Rc};
struct State {
    tree: ViewTree,
    mount: Mount,
    error: Option<String>,
    commits: usize,
}
/// Drop cancels pending microtasks, subscriptions, effects and DOM listeners.
pub struct ReactiveApp(Rc<RefCell<State>>);
impl ReactiveApp {
    pub fn mount(
        host: &web_sys::Element,
        render: impl Fn(&ViewContext) -> Result<rex_vdom::VNode, ErrorInfo> + 'static,
    ) -> Result<Self, ClientError> {
        let tree = ViewTree::new(render);
        let mount = Mount::new(host, tree.snapshot()).map_err(ClientError::Mount)?;
        Ok(Self::own(tree, mount))
    }
    pub fn hydrate(
        host: &web_sys::Element,
        render: impl Fn(&ViewContext) -> Result<rex_vdom::VNode, ErrorInfo> + 'static,
    ) -> Result<(Self, HydrationReport), ClientError> {
        let tree = ViewTree::new(render);
        let (mount, report) = Mount::hydrate(host, tree.snapshot()).map_err(ClientError::Mount)?;
        Ok((Self::own(tree, mount), report))
    }
    fn own(tree: ViewTree, mount: Mount) -> Self {
        let runtime = tree.runtime();
        let state = Rc::new(RefCell::new(State {
            tree,
            mount,
            error: None,
            commits: 0,
        }));
        let weak = Rc::downgrade(&state);
        runtime.set_scheduler(move || {
            let weak = weak.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                let mut state = state.borrow_mut();
                match state.tree.flush_views() {
                    Ok(Some(next)) => match state.mount.update(next) {
                        Ok(_) => {
                            state.tree.commit();
                            state.commits += 1;
                            if let Err(e) = state.tree.runtime().flush_effects() {
                                state.error = Some(e.to_string());
                            }
                        }
                        Err(error) => state.error = Some(error.to_string()),
                    },
                    Ok(None) => {
                        if let Err(e) = state.tree.runtime().flush_effects() {
                            state.error = Some(e.to_string());
                        }
                    }
                    Err(error) => state.error = Some(error.to_string()),
                }
            });
        });
        Self(state)
    }
    pub fn take_error(&self) -> Option<String> {
        let mut state = self.0.borrow_mut();
        state.error.take().or_else(|| {
            state
                .tree
                .runtime()
                .take_errors()
                .into_iter()
                .next()
                .map(|e| e.to_string())
        })
    }
    pub fn take_reactive_errors(&self) -> Vec<ReactiveError> {
        self.0.borrow().tree.runtime().take_errors()
    }
    pub fn commits(&self) -> usize {
        self.0.borrow().commits
    }
}
/// Latest request wins. Disposal prevents completed async work from mutating the UI.
pub fn load_resource<T: Clone + 'static>(
    resource: &Resource<T>,
    future: impl std::future::Future<Output = Result<T, String>> + 'static,
) -> Result<(), ReactiveError> {
    let request = resource.begin()?;
    wasm_bindgen_futures::spawn_local(async move {
        let _ = request.resolve(future.await);
    });
    Ok(())
}
