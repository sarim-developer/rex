use rex::router::BrowserRouter;
use std::cell::RefCell;
use wasm_bindgen::JsValue;
thread_local! {static NOTICE:RefCell<Option<rex::client::App>>=const {RefCell::new(None)};}
thread_local! {pub static ROUTER:RefCell<Option<BrowserRouter>>=const {RefCell::new(None)};}
pub fn start() -> Result<(), JsValue> {
    let doc = web_sys::window().unwrap().document().unwrap();
    let host = doc.get_element_by_id("outlet").unwrap();
    let registry = crate::routes::registry().map_err(|e| JsValue::from_str(&e.to_string()))?;
    let seed = doc.get_element_by_id("__rex_state");
    let mut router = if let Some(seed) = &seed {
        let state = serde_json::from_str::<rex::router::HydrationState>(
            &seed.text_content().unwrap_or_default(),
        )
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
        BrowserRouter::hydrate(&host, registry, state)
    } else {
        BrowserRouter::mount(&host, registry)
    }
    .map_err(|e| JsValue::from_str(&e.to_string()))?;
    if let Some(report) = router.hydration_report() {
        let root = doc.document_element().unwrap();
        root.set_attribute(
            "data-hydration-replaced",
            &report.replaced_subtrees.to_string(),
        )?;
        root.set_attribute("data-hydration-reused", &report.reused_nodes.to_string())?;
        root.set_attribute(
            "data-hydration-root-recovered",
            if report.root_recovered {
                "true"
            } else {
                "false"
            },
        )?;
    }
    if let Some(seed) = seed {
        seed.remove();
    }
    doc.document_element()
        .unwrap()
        .set_attribute("data-rex-hydrated", "true")?;
    let status = doc.create_element("div")?;
    status.set_attribute("id", "rex-navigation-status")?;
    doc.body().unwrap().append_child(&status)?;
    let notice = rex::client::App::mount(&status, rex::vdom::VNode::fragment([]))
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let handle = notice.handle();
    let retry = router.handle();
    router.on_error(move |message| {
        let next = if message.is_empty() {
            rex::vdom::VNode::fragment([])
        } else {
            let retry = retry.clone();
            rex::vdom::VElement::new("aside")
                .attr("role", "alert")
                .child("Navigation failed. Your current page is preserved.")
                .child(
                    rex::vdom::VElement::new("button")
                        .attr("id", "rex-navigation-retry")
                        .on("click", move |_| {
                            let _ = retry.retry();
                        })
                        .child("Retry"),
                )
                .build()
        };
        let _ = handle.update(next);
    });
    NOTICE.with(|owner| *owner.borrow_mut() = Some(notice));
    ROUTER.with(|owner| *owner.borrow_mut() = Some(router));
    Ok(())
}

pub fn show_startup_error() {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if doc.get_element_by_id("rex-startup-error").is_some() {
        return;
    }
    let Ok(notice) = doc.create_element("aside") else {
        return;
    };
    let _ = notice.set_attribute("id", "rex-startup-error");
    let _ = notice.set_attribute("role", "alert");
    notice.set_text_content(Some("This page could not become interactive. "));
    if let Ok(link) = doc.create_element("a") {
        let _ = link.set_attribute("href", "");
        let _ = link.set_attribute("data-rex-reload", "");
        link.set_text_content(Some("Reload to retry"));
        let _ = notice.append_child(&link);
    }
    if let Some(body) = doc.body() {
        let _ = body.append_child(&notice);
    }
}
