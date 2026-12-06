# Reactive state and component ownership

REX now supplies a platform-neutral reactive graph in `rex-reactive`, reexported as `rex::reactive`. Signals collect reads automatically, memo outputs suppress equal-value downstream notifications, and effects unsubscribe/resubscribe when their dependencies change. Native runtimes flush explicitly. Browser adapters batch work into microtasks. Graphs are request/application-local; deliberately shared signals can notify consumers in separate runtimes without observer-ID collisions.

## Retained views in routes

Use a dedicated nested file layout for state which must be disposed when that route branch exits:

```rust
use rex::prelude::*;

#[layout]
pub fn Layout(children: Element, layout: LayoutContext) -> Element {
    let counter = layout.reactive("counter", |cx| {
        let count = cx.signal("count", || 0u32)?;
        let click = count.clone();
        let double = cx.memo("double", {
            let count = count.clone();
            move || count.get() * 2
        })?;
        Ok(view! {
            <section>
                <output>{count.get()}</output>
                <output>{double.get()}</output>
                <button on:click={move |_| { click.update(|n| *n += 1).unwrap(); }}>"Increment"</button>
            </section>
        })
    }).expect("live layout scope");
    view! { <main>{counter}<div>{children}</div></main> }
}
```

`LayoutContext::reactive` owns one retained `ViewTree` per key for that layout instance. It composes with the existing native SSR, hydration, router and layout lifecycle. A layout can contain multiple reactive views. An ancestor layout keeps its reactive state across child navigation; an exited layout disposes it. For custom failure UI, handle the returned LayoutError instead of using expect.

A view function returns `Result<Element, ErrorInfo>`. Its signals/memos are named stable slots. `cx.component("child", render)` creates an independent render observer; only components which read changed sources rerun. Parent/sibling component render functions stay cached when a leaf changes. The containing route layout may run again to compose the retained snapshots; reconciliation still patches only changed DOM. Use stable child keys for conditional/reordered components. Internal mixed keyed/static children receive stable positional keys for static nodes. Duplicate keys remain invalid.

`#[component]` remains the stateless, typed component definition macro. Reactive ownership is explicit through ViewContext, so existing stateless components continue to work. This API does not imply React hook order or automatically convert every function into a stateful component.

## Signals and memos

- `cx.signal(key, initializer)`/`scope.signal(...)` initialize once in that live owner. A different type for an existing key returns TypeMismatch.
- `get` tracks the read; `try_get` additionally returns errors for disposed handles. `untrack(|| ...)` reads without subscribing.
- `set` suppresses equal values and requires PartialEq. `replace` and `update` invalidate subscribers explicitly. Multiple synchronous writes coalesce before the browser commit.
- `memo` caches a computation and tracks its inputs dynamically. An equal output does not invalidate consumers. Calling a keyed memo again updates its computation closure, allowing a rerender to supply changed props.
- Mutations from memo/view computations are rejected; render functions must stay pure. Event handlers and effects may write signals. Borrow conflicts are returned as Busy.
- Computations and effects detach obsolete dependencies on rerun. Feedback is bounded (100 executions of one observer in a cascade, with an additional per-flush work limit), reports Cycle, and cancels that pending cascade.

Initializers must agree between SSR and hydration. To supply nondefault server values, initialize reactive signals from explicit serialized application/layout state, for example an existing `layout.serializable_state` slot. Arbitrary signal values are not silently serialized; secret data must never become hydration state. Browser effects are not run during SSR. The `/reactivity` demo exercises the shared SSR/hydration path with matching initial values.

## Effects and disposal

```rust
cx.effect("subscription", {
    let count = count.clone();
    move || {
        let current = count.get();
        // Subscribe or update an external resource using current.
        Some(Box::new(move || {
            // Unsubscribe/release that resource.
        }))
    }
})?;
```

A keyed view effect is registered once; it reruns when signals read inside its callback change. Capture signal handles and read inside the effect instead of capturing a render-time scalar snapshot. Cleanup runs before a rerun and once on owner disposal. Browser effects run after the corresponding DOM commit, so DOM reads see the committed value. `Scope::try_effect` accepts a fallible callback and records typed diagnostics in `Runtime::take_errors`; ReactiveApp and layout contexts also expose diagnostic retrieval. `Scope::on_cleanup` registers other one-shot owner cleanup.

Removed component scopes stay alive until their candidate tree commits. A rejected DOM update therefore does not invalidate handlers on the still-visible old UI. A restored key before commit reuses its retained scope. Successful commit disposes removed children; root/layout drop cancels weak scheduled work and subscriptions. Signals/contexts/retry handles cannot retain their owner, though retained signal handles can retain their value allocation until those handles are dropped.

## Custom/native applications

A standalone `Runtime` creates strong `Owner` objects and weak `Scope` handles. `runtime.flush()` runs memo/view/effect work for non-DOM use. `ViewTree` adds retained component snapshots and `snapshot()` for native serialization. A custom renderer uses `flush_views()`, applies/validates the returned tree, calls `commit()`, then flushes effects after its commit.

On WASM, `rex::client::ReactiveApp::mount(host, render)` owns that process automatically; `hydrate(host, render)` adopts marked HTML and returns its hydration report. Retain the app owner; dropping it unmounts, runs cleanup and cancels pending microtasks. `take_error`/`take_reactive_errors` expose failures. ReactiveApp is an alternative host owner, so do not mount it on a host already owned by App/BrowserRouter.

## Async resources and failures

`Resource<T>::new(&scope, key)` retains state and request generation by stable key. `get()` returns Idle, Pending, Ready(value) or Error(message). Start requests from events/effects, not render functions:

```rust
// WASM event/effect:
rex::client::load_resource(&resource, async {
    // Await your request here and return Result<T, String>.
    Ok("Loaded".to_owned())
})?;
```

For another executor, `begin()` returns a request token and sets Pending; its `resolve(result)` commits only if still current. New requests, cancel and disposal prevent stale completion from updating the UI. `cancel()` returns the resource to Idle. Cancellation ignores completion; it does not promise to abort an arbitrary underlying network/timer future. A caller can additionally cancel its transport.

Render pending/error state explicitly or return `ErrorInfo` to a boundary. See [failure handling](failure-handling.md) and the working `examples/multipage/src/reactive_demo.rs`.
