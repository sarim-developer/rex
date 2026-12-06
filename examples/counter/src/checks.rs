//! Browser-only acceptance harness, excluded unless the test-api feature is requested.
use rex::{
    client::{App, ClientError},
    dom::{DomError, Mount},
    prelude::*,
};
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{Element, Event, HtmlInputElement};
fn ensure(ok: bool, message: &str) -> Result<(), JsValue> {
    if ok {
        Ok(())
    } else {
        Err(JsValue::from_str(message))
    }
}
fn error(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}
struct Host(Element);
impl Host {
    fn new() -> Result<Self, JsValue> {
        let document = web_sys::window().unwrap().document().unwrap();
        let element = document.create_element("div")?;
        element.set_attribute("hidden", "")?;
        document
            .get_element_by_id("app")
            .unwrap()
            .parent_element()
            .unwrap()
            .append_child(&element)?;
        Ok(Self(element))
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.0.remove();
    }
}
fn keyed(keys: &[u8]) -> ElementTree {
    ElementTree(VNode::fragment(keys.iter().map(|key| {
        VNode::Component(rex::vdom::VComponent {
            identity: "BrowserTestRow",
            key: None,
            rendered: Box::new(VNode::fragment([
                VElement::new("span")
                    .attr("data-key", key)
                    .child(key.to_string())
                    .build(),
                VNode::fragment([]),
                VElement::new("i")
                    .attr("data-tail", key)
                    .child("tail")
                    .build(),
            ])),
        })
        .with_key(*key)
    })))
}
struct ElementTree(VNode);
fn sequences(prefix: Vec<u8>, remaining: Vec<u8>, out: &mut Vec<Vec<u8>>) {
    out.push(prefix.clone());
    for (i, k) in remaining.iter().enumerate() {
        let mut next = prefix.clone();
        next.push(*k);
        let mut rest = remaining.clone();
        rest.remove(i);
        sequences(next, rest, out);
    }
}

#[wasm_bindgen]
pub fn run_dom_checks() -> Result<String, JsValue> {
    let host = Host::new()?;
    let mut mount = Mount::new(&host.0, view! { <p title="old">"before"</p> }).map_err(error)?;
    let paragraph = host.0.first_child().unwrap();
    let text = paragraph.first_child().unwrap();
    let next = view! { <p class="new">"after"</p> };
    ensure(
        mount.update(next.clone()).map_err(error)? == 3,
        "text/attribute patch count",
    )?;
    ensure(
        host.0.first_child().unwrap().is_same_node(Some(&paragraph)),
        "paragraph replaced",
    )?;
    ensure(
        paragraph.first_child().unwrap().is_same_node(Some(&text)),
        "text replaced",
    )?;
    ensure(
        mount.update(next).map_err(error)? == 0,
        "no-op emitted patches",
    )?;
    ensure(
        paragraph.text_content().as_deref() == Some("after"),
        "SetText failed",
    )?;
    mount.update(view! { <input value="fallback" prop:value={"controlled"} checked prop:checked={false} /> }).map_err(error)?;
    let input: HtmlInputElement = host.0.first_element_child().unwrap().unchecked_into();
    ensure(
        input.value() == "controlled" && !input.checked(),
        "initial properties",
    )?;
    mount
        .update(view! { <input value="fallback" checked /> })
        .map_err(error)?;
    ensure(
        input.value() == "fallback" && input.checked(),
        "removed properties must reset to defaults",
    )?;
    mount
        .update(view! { <input disabled={false} prop:disabled={true} /> })
        .map_err(error)?;
    mount
        .update(view! { <input disabled prop:disabled={true} /> })
        .map_err(error)?;
    mount
        .update(view! { <input disabled={false} prop:disabled={true} /> })
        .map_err(error)?;
    ensure(
        input.disabled(),
        "attribute removal overrode a bound property",
    )?;
    let before = host.0.inner_html();
    ensure(
        mount
            .update(
                VElement::new("div")
                    .property("innerHTML", "bad".into())
                    .build(),
            )
            .is_err(),
        "unsafe property accepted",
    )?;
    ensure(host.0.inner_html() == before, "invalid tree mutated DOM")?;
    mount.update(view! {}).map_err(error)?;
    ensure(
        host.0.text_content().as_deref() == Some(""),
        "empty range failed",
    )?;
    mount.update(view! { <>"x"<b>"y"</b></> }).map_err(error)?;
    ensure(
        host.0.text_content().as_deref() == Some("xy"),
        "range expansion failed",
    )?;
    mount.update(VNode::text("root-text")).map_err(error)?;
    ensure(
        host.0.text_content().as_deref() == Some("root-text"),
        "root replacement failed",
    )?;
    drop(mount);
    ensure(!host.0.has_child_nodes(), "drop failed to detach root")?;

    let mut all = vec![];
    sequences(vec![], vec![1, 2, 3], &mut all);
    let mut cases = 0;
    for old in &all {
        for new in &all {
            let mut mount = Mount::new(&host.0, keyed(old).0).map_err(error)?;
            let original = old
                .iter()
                .map(|k| {
                    (
                        *k,
                        host.0
                            .query_selector(&format!("[data-key='{k}']"))
                            .unwrap()
                            .unwrap(),
                        host.0
                            .query_selector(&format!("[data-tail='{k}']"))
                            .unwrap()
                            .unwrap(),
                    )
                })
                .collect::<Vec<_>>();
            mount.update(keyed(new).0).map_err(error)?;
            let order = host.0.query_selector_all("[data-key]")?;
            ensure(order.length() as usize == new.len(), "keyed child count")?;
            for (i, key) in new.iter().enumerate() {
                let node: Element = order.item(i as u32).unwrap().unchecked_into();
                ensure(
                    node.get_attribute("data-key") == Some(key.to_string()),
                    "keyed DOM order",
                )?;
                if let Some((_, first, tail)) = original.iter().find(|(k, _, _)| k == key) {
                    ensure(node.is_same_node(Some(first)), "keyed first node replaced")?;
                    ensure(
                        host.0
                            .query_selector(&format!("[data-tail='{key}']"))?
                            .unwrap()
                            .is_same_node(Some(tail)),
                        "keyed tail node replaced",
                    )?;
                }
            }
            let before = host.0.inner_html();
            ensure(
                mount.update(keyed(&[1, 1]).0).is_err(),
                "duplicate keys accepted",
            )?;
            ensure(
                host.0.inner_html() == before,
                "duplicate keys changed mounted DOM",
            )?;
            drop(mount);
            ensure(!host.0.has_child_nodes(), "range cleanup left nodes")?;
            cases += 1;
        }
    }
    // Removed, replaced, and unmounted listeners must also stop working on retained DOM nodes.
    let calls = Rc::new(Cell::new(0usize));
    let callback = |amount| {
        let calls = calls.clone();
        move |_| calls.set(calls.get() + amount)
    };
    let mut mount = Mount::new(
        &host.0,
        VElement::new("button").on("rex-probe", callback(1)).build(),
    )
    .map_err(error)?;
    let button = host.0.first_element_child().unwrap();
    button.dispatch_event(&Event::new("rex-probe")?)?;
    mount
        .update(
            VElement::new("button")
                .on("rex-probe", callback(10))
                .build(),
        )
        .map_err(error)?;
    button.dispatch_event(&Event::new("rex-probe")?)?;
    ensure(calls.get() == 11, "callback replacement failed")?;
    mount
        .update(VElement::new("button").build())
        .map_err(error)?;
    button.dispatch_event(&Event::new("rex-probe")?)?;
    ensure(calls.get() == 11, "removed handler fired")?;
    mount
        .update(
            VElement::new("button")
                .on("rex-probe", callback(100))
                .build(),
        )
        .map_err(error)?;
    mount.update(view! { <div /> }).map_err(error)?;
    button.dispatch_event(&Event::new("rex-probe")?)?;
    ensure(calls.get() == 11, "replaced node handler fired")?;
    drop(mount);
    let token = Rc::new(());
    let weak = Rc::downgrade(&token);
    let mount = Mount::new(
        &host.0,
        VElement::new("button")
            .on("click", move |_| {
                let _ = &token;
            })
            .build(),
    )
    .map_err(error)?;
    drop(mount);
    ensure(weak.upgrade().is_none(), "unmount leaked callback captures")?;
    host.0.set_text_content(Some("existing"));
    ensure(
        matches!(Mount::new(&host.0, view! {}), Err(DomError::HostNotEmpty)),
        "mount destroyed existing content",
    )?;
    ensure(
        host.0.text_content().as_deref() == Some("existing"),
        "existing host content lost",
    )?;
    Ok(format!("{cases} real DOM keyed transformations; text, attributes, properties, ranges, validation and event cleanup passed"))
}
async fn tick() -> Result<(), JsValue> {
    wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&JsValue::UNDEFINED)).await?;
    Ok(())
}
#[wasm_bindgen]
pub async fn run_client_checks() -> Result<String, JsValue> {
    let host = Host::new()?;
    let app = App::mount(&host.0, view! { <div><p>"a"</p><p>"b"</p></div> }).map_err(error)?;
    let handle = app.handle();
    let parent = host.0.first_element_child().unwrap();
    let first = parent.first_child().unwrap();
    let second = parent.last_child().unwrap();
    handle
        .update_at(vec![0], view! { <p>"1"</p> })
        .map_err(error)?;
    handle
        .update_at(vec![0], view! { <p>"2"</p> })
        .map_err(error)?;
    handle
        .update_at(vec![1], view! { <p>"3"</p> })
        .map_err(error)?;
    ensure(
        matches!(
            handle.update(view! {}),
            Err(ClientError::OverlappingUpdates)
        ),
        "overlapping queued updates accepted",
    )?;
    tick().await?;
    ensure(
        parent.text_content().as_deref() == Some("23"),
        "queued snapshots not applied",
    )?;
    ensure(app.commits() == 2, "same-path updates did not coalesce")?;
    ensure(
        parent.first_child().unwrap().is_same_node(Some(&first))
            && parent.last_child().unwrap().is_same_node(Some(&second)),
        "local update replaced sibling nodes",
    )?;
    handle
        .update_at(vec![0], VElement::new("p").build().with_key("changed"))
        .map_err(error)?;
    tick().await?;
    ensure(
        app.take_error().is_some(),
        "invalid local identity was not reported",
    )?;
    ensure(
        parent.text_content().as_deref() == Some("23"),
        "invalid local update mutated DOM",
    )?;
    handle
        .update_at(vec![0], view! { <p>"recovered"</p> })
        .map_err(error)?;
    tick().await?;
    ensure(
        app.take_error().is_none(),
        "valid update after rejection failed",
    )?;
    handle
        .update(view! { <div>"should never mount"</div> })
        .map_err(error)?;
    drop(app);
    tick().await?;
    ensure(
        !host.0.has_child_nodes(),
        "queued work revived disposed application",
    )?;
    ensure(
        !handle.is_alive() && matches!(handle.update(view! {}), Err(ClientError::Disposed)),
        "disposed handle accepted work",
    )?;
    // Self-unmount from inside the owner's own active callback must be safe too.
    let owner = Rc::new(std::cell::RefCell::new(None::<App>));
    let weak = Rc::downgrade(&owner);
    let tree = view! { <button on:click={move |_| { if let Some(owner)=weak.upgrade() { owner.borrow_mut().take(); } }}>"dispose self"</button> };
    *owner.borrow_mut() = Some(App::mount(&host.0, tree).map_err(error)?);
    let button = host.0.first_element_child().unwrap();
    button.dispatch_event(&Event::new("click")?)?;
    ensure(
        !host.0.has_child_nodes(),
        "self-unmount did not detach root",
    )?;
    button.dispatch_event(&Event::new("click")?)?;
    Ok("local updates, coalescing, overlap rejection, error recovery and disposal passed".into())
}

#[wasm_bindgen]
pub fn run_event_checks() -> Result<String, JsValue> {
    let host = Host::new()?;
    let seen = Rc::new(Cell::new(0u32));
    let s = seen.clone();
    let keyboard = move |e: UiEvent| {
        if e.key.as_deref() == Some("Enter") && e.ctrl_key {
            s.set(s.get() | 1);
        }
    };
    let s = seen.clone();
    let pointer = move |e: UiEvent| {
        if e.button == Some(1) && e.meta_key {
            s.set(s.get() | 2);
        }
    };
    let s = seen.clone();
    let change = move |e: UiEvent| {
        if e.value.as_deref() == Some("changed") && e.checked == Some(true) {
            s.set(s.get() | 4);
        }
    };
    let s = seen.clone();
    let focus = move |_| s.set(s.get() | 8);
    let s = seen.clone();
    let blur = move |_| s.set(s.get() | 16);
    let s = seen.clone();
    let submit = move |e: UiEvent| {
        e.prevent_default();
        s.set(s.get() | 32);
    };
    let bubbled = Rc::new(Cell::new(0));
    let b = bubbled.clone();
    let outer = move |_| b.set(b.get() + 1);
    let tree = view! {
        <form on:submit={submit} on:rex-bubble={outer}>
            <input id="fixture-input" on:keydown={keyboard} on:pointerdown={pointer} on:change={change} on:focus={focus} on:blur={blur} on:rex-bubble={|e| e.stop_propagation()} />
        </form>
    };
    let _mount = Mount::new(&host.0, tree).map_err(error)?;
    let input: HtmlInputElement = host.0.query_selector("input")?.unwrap().unchecked_into();
    input.set_value("changed");
    input.set_checked(true);
    input.dispatch_event(&Event::new("change")?)?;
    let init = web_sys::KeyboardEventInit::new();
    init.set_key("Enter");
    init.set_ctrl_key(true);
    let keyboard = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init)?;
    input.dispatch_event(keyboard.as_ref())?;
    let init = web_sys::PointerEventInit::new();
    init.set_button(1);
    init.set_meta_key(true);
    let pointer = web_sys::PointerEvent::new_with_event_init_dict("pointerdown", &init)?;
    input.dispatch_event(pointer.as_ref())?;
    input.dispatch_event(web_sys::FocusEvent::new("focus")?.as_ref())?;
    input.dispatch_event(web_sys::FocusEvent::new("blur")?.as_ref())?;
    let init = web_sys::EventInit::new();
    init.set_cancelable(true);
    init.set_bubbles(true);
    let event = Event::new_with_event_init_dict("submit", &init)?;
    ensure(
        !host
            .0
            .first_element_child()
            .unwrap()
            .dispatch_event(&event)?
            && event.default_prevented(),
        "preventDefault did not reach browser event",
    )?;
    input.dispatch_event(&Event::new_with_event_init_dict("rex-bubble", &init)?)?;
    ensure(
        bubbled.get() == 0,
        "stopPropagation did not reach browser event",
    )?;
    ensure(
        seen.get() == 63,
        "keyboard/pointer/change/focus/blur/submit payload failure",
    )?;
    Ok(
        "keyboard, pointer, change, focus, blur, submit, preventDefault and stopPropagation passed"
            .into(),
    )
}

#[wasm_bindgen]
pub async fn reactive_app_checks() -> Result<JsValue, JsValue> {
    use rex::{
        client::ReactiveApp,
        reactive::{Resource, Signal},
    };
    use std::cell::RefCell;
    let host = Host::new()?;
    let state = Rc::new(RefCell::new(None::<Signal<u32>>));
    let effect = Rc::new(Cell::new(0));
    let cleanup = Rc::new(Cell::new(0));
    let app = ReactiveApp::mount(&host.0, {
        let (state, effect, cleanup) = (state.clone(), effect.clone(), cleanup.clone());
        move |cx| {
            let signal = cx.signal("count", || 0)?;
            *state.borrow_mut() = Some(signal.clone());
            cx.effect("verify", {
                let (signal, effect, cleanup) = (signal.clone(), effect.clone(), cleanup.clone());
                move || {
                    let value = signal.get();
                    let text = web_sys::window()
                        .unwrap()
                        .document()
                        .unwrap()
                        .get_element_by_id("standalone-reactive-count")
                        .unwrap()
                        .text_content()
                        .unwrap();
                    if text == value.to_string() {
                        effect.set(effect.get() + 1);
                    }
                    let cleanup = cleanup.clone();
                    Some(Box::new(move || cleanup.set(cleanup.get() + 1)))
                }
            })?;
            Ok(VElement::new("output")
                .attr("id", "standalone-reactive-count")
                .child(signal.get().to_string())
                .build())
        }
    })
    .map_err(error)?;
    async fn tick() {
        for _ in 0..6 {
            let _ = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&JsValue::NULL))
                .await;
        }
    }
    tick().await;
    ensure(effect.get() == 1, "initial effect sees mounted DOM")?;
    let signal = state.borrow().as_ref().unwrap().clone();
    signal.set(1).map_err(error)?;
    signal.set(2).map_err(error)?;
    tick().await;
    ensure(effect.get() == 2, "coalesced effect sees updated DOM")?;
    ensure(cleanup.get() == 1, "effect cleanup before rerun")?;
    ensure(app.take_error().is_none(), "reactive app has no errors")?;
    signal.set(3).map_err(error)?;
    drop(app);
    tick().await;
    ensure(cleanup.get() == 2, "cleanup on drop")?;
    ensure(signal.set(4).is_err(), "disposed handles reject updates")?;
    ensure(
        host.0.child_nodes().length() == 0,
        "drop unmounts and cancels pending task",
    )?;
    let owner = rex::reactive::Runtime::new().owner();
    let resource = Resource::<String>::new(&owner.scope(), "request").map_err(error)?;
    rex::client::load_resource(&resource, async { Ok("done".into()) }).map_err(error)?;
    drop(owner);
    tick().await;
    Ok(JsValue::from_str("reactive-app-pass"))
}
