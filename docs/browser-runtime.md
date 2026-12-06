# Browser runtime contracts — milestone 3

## Mount ownership

`rex-dom` compiles its implementation only for `wasm32`. The native crate exposes no browser API. `Mount::new(&host, snapshot)` requires an empty host and validates the entire snapshot before mounting. It builds detached nodes first, then appends the completed root. This is not hydration and never clears preexisting host content.

A mounted tree mirrors logical VNode structure. Elements/text map to native nodes. Components/fragments map to start/end comments and their mounted children. Components have one logical render child at index zero; empty fragments still have a stable two-comment range. Moving a keyed component transfers all native nodes in its range, keeping their identity and uncontrolled input values.

`Mount::update(next)` performs root reconciliation. `Mount::update_at(&path, next)` reconciles only a selected subtree; its patch paths are relative to that subtree. Non-root updates cannot change their sibling key. The caller must keep path structure stable; a future component-instance registry/scheduler will replace manual addressing for ordinary applications.

Invalid snapshots (including duplicate keys, mixed keyed siblings, unsafe/unsupported tags, invalid attributes, and unsupported property types) fail before DOM mutation. External code must not mutate framework-owned DOM. Unexpected browser/ownership errors during patch application poison the mount; subsequent updates reject rather than pretending a partially patched tree matches the old snapshot. There is no rollback/recovery mechanism for externally corrupted DOM yet.

Dropping a mount removes its root range and drops every registered listener, even if JavaScript still retains references to the detached DOM nodes. Caller-added siblings outside the owned root are not cleared.

## Property behavior

Text properties: input/textarea/button/option `value`. Boolean properties: input `checked`, option `selected`, select `multiple`, and `disabled` on form controls. Other names/types are rejected. This excludes arbitrary expando properties, innerHTML, and outerHTML.

Attributes are applied before property patches. If an attribute changes while a same-named property remains bound, the diff emits a property patch to restore its authoritative value. Removing a property derives the reset value from the destination virtual attributes/text, not live reflected attributes: assigning disabled=true can itself create a live `disabled` attribute that is absent from both virtual attribute maps. Input/textarea/option text defaults and form boolean defaults are restored accordingly. Property writes compare current values first to avoid redundant writes that could disturb input selection.

The native HTML serializer still supports its original documented form-property subset; textarea.value serialization is not yet implemented there. This difference must be resolved before SSR/hydration acceptance.

## Events

`VElement.events` owns a map from browser event names to `EventHandler`s. A handler is a reference-counted Rust closure; clones share identity, while a new closure causes SetEventHandler. The diff includes listener additions, changes, and removals. The browser adapter keeps one native registration per element/event and a replaceable callback slot. It clones/releases the slot borrow before entering user code.

Closures are held by Rust and removed with removeEventListener before their wasm-bindgen handles drop. No forgotten closures or global permanent listener registry are used. Captures owned only by mounted callbacks are released on unmount. Ordinary UI callbacks should capture an AppHandle, which is weak, rather than creating an ownership cycle.

`UiEvent` is platform neutral. The DOM adapter converts target input/textarea/select values, checked state, keyboard keys, mouse/pointer button and modifiers. Controls call through to the live event's preventDefault and stopPropagation. Named custom events work through the same API. Custom-event `detail`, raw browser targets, pointer coordinates, listener capture/passive/once options, and event delegation are not exposed yet. Focus/blur use direct registrations, so non-bubbling events work.

The macro supports `on:click={move |event| ...}` and `on:click=handler_path` on HTML tags. Callback props on components use named Rust properties. Event closures require braces in this prototype.

## Application update queue

`App` is the retained application owner. Dropping it drops its mount. `AppHandle` stores a Weak reference, so callbacks in the mounted snapshot cannot keep their owner alive. Updates are scheduled through wasm-bindgen-futures on the JavaScript microtask queue; native event callbacks finish before their listener registrations may be changed or removed by patching.

Same-path pending requests coalesce to the latest snapshot. Disjoint subtree requests share a tick. Pending ancestor/descendant requests are rejected as OverlappingUpdates to prevent applying a stale child address after an ancestor changes. Disposed handles reject work. Pending work uses a weak owner and cannot revive an application after it is dropped.

Update submission reports scheduling errors synchronously; validation/DOM failures discovered during the queued commit are logged and retained for `App::take_error()`. `commits()` counts successful subtree commits, not frame batches. Reentrant requests while the client state is already borrowed report Busy.

This is not a reactive signal engine, hook system, automatic component scheduler, or final public application API. The counter example explicitly reconstructs only its local render snapshot. Its sibling render count and actual native DOM are checked in Chromium.

## Infrastructure references

Browser primitives are accessed through [web-sys](https://docs.rs/web-sys/latest/web_sys/). Callback ownership follows [wasm-bindgen Closure](https://docs.rs/wasm-bindgen/latest/wasm_bindgen/closure/struct.Closure.html). Scheduling uses [wasm-bindgen-futures](https://docs.rs/wasm-bindgen-futures/latest/wasm_bindgen_futures/), not a JavaScript UI runtime.

## Milestone 5 update

The router now supplies a retained LayoutSession above this low-level backend. Layouts have source/prefix-parameter identity, scoped state and tracked layout/page reads; ordinary layout application code does not need manual DOM paths. See [layout contracts](layouts.md). The generic App/Mount path APIs remain low-level and unchanged.

## Milestone 6 update

[HTTP SSR and hydration](ssr-hydration.md) now implement the next boundary: explicitly opted-in state/identity transfer, marked HTML, native HTTP and DOM adoption. Earlier statements describing SSR/hydration as pending refer to the historical milestone documented above. General signals/production hardening remain pending.
