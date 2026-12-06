use wasm_bindgen::prelude::*;
#[wasm_bindgen]
pub fn router_push(href: &str) -> Result<(), JsValue> {
    rex::router::use_router()
        .and_then(|r| r.push(href))
        .map_err(|e| JsValue::from_str(&e.to_string()))
}
#[wasm_bindgen]
pub fn router_replace(href: &str) -> Result<(), JsValue> {
    rex::router::use_router()
        .and_then(|r| r.replace(href))
        .map_err(|e| JsValue::from_str(&e.to_string()))
}
#[wasm_bindgen]
pub fn router_back() -> Result<(), JsValue> {
    rex::router::use_router()
        .and_then(|r| r.back())
        .map_err(|e| JsValue::from_str(&e.to_string()))
}
#[wasm_bindgen]
pub fn router_forward() -> Result<(), JsValue> {
    rex::router::use_router()
        .and_then(|r| r.forward())
        .map_err(|e| JsValue::from_str(&e.to_string()))
}
#[wasm_bindgen]
pub fn router_error() -> Option<String> {
    super::browser::ROUTER.with(|r| r.borrow().as_ref().and_then(|r| r.take_error()))
}
#[wasm_bindgen]
pub fn router_dispose() {
    super::browser::ROUTER.with(|r| {
        r.borrow_mut().take();
    });
}
#[wasm_bindgen]
pub fn router_restart() -> Result<(), JsValue> {
    let document = web_sys::window().unwrap().document().unwrap();
    let router = rex::router::BrowserRouter::mount(
        &document.get_element_by_id("outlet").unwrap(),
        crate::routes::registry().unwrap(),
    )
    .map_err(|e| JsValue::from_str(&e.to_string()))?;
    super::browser::ROUTER.with(|r| *r.borrow_mut() = Some(router));
    Ok(())
}

thread_local! {static SAVED_STATE:std::cell::RefCell<Option<rex::router::LayoutState<usize>>>=const {std::cell::RefCell::new(None)};}
#[wasm_bindgen]
pub fn layout_cleanup_count(name: &str) -> usize {
    crate::CLEANUPS.with(|counts| counts.borrow().get(name).copied().unwrap_or(0))
}
#[wasm_bindgen]
pub fn save_layout_state(id: &str) -> Result<(), JsValue> {
    let route = rex::router::use_router()
        .and_then(|r| r.location())
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let state = route
        .layout(id)
        .ok_or_else(|| JsValue::from_str("layout not active"))?
        .state("count", || 0usize)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    SAVED_STATE.with(|saved| *saved.borrow_mut() = Some(state));
    Ok(())
}
#[wasm_bindgen]
pub fn saved_state_alive() -> bool {
    SAVED_STATE.with(|saved| saved.borrow().as_ref().is_some_and(|s| s.is_alive()))
}
#[wasm_bindgen]
pub fn set_saved_state(value: usize) -> bool {
    SAVED_STATE.with(|saved| {
        saved
            .borrow()
            .as_ref()
            .is_some_and(|s| s.set(value).is_ok())
    })
}

#[wasm_bindgen]
pub fn run_hydration_checks() -> Result<String, JsValue> {
    use rex::{dom::Mount, prelude::*};
    use std::{cell::Cell, rc::Rc};
    use wasm_bindgen::JsCast;
    let doc = web_sys::window().unwrap().document().unwrap();
    let host = doc.create_element("div")?;
    doc.get_element_by_id("outlet")
        .unwrap()
        .parent_element()
        .unwrap()
        .append_child(&host)?;
    fn ensure(ok: bool, message: &str) -> Result<(), JsValue> {
        if ok {
            Ok(())
        } else {
            Err(JsValue::from_str(message))
        }
    }
    let calls = Rc::new(Cell::new(0));
    let c = calls.clone();
    let tree = view! {<section><p id="adjacent">"a""b"""</p><button id="hydrate-button" on:click={move |_|c.set(c.get()+1)}>"Hit"</button><input id="controlled" value="default" prop:value={"server"}/><input id="checked" type="checkbox" prop:checked={false}/><textarea id="area" prop:value={"server area"}>"default area"</textarea></section>};
    host.set_inner_html(
        &rex::render_hydratable(&tree).map_err(|e| JsValue::from_str(&e.to_string()))?,
    );
    let input: web_sys::HtmlInputElement = host
        .query_selector("#controlled")?
        .unwrap()
        .unchecked_into();
    input.set_value("early edit");
    let checked: web_sys::HtmlInputElement =
        host.query_selector("#checked")?.unwrap().unchecked_into();
    checked.set_checked(true);
    let area: web_sys::HtmlTextAreaElement =
        host.query_selector("#area")?.unwrap().unchecked_into();
    area.set_value("early area edit");
    let button = host.query_selector("#hydrate-button")?.unwrap();
    let paragraph = host.query_selector("#adjacent")?.unwrap();
    let (mut mount, report) =
        Mount::hydrate(&host, tree.clone()).map_err(|e| JsValue::from_str(&e.to_string()))?;
    ensure(
        report.replaced_subtrees == 0,
        "matching hydration replaced nodes",
    )?;
    ensure(
        input.value() == "early edit" && input.default_value() == "default",
        "input dirty/default values",
    )?;
    ensure(checked.checked(), "checkbox edit overwritten")?;
    ensure(
        area.value() == "early area edit" && area.default_value()? == "default area",
        "textarea edit/default values",
    )?;
    ensure(
        Mount::hydrate(&host, tree.clone()).is_err(),
        "double hydration accepted",
    )?;
    button.dispatch_event(&web_sys::Event::new("click")?)?;
    ensure(calls.get() == 1, "hydrated listener not exactly once")?;
    let next = view! {<section><p id="adjacent">"updated""b"""</p><button id="hydrate-button">"Hit"</button><input id="controlled" value="default"/><input id="checked" type="checkbox"/><textarea id="area">"default area"</textarea></section>};
    mount
        .update(next)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    ensure(
        paragraph.is_same_node(
            host.query_selector("#adjacent")?
                .as_ref()
                .map(|node| node.as_ref()),
        ),
        "text patch replaced paragraph",
    )?;
    ensure(
        paragraph.text_content().as_deref() == Some("updatedb"),
        "adjacent/empty text patch",
    )?;
    ensure(
        input.value() == "default" && !checked.checked() && area.value() == "default area",
        "removed properties did not reset",
    )?;
    button.dispatch_event(&web_sys::Event::new("click")?)?;
    ensure(calls.get() == 1, "removed hydration handler fired")?;
    drop(mount);
    ensure(!host.has_child_nodes(), "hydrated mount cleanup left nodes")?;
    host.remove();
    Ok("hydration checks passed".into())
}
