use crate::{decode_segment, HydrationState, LayoutSession, RouteContext, RouteRegistry};
use rex_dom::{HydrationReport, Mount};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::{Rc, Weak},
};
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::{
    Element, Event, EventTarget, History, MouseEvent, PopStateEvent, ScrollRestoration, Url, Window,
};

type ErrorHandler = Rc<dyn Fn(&str)>;
const MARKER: &str = "__rex_v1";
thread_local! {static ACTIVE:RefCell<Weak<RefCell<State>>>=const {RefCell::new(Weak::new())};}
#[derive(Debug)]
pub enum RouterError {
    Browser(String),
    Route(String),
    Disposed,
    Busy,
    AlreadyMounted,
    ExternalNavigation,
}
impl std::fmt::Display for RouterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "REX router error: {self:?}")
    }
}
impl std::error::Error for RouterError {}
impl From<JsValue> for RouterError {
    fn from(v: JsValue) -> Self {
        Self::Browser(format!("{v:?}"))
    }
}
#[derive(Clone, Copy)]
enum Mode {
    Push,
    Replace,
    Pop(u32),
}
#[derive(Clone)]
struct Navigation {
    url: Url,
    mode: Mode,
}
struct State {
    window: Window,
    registry: RouteRegistry,
    mount: Option<Mount>,
    hydration_report: Option<HydrationReport>,
    layouts: LayoutSession,
    current: RouteContext,
    href: String,
    entry: u32,
    next_entry: u32,
    positions: BTreeMap<u32, (f64, f64)>,
    pending: Option<Navigation>,
    scheduled: bool,
    error: Option<String>,
    error_handler: Option<ErrorHandler>,
    failed: Option<Navigation>,
    commits: usize,
}
struct Listener {
    target: EventTarget,
    name: &'static str,
    callback: Closure<dyn FnMut(Event)>,
}
impl Listener {
    fn new(
        target: EventTarget,
        name: &'static str,
        f: impl FnMut(Event) + 'static,
    ) -> Result<Self, RouterError> {
        let callback = Closure::new(f);
        target.add_event_listener_with_callback(name, callback.as_ref().unchecked_ref())?;
        Ok(Self {
            target,
            name,
            callback,
        })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(self.name, self.callback.as_ref().unchecked_ref());
    }
}
/// Owns one document router. Keep it alive; drop removes listeners, cancels work, and unmounts.
pub struct BrowserRouter {
    state: Rc<RefCell<State>>,
    _listeners: Vec<Listener>,
    previous_scroll: ScrollRestoration,
}
#[derive(Clone)]
pub struct RouterHandle(Weak<RefCell<State>>);
pub fn use_router() -> Result<RouterHandle, RouterError> {
    ACTIVE.with(|active| {
        let weak = active.borrow().clone();
        if weak.strong_count() == 0 {
            Err(RouterError::Disposed)
        } else {
            Ok(RouterHandle(weak))
        }
    })
}
fn context(url: &Url) -> RouteContext {
    RouteContext {
        pathname: url.pathname(),
        search: url.search(),
        hash: url.hash(),
        ..Default::default()
    }
}
fn marker_id(value: &JsValue) -> Option<u32> {
    js_sys::Reflect::get(value, &MARKER.into())
        .ok()
        .and_then(|v| js_sys::Reflect::get(&v, &"id".into()).ok())
        .and_then(|v| v.as_f64())
        .filter(|n| n.is_finite() && *n >= 1.0 && *n < u32::MAX as f64)
        .map(|n| n as u32)
}
fn history_state(previous: JsValue, id: u32, x: f64, y: f64) -> Result<JsValue, RouterError> {
    let state = js_sys::Object::new();
    if previous.is_object() && !previous.is_null() {
        js_sys::Object::assign(&state, &js_sys::Object::from(previous));
    } else if !previous.is_null() && !previous.is_undefined() {
        js_sys::Reflect::set(&state, &"__rex_previous_state".into(), &previous)?;
    }
    let marker = js_sys::Object::new();
    for (name, value) in [("id", id as f64), ("x", x), ("y", y)] {
        js_sys::Reflect::set(&marker, &name.into(), &value.into())?;
    }
    js_sys::Reflect::set(&state, &MARKER.into(), &marker)?;
    Ok(state.into())
}
fn coordinates(window: &Window) -> (f64, f64) {
    (
        window.scroll_x().unwrap_or(0.0),
        window.scroll_y().unwrap_or(0.0),
    )
}
impl State {
    fn refresh_layouts(&mut self) -> Result<(), RouterError> {
        if let Some(prepared) = self
            .layouts
            .refresh()
            .map_err(|e| RouterError::Route(e.to_string()))?
        {
            self.mount
                .as_ref()
                .ok_or_else(|| RouterError::Browser("router not initialized".into()))?
                .validate_update(&prepared.tree)
                .map_err(|e| RouterError::Route(e.to_string()))?;
            self.mount
                .as_mut()
                .ok_or_else(|| RouterError::Browser("router not initialized".into()))?
                .update(prepared.tree.clone())
                .map_err(|e| RouterError::Browser(e.to_string()))?;
            self.current = prepared.context.clone();
            self.layouts.commit(prepared);
            self.layouts
                .flush_reactive_effects()
                .map_err(|e| RouterError::Route(e.to_string()))?;
        }
        Ok(())
    }

    fn commit(&mut self, navigation: Navigation) -> Result<(), RouterError> {
        if self.href == navigation.url.href() && !matches!(navigation.mode, Mode::Pop(_)) {
            return Ok(());
        }
        let prepared = self
            .layouts
            .prepare(&self.registry, context(&navigation.url))
            .map_err(|e| RouterError::Route(e.to_string()))?;
        self.mount
            .as_ref()
            .ok_or_else(|| RouterError::Browser("router not initialized".into()))?
            .validate_update(&prepared.tree)
            .map_err(|e| RouterError::Route(e.to_string()))?;
        let history = self.window.history()?;
        let position = coordinates(&self.window);
        self.positions.insert(self.entry, position);
        let old_state = history.state()?;
        let old_href = self.href.clone();
        let id = match navigation.mode {
            Mode::Pop(id) => id,
            Mode::Push | Mode::Replace => {
                history.replace_state_with_url(
                    &history_state(old_state.clone(), self.entry, position.0, position.1)?,
                    "",
                    Some(&old_href),
                )?;
                let id = if matches!(navigation.mode, Mode::Push) {
                    let id = self.next_entry;
                    self.next_entry = self
                        .next_entry
                        .checked_add(1)
                        .ok_or_else(|| RouterError::Browser("history id exhausted".into()))?;
                    id
                } else {
                    self.entry
                };
                let target = history_state(
                    if matches!(navigation.mode, Mode::Replace) {
                        old_state.clone()
                    } else {
                        JsValue::NULL
                    },
                    id,
                    0.0,
                    0.0,
                )?;
                if matches!(navigation.mode, Mode::Push) {
                    history.push_state_with_url(&target, "", Some(&navigation.url.href()))?;
                } else {
                    history.replace_state_with_url(&target, "", Some(&navigation.url.href()))?;
                }
                id
            }
        };
        if let Err(error) = self
            .mount
            .as_mut()
            .ok_or_else(|| RouterError::Browser("router not initialized".into()))?
            .update(prepared.tree.clone())
        {
            // Browser/ownership failures after successful preflight are exceptional; a poisoned
            // mount is reported. Restore the displayed URL, without claiming a history rollback.
            if !matches!(navigation.mode, Mode::Pop(_)) {
                let _ = history.replace_state_with_url(&old_state, "", Some(&old_href));
            }
            return Err(RouterError::Browser(error.to_string()));
        }
        self.current = prepared.context.clone();
        self.layouts.commit(prepared);
        self.layouts
            .flush_reactive_effects()
            .map_err(|e| RouterError::Route(e.to_string()))?;
        self.href = navigation.url.href();
        self.entry = id;
        self.commits += 1;
        history.set_scroll_restoration(ScrollRestoration::Manual)?;
        match navigation.mode {
            Mode::Pop(_) => {
                let (x, y) = self.positions.get(&id).copied().unwrap_or((0.0, 0.0));
                self.window.scroll_to_with_x_and_y(x, y);
            }
            _ => {
                self.positions.insert(id, (0.0, 0.0));
                scroll_destination(&self.window, &self.current.hash);
            }
        }
        Ok(())
    }
}
fn scroll_destination(window: &Window, hash: &str) {
    if let Some(fragment) = hash.strip_prefix('#').and_then(|s| decode_segment(s).ok()) {
        if let Some(target) = window
            .document()
            .and_then(|d| d.get_element_by_id(&fragment))
        {
            target.scroll_into_view();
            return;
        }
    }
    window.scroll_to_with_x_and_y(0.0, 0.0);
}
impl BrowserRouter {
    pub fn mount(host: &Element, registry: RouteRegistry) -> Result<Self, RouterError> {
        Self::start(host, registry, None)
    }
    pub fn hydrate(
        host: &Element,
        registry: RouteRegistry,
        state: HydrationState,
    ) -> Result<Self, RouterError> {
        Self::start(host, registry, Some(state))
    }
    fn start(
        host: &Element,
        registry: RouteRegistry,
        hydration: Option<HydrationState>,
    ) -> Result<Self, RouterError> {
        if ACTIVE.with(|active| active.borrow().strong_count() > 0) {
            return Err(RouterError::AlreadyMounted);
        }
        let window = web_sys::window().ok_or_else(|| RouterError::Browser("no window".into()))?;
        let url = Url::new(&window.location().href()?)?;
        let history = window.history()?;
        let previous_scroll = history.scroll_restoration()?;
        let entry = marker_id(&history.state()?).unwrap_or(1);
        let state = Rc::new(RefCell::new(State {
            window: window.clone(),
            registry,
            layouts: match &hydration {
                Some(seed) => LayoutSession::from_hydration(seed.clone())
                    .map_err(|e| RouterError::Route(e.to_string()))?,
                None => LayoutSession::new(),
            },
            mount: None,
            hydration_report: None,
            current: context(&url),
            href: url.href(),
            entry,
            next_entry: entry
                .checked_add(1)
                .ok_or_else(|| RouterError::Browser("history id exhausted".into()))?,
            positions: BTreeMap::new(),
            pending: None,
            scheduled: false,
            error: None,
            error_handler: None,
            failed: None,
            commits: 0,
        }));
        ACTIVE.with(|active| *active.borrow_mut() = Rc::downgrade(&state));
        let weak = Rc::downgrade(&state);
        state.borrow_mut().layouts.set_invalidator(move || {
            let weak = weak.clone();
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(owner) = weak.upgrade() {
                    let mut state = owner.borrow_mut();
                    if let Err(error) = state.refresh_layouts() {
                        state.error = Some(error.to_string());
                        web_sys::console::error_1(&error.to_string().into());
                    }
                }
            });
        });
        {
            let mut state = state.borrow_mut();
            let prepared = state
                .layouts
                .prepare(&state.registry, context(&url))
                .map_err(|e| RouterError::Route(e.to_string()))?;
            let (mount, report) = if hydration.is_some() {
                let (mount, report) = Mount::hydrate(host, prepared.tree.clone())
                    .map_err(|e| RouterError::Browser(e.to_string()))?;
                (mount, Some(report))
            } else {
                (
                    Mount::new(host, prepared.tree.clone())
                        .map_err(|e| RouterError::Browser(e.to_string()))?,
                    None,
                )
            };
            state.mount = Some(mount);
            state.hydration_report = report;
            state.current = prepared.context.clone();
            state.layouts.commit(prepared);
            state
                .layouts
                .flush_reactive_effects()
                .map_err(|e| RouterError::Route(e.to_string()))?;
        }
        let handle = RouterHandle(Rc::downgrade(&state));
        let document = window
            .document()
            .ok_or_else(|| RouterError::Browser("no document".into()))?;
        let click_handle = handle.clone();
        let click_document = document.clone();
        let click = Listener::new(document.into(), "click", move |event| {
            let Some(mouse) = event.dyn_ref::<MouseEvent>() else {
                return;
            };
            if mouse.default_prevented()
                || mouse.button() != 0
                || mouse.ctrl_key()
                || mouse.meta_key()
                || mouse.shift_key()
                || mouse.alt_key()
            {
                return;
            }
            let Some(target) = mouse.target() else {
                return;
            };
            let element = target.dyn_ref::<Element>().cloned().or_else(|| {
                target
                    .dyn_ref::<web_sys::Node>()
                    .and_then(|n| n.parent_element())
            });
            let Some(anchor) = element.and_then(|e| e.closest("a[href]").ok().flatten()) else {
                return;
            };
            if anchor.has_attribute("download")
                || anchor.has_attribute("data-rex-reload")
                || anchor.get_attribute("rel").is_some_and(|rel| {
                    rel.split_ascii_whitespace()
                        .any(|s| s.eq_ignore_ascii_case("external"))
                })
            {
                return;
            }
            let target = anchor
                .get_attribute("target")
                .or_else(|| {
                    click_document
                        .query_selector("base[target]")
                        .ok()
                        .flatten()
                        .and_then(|base| base.get_attribute("target"))
                })
                .unwrap_or_default();
            if !target.is_empty() && !target.eq_ignore_ascii_case("_self") {
                return;
            }
            let Some(href) = anchor.get_attribute("href") else {
                return;
            };
            let base = click_document.base_uri().ok().flatten().unwrap_or_default();
            let Ok(url) = Url::new_with_base(&href, &base) else {
                return;
            };
            if click_handle.request(url, Mode::Push).is_ok() {
                mouse.prevent_default();
            }
        })?;
        let pop_handle = handle.clone();
        let pop_window = window.clone();
        let pop = Listener::new(window.clone().into(), "popstate", move |event| {
            let Some(event) = event.dyn_ref::<PopStateEvent>() else {
                return;
            };
            let Ok(href) = pop_window.location().href() else {
                return;
            };
            let Ok(url) = Url::new(&href) else {
                return;
            };
            let id = marker_id(&event.state()).unwrap_or(0);
            if let Err(error) = pop_handle.request(url, Mode::Pop(id)) {
                web_sys::console::error_1(&error.to_string().into());
            }
        })?;
        let position = coordinates(&window);
        history.replace_state_with_url(
            &history_state(history.state()?, entry, position.0, position.1)?,
            "",
            Some(&url.href()),
        )?;
        history.set_scroll_restoration(ScrollRestoration::Manual)?;
        state.borrow_mut().positions.insert(entry, position);
        if !url.hash().is_empty() {
            scroll_destination(&window, &url.hash());
        }
        Ok(Self {
            state,
            _listeners: vec![click, pop],
            previous_scroll,
        })
    }
    /// Reports recoverable navigation failures; empty message clears a previous notice.
    pub fn on_error(&mut self, callback: impl Fn(&str) + 'static) {
        self.state.borrow_mut().error_handler = Some(Rc::new(callback));
    }
    pub fn hydration_report(&self) -> Option<HydrationReport> {
        self.state.borrow().hydration_report.clone()
    }
    pub fn handle(&self) -> RouterHandle {
        RouterHandle(Rc::downgrade(&self.state))
    }
    pub fn take_error(&self) -> Option<String> {
        self.state.borrow_mut().error.take()
    }
    pub fn commits(&self) -> usize {
        self.state.borrow().commits
    }
}
impl Drop for BrowserRouter {
    fn drop(&mut self) {
        if let Ok(history) = self.state.borrow().window.history() {
            let _ = history.set_scroll_restoration(self.previous_scroll);
        }
        ACTIVE.with(|active| {
            if active.borrow().ptr_eq(&Rc::downgrade(&self.state)) {
                *active.borrow_mut() = Weak::new();
            }
        });
    }
}
impl RouterHandle {
    fn request(&self, url: Url, mut mode: Mode) -> Result<(), RouterError> {
        let owner = self.0.upgrade().ok_or(RouterError::Disposed)?;
        let mut state = owner.try_borrow_mut().map_err(|_| RouterError::Busy)?;
        if !matches!(url.protocol().as_str(), "http:" | "https:")
            || url.origin() != state.window.location().origin()?
        {
            return Err(RouterError::ExternalNavigation);
        }
        if let Mode::Pop(0) = mode {
            let id = state.next_entry;
            state.next_entry += 1;
            mode = Mode::Pop(id);
        }
        state.pending = Some(Navigation { url, mode });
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
            if let Some(navigation) = state.pending.take() {
                let retry = navigation.clone();
                if let Err(error) = state.commit(navigation) {
                    state.failed = Some(retry);
                    state.error = Some(error.to_string());
                    if let Some(handler) = &state.error_handler {
                        handler("Navigation failed");
                    }
                    web_sys::console::error_1(&error.to_string().into());
                } else {
                    state.failed = None;
                    if let Some(handler) = &state.error_handler {
                        handler("");
                    }
                }
            }
        });
        Ok(())
    }
    fn navigate(&self, href: &str, mode: Mode) -> Result<(), RouterError> {
        let owner = self.0.upgrade().ok_or(RouterError::Disposed)?;
        let base = owner
            .try_borrow()
            .map_err(|_| RouterError::Busy)?
            .window
            .location()
            .href()?;
        self.request(Url::new_with_base(href, &base)?, mode)
    }
    pub fn retry(&self) -> Result<(), RouterError> {
        let owner = self.0.upgrade().ok_or(RouterError::Disposed)?;
        let failed = owner
            .try_borrow()
            .map_err(|_| RouterError::Busy)?
            .failed
            .clone();
        if let Some(failed) = failed {
            self.request(failed.url, failed.mode)
        } else {
            Ok(())
        }
    }
    pub fn push(&self, href: &str) -> Result<(), RouterError> {
        self.navigate(href, Mode::Push)
    }
    pub fn replace(&self, href: &str) -> Result<(), RouterError> {
        self.navigate(href, Mode::Replace)
    }
    pub fn back(&self) -> Result<(), RouterError> {
        self.history()?.back().map_err(Into::into)
    }
    pub fn forward(&self) -> Result<(), RouterError> {
        self.history()?.forward().map_err(Into::into)
    }
    fn history(&self) -> Result<History, RouterError> {
        self.0
            .upgrade()
            .ok_or(RouterError::Disposed)?
            .try_borrow()
            .map_err(|_| RouterError::Busy)?
            .window
            .history()
            .map_err(Into::into)
    }
    pub fn location(&self) -> Result<RouteContext, RouterError> {
        Ok(self
            .0
            .upgrade()
            .ok_or(RouterError::Disposed)?
            .try_borrow()
            .map_err(|_| RouterError::Busy)?
            .current
            .clone())
    }
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }
}
