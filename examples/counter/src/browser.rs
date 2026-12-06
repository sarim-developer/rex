use rex::{
    client::{App, AppHandle},
    prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use wasm_bindgen::JsValue;

thread_local! {
    static DEMO: RefCell<Option<App>> = const { RefCell::new(None) };
    static CONTROLS: RefCell<Option<App>> = const { RefCell::new(None) };
}
const COUNTER_PATH: &[usize] = &[1, 0];
const LAB_PATH: &[usize] = &[2, 0];
#[derive(Default)]
struct Model {
    count: Cell<usize>,
    counter_renders: Cell<usize>,
    lab_renders: Cell<usize>,
    items: RefCell<Vec<String>>,
    version: Cell<usize>,
    listening: Cell<bool>,
    hits: Cell<usize>,
    probes: Cell<usize>,
    extra: Cell<bool>,
    next_id: Cell<usize>,
    property: Cell<bool>,
    echo: RefCell<String>,
}
fn request(handle: &AppHandle, path: &[usize], next: Element) {
    if let Err(error) = handle.update_at(path.to_vec(), next) {
        web_sys::console::error_1(&error.to_string().into());
    }
}
#[component]
fn Counter(model: Rc<Model>, handle: AppHandle) -> Element {
    model.counter_renders.set(model.counter_renders.get() + 1);
    let state = model.clone();
    let onclick = move |_| {
        state.count.set(state.count.get() + 1);
        request(
            &handle,
            COUNTER_PATH,
            Counter(state.clone(), handle.clone()),
        );
    };
    view! {
        <section id="counter" class="card" data-renders={model.counter_renders.get()}>
            <p class="eyebrow">"01 / TARGETED SUBTREE UPDATE"</p>
            <h2>"One click. Local updates."</h2>
            <p>"The counter renders independently. The surrounding shell stays untouched."</p>
            <div class="counter-line"><strong id="count">{model.count.get()}</strong><button id="increment" on:click={onclick}>"Increment +"</button></div>
            <small>{format!("Counter renders: {}", model.counter_renders.get())}</small>
        </section>
    }
}
#[component]
fn Row(id: String, probe: EventHandler) -> Element {
    view! {
        <>
            <label data-key={id.clone()} on:rex-probe={move |e| probe.emit(e)}>
                <span>{id.clone()}</span><input aria-label={format!("Item {id}")} value={id.clone()} />
            </label>
            <span class="row-tail" data-tail={id.clone()}>{format!("/ {id}")}</span>
            {None::<Element>}
        </>
    }
}
#[component]
fn Lab(model: Rc<Model>, handle: AppHandle) -> Element {
    model.lab_renders.set(model.lab_renders.get() + 1);
    let handler = |action: fn(&Model)| {
        let state = model.clone();
        let handle = handle.clone();
        move |_| {
            action(&state);
            request(&handle, LAB_PATH, Lab(state.clone(), handle.clone()));
        }
    };
    let probe = {
        let state = model.clone();
        let handle = handle.clone();
        EventHandler::new(move |_| {
            state.probes.set(state.probes.get() + 1);
            request(&handle, LAB_PATH, Lab(state.clone(), handle.clone()));
        })
    };
    let rows = model
        .items
        .borrow()
        .iter()
        .map(|id| view! { <Row key={id} id={id.clone()} probe={probe.clone()} /> })
        .collect::<Vec<_>>();
    let mut action = VElement::new("button")
        .attr("id", "action")
        .child(format!("Active callback · +{}", model.version.get() + 1));
    if model.listening.get() {
        let state = model.clone();
        let handle = handle.clone();
        let version = model.version.get();
        action = action.on("click", move |_| {
            state.hits.set(state.hits.get() + version + 1);
            request(&handle, LAB_PATH, Lab(state.clone(), handle.clone()));
        });
    }
    let field = VElement::new("input")
        .attr("id", "property-field")
        .attr("aria-label", "Property field")
        .attr("value", "attribute-default");
    let field = if model.property.get() {
        field
            .property("value", "property-value".into())
            .property("disabled", true.into())
    } else {
        field
    };
    let input_handler = {
        let handle = handle.clone();
        let model = model.clone();
        move |event: UiEvent| {
            let value = event.value.unwrap_or_default();
            *model.echo.borrow_mut() = value.clone();
            request(&handle, &[2, 0, 7, 0], VNode::text(value));
        }
    };
    view! {
        <section id="lab" class="card" data-renders={model.lab_renders.get()}>
            <p class="eyebrow">"02 / KEYED RANGES & EVENTS"</p>
            <h2>"Identity survives movement."</h2>
            <p>"Edit an item, then reorder. Each row is a component with a multi-node fragment and an empty fragment."</p>
            <div class="actions">
                <button id="rotate" on:click={handler(|m| { let mut items = m.items.borrow_mut(); if items.len() > 1 { items.rotate_left(1); } })}>"Rotate"</button>
                <button id="insert" on:click={handler(|m| { let id=m.next_id.get(); m.next_id.set(id+1); { let mut items = m.items.borrow_mut(); let index = items.len().min(1); items.insert(index, format!("item-{id}")); } })}>"Insert"</button>
                <button id="remove" on:click={handler(|m| { m.items.borrow_mut().pop(); })}>"Remove last"</button>
                <button id="toggle-extra" on:click={handler(|m| m.extra.set(!m.extra.get()))}>"Toggle fragment"</button>
            </div>
            <div id="list">{rows}</div>
            <div id="fragment">{if model.extra.get() { view! { <><span id="extra-a">"Fragment A"</span><span id="extra-b">"Fragment B"</span></> } } else { view! {} }}</div>
            <div class="actions">
                {action}
                <button id="version" on:click={handler(|m| m.version.set(m.version.get()+1))}>"Replace callback"</button>
                <button id="listening" on:click={handler(|m| m.listening.set(!m.listening.get()))}>"Toggle listener"</button>
                <span>"Hits: "<output id="hits">{model.hits.get()}</output>" · Probes: "<output id="probes">{model.probes.get()}</output></span>
            </div>
            <p id="echo">{model.echo.borrow().clone()}</p>
            <input id="event-input" aria-label="Event input" on:input={input_handler} />
            <div class="actions"><button id="properties" on:click={handler(|m| m.property.set(!m.property.get()))}>"Toggle DOM properties"</button>{field}</div>
            <small>{format!("Lab renders: {}", model.lab_renders.get())}</small>
        </section>
    }
}
fn mount_demo() -> Result<(), JsValue> {
    let document = web_sys::window().unwrap().document().unwrap();
    let host = document.get_element_by_id("app").unwrap();
    let model = Rc::new(Model {
        items: RefCell::new(vec!["alpha".into(), "beta".into(), "gamma".into()]),
        listening: Cell::new(true),
        ..Model::default()
    });
    let app = App::mount(&host, view! {}).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let handle = app.handle();
    let tree = view! {
        <main>
            <header id="shell" data-renders="1"><p class="eyebrow">"REX / RUST-NATIVE BROWSER RUNTIME"</p><h1>"Real nodes."<br/><span>"Precise updates."</span></h1><p>"Own virtual DOM. Own reconciliation. Rust running as WebAssembly."</p><input id="unrelated" aria-label="Unrelated input" placeholder="This input stays untouched by counter updates" /></header>
            <Counter model={model.clone()} handle={handle.clone()} />
            <Lab model={model} handle={handle.clone()} />
            <footer>"MILESTONE 03 · DOM MOUNTING / PATCHING / EVENT OWNERSHIP"</footer>
        </main>
    };
    handle
        .update(tree)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    DEMO.with(|owner| *owner.borrow_mut() = Some(app));
    Ok(())
}
pub fn start() -> Result<(), JsValue> {
    mount_demo()?;
    let document = web_sys::window().unwrap().document().unwrap();
    let tree = view! {
        <nav class="owner-controls">
            <a href="https://www.rust-lang.org/">"REX"</a>
            <span>"Independent Rust runtime · development preview"</span>
            <button id="dispose" on:click={|_| { DEMO.with(|owner| { owner.borrow_mut().take(); }); }}>"Unmount demo"</button>
            <button id="remount" on:click={|_| { DEMO.with(|owner| { owner.borrow_mut().take(); }); mount_demo().expect("remount failed"); }}>"Mount fresh"</button>
        </nav>
    };
    let controls = App::mount(&document.get_element_by_id("controls").unwrap(), tree)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    CONTROLS.with(|owner| *owner.borrow_mut() = Some(controls));
    Ok(())
}
