use std::rc::Rc;

/// Platform-neutral event payload. Browser objects stay in the DOM adapter.
#[derive(Clone)]
pub struct UiEvent {
    pub kind: String,
    pub value: Option<String>,
    pub checked: Option<bool>,
    pub key: Option<String>,
    pub button: Option<i16>,
    pub ctrl_key: bool,
    pub meta_key: bool,
    pub shift_key: bool,
    pub alt_key: bool,
    prevent: Rc<dyn Fn()>,
    stop: Rc<dyn Fn()>,
}
impl UiEvent {
    pub fn new(kind: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            value: None,
            checked: None,
            key: None,
            button: None,
            ctrl_key: false,
            meta_key: false,
            shift_key: false,
            alt_key: false,
            prevent: Rc::new(|| {}),
            stop: Rc::new(|| {}),
        }
    }
    pub fn with_controls(
        mut self,
        prevent: impl Fn() + 'static,
        stop: impl Fn() + 'static,
    ) -> Self {
        self.prevent = Rc::new(prevent);
        self.stop = Rc::new(stop);
        self
    }
    pub fn prevent_default(&self) {
        (self.prevent)();
    }
    pub fn stop_propagation(&self) {
        (self.stop)();
    }
}
impl std::fmt::Debug for UiEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UiEvent")
            .field("kind", &self.kind)
            .field("value", &self.value)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// Clones share callback identity; a different callback is an explicit VDOM update.
#[derive(Clone)]
pub struct EventHandler(Rc<dyn Fn(UiEvent)>);
impl EventHandler {
    pub fn new(handler: impl Fn(UiEvent) + 'static) -> Self {
        Self(Rc::new(handler))
    }
    pub fn emit(&self, event: UiEvent) {
        (self.0)(event);
    }
}
impl PartialEq for EventHandler {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for EventHandler {}
impl std::fmt::Debug for EventHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventHandler(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn handlers_share_identity_and_controls_execute() {
        let calls = Rc::new(Cell::new(0));
        let c = calls.clone();
        let handler = EventHandler::new(move |event| {
            event.prevent_default();
            c.set(c.get() + 1);
        });
        assert_eq!(handler, handler.clone());
        assert_ne!(handler, EventHandler::new(|_| {}));
        let c = calls.clone();
        handler.emit(UiEvent::new("submit").with_controls(move || c.set(c.get() + 10), || {}));
        assert_eq!(calls.get(), 11);
    }
}
