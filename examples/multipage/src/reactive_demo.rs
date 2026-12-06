use rex::{
    prelude::*,
    reactive::{Retry, ViewContext},
};
use std::{cell::Cell, rc::Rc};
pub fn render(cx: &ViewContext) -> Result<Element, ErrorInfo> {
    let visible = cx.signal("visible", || true)?;
    let toggle = visible.clone();
    let count = Rc::new(Cell::new(0));
    let mut body = VElement::new("main")
        .attr("id", "reactivity")
        .child(VElement::new("h1").child("Reactive Rust"))
        .child(
            VElement::new("button")
                .attr("id", "toggle-reactive")
                .on("click", move |_| {
                    toggle.update(|v| *v = !*v).unwrap();
                })
                .child("Toggle counter"),
        );
    if visible.get() {
        body = body.child(cx.component("counter", counter));
    }
    body = body.child(cx.component("sibling", move |cx| {
        count.set(count.get() + 1);
        Ok(VElement::new("aside")
            .attr("id", "reactive-sibling")
            .attr("data-renders", cx.renders())
            .child("Independent sibling")
            .build())
    }));
    body = body.child(cx.boundary("failure", failure, failable));
    body = body.child(cx.component("resource", resource));
    Ok(body.build())
}
fn counter(cx: &ViewContext) -> Result<Element, ErrorInfo> {
    let count = cx.signal("count", || 0u32)?;
    let increment = count.clone();
    let doubled = cx.memo("double", {
        let count = count.clone();
        move || count.get() * 2
    })?;
    cx.effect("dom", {
        let count = count.clone();
        move || {
            let value = count.get();
            #[cfg(target_arch = "wasm32")]
            if let Some(root) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("reactive-counter"))
            {
                // Executed after the UI commit; records both the signal and committed text.
                let text = root.text_content().unwrap_or_default();
                let _ = root.set_attribute("data-effect-saw", &format!("{value}:{text}"));
            }
            #[cfg(not(target_arch = "wasm32"))]
            let _ = value;
            None
        }
    })?;
    Ok(VElement::new("section")
        .attr("id", "reactive-counter")
        .attr("data-renders", cx.renders())
        .child(
            VElement::new("output")
                .attr("id", "reactive-count")
                .child(count.get().to_string()),
        )
        .child(
            VElement::new("output")
                .attr("id", "reactive-double")
                .child(doubled.get().to_string()),
        )
        .child(
            VElement::new("button")
                .attr("id", "reactive-increment")
                .on("click", move |_| {
                    increment.update(|v| *v += 1).unwrap();
                })
                .child("Increment"),
        )
        .child(
            VElement::new("input")
                .attr("id", "reactive-input")
                .attr("aria-label", "Reactive input"),
        )
        .build())
}
fn failure(_: &ErrorInfo, retry: Retry) -> Element {
    VElement::new("section")
        .attr("id", "reactive-error")
        .attr("role", "alert")
        .child("The operation failed.")
        .child(
            VElement::new("button")
                .attr("id", "reactive-retry")
                .on("click", move |_| {
                    retry.retry().unwrap();
                })
                .child("Retry"),
        )
        .build()
}
fn failable(cx: &ViewContext) -> Result<Element, ErrorInfo> {
    let failing = cx.signal("failed", || false)?;
    let attempts = cx.signal("attempts", || Rc::new(Cell::new(false)))?;
    // Retry reruns the view; the first explicit failure returns a fallback, the next succeeds.
    if failing.get() && !attempts.get().replace(true) {
        return Err(ErrorInfo::new("example request failed"));
    }
    let failing = failing.clone();
    Ok(VElement::new("section")
        .attr("id", "reactive-success")
        .child(
            VElement::new("button")
                .attr("id", "reactive-fail")
                .on("click", move |_| {
                    failing.set(true).unwrap();
                })
                .child("Simulate failure"),
        )
        .build())
}
fn resource(cx: &ViewContext) -> Result<Element, ErrorInfo> {
    let resource = Resource::<String>::new(&cx.scope()?, "data")?;
    let load = resource.clone();
    let fail = resource.clone();
    let state = match resource.get() {
        ResourceState::Idle => "Idle".into(),
        ResourceState::Pending => "Loading…".into(),
        ResourceState::Ready(value) => value,
        ResourceState::Error(_) => "Request failed; retry available".into(),
    };
    let button = VElement::new("button")
        .attr("id", "resource-load")
        .on("click", move |_| {
            #[cfg(target_arch = "wasm32")]
            rex::client::load_resource(&load, async {
                delay().await;
                Ok("Loaded".into())
            })
            .unwrap();
            #[cfg(not(target_arch = "wasm32"))]
            let _ = &load;
        })
        .child("Load / retry");
    let fail = VElement::new("button")
        .attr("id", "resource-fail")
        .on("click", move |_| {
            #[cfg(target_arch = "wasm32")]
            rex::client::load_resource(&fail, async {
                delay().await;
                Err("example network failure".into())
            })
            .unwrap();
            #[cfg(not(target_arch = "wasm32"))]
            let _ = &fail;
        })
        .child("Fail request");
    Ok(VElement::new("section")
        .attr("id", "reactive-resource")
        .child(
            VElement::new("output")
                .attr("id", "resource-state")
                .attr("role", "status")
                .child(state),
        )
        .child(button)
        .child(fail)
        .build())
}
#[cfg(target_arch = "wasm32")]
async fn delay() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 150)
            .unwrap();
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}
