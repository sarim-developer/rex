# Persistent nested layouts — milestone 5

## File convention and component API

Every `layout.rs` under `src/app` can export:

```rust
use rex::prelude::*;

#[layout]
pub fn Layout(children: Element, layout: LayoutContext) -> Element {
    let count = layout.state("count", || 0usize).unwrap();
    let increment = count.clone();
    view! {
        <section>
            <button on:click={move |_| increment.update(|n| *n += 1).unwrap()}>
                {count.get()}
            </button>
            <div>{children}</div>
        </section>
    }
}
```

The `layout` prop is optional for static shells; `children: Element` is required. The attribute generates a normal typed REX component. Build-time discovery validates the public Layout signature, generates its component renderer and records the physical ancestor chain in each route's JSON manifest. Layouts are composed outermost to innermost, including route-group directories. There is no fixed depth limit in the implementation; eight levels are exercised natively and four in Chromium.

A layout must include `children` exactly once. It is an opaque framework outlet placeholder, not arbitrary empty content. Omitting or duplicating it is rejected before the destination reaches the DOM. The outlet's logical location and ancestor node kinds/tags/keys must remain stable across renders of an active layout. If state-dependent markup moves the outlet or changes its ancestor type, the update reports InvalidOutlet instead of silently remounting its descendants. Put conditional shell content in stable wrappers around an unchanged outlet location.

## Instance identity and navigation

`LayoutSession` owns real active layout scopes rather than merely reconstructing a wrapped page VNode for each URL. Each scope has a generation id, typed state slots, cleanup registry and cached render template. Identity uses the layout source id plus decoded dynamic parameters belonging to that layout's directory prefix. The parent chain is compared in order; only the longest shared prefix is reused.

- `/dashboard` → `/dashboard/settings`: root and dashboard scopes, shell DOM, handlers, state and uncontrolled input values remain mounted. Shared layout render functions are not called again solely for this navigation.
- `/dashboard/users/42` → `/dashboard/users/42/activity`: root, dashboard, users and dynamic user scopes all remain.
- `/dashboard/users/42` → `/dashboard/users/43`: root/dashboard/users remain, but the user scope and its descendants are replaced because the prefix parameter changed.
- Query/hash changes do not change layout identity. Alternate encodings with the same decoded prefix parameter retain the layout too.
- Leaving a branch disposes that suffix. Returning later, including through Back, creates fresh state; there is no hidden keep-alive cache of exited layouts.
- Groups are physical scopes with their own source ids even though they add no URL segment.
- Unknown routes use the root fallback chain only. Root state remains; nested layouts are left. Nested not-found boundaries are not implemented yet.

The page remains keyed by pathname. Different pathnames reset page identity; query/hash changes reconcile the same page. Layout ids in `data-instance` are runtime generation diagnostics, not stable SSR hydration markers.

Preparing a transition can initialize new candidate scopes without disposing the active chain. The router validates the destination and changes history/DOM before committing the new session chain. Successful commit releases the exited scopes after their native listeners have been detached. A rejected transition drops only new candidates and retains active scopes; candidate resources are cleaned even when the candidate never mounts.

## Scoped state and shared reads

`layout.state::<T>(key, initializer)` stores one owned `T` per named slot and active instance. T must be static; `get()` additionally requires Clone. The initializer runs only when the slot is absent. Reusing a key with another type returns TypeMismatch. Handles contain the value cell plus a weak owner, so externally retained state handles do not retain a layout instance.

`LayoutState::get()` returns a cloned value and records a dependency during a framework layout/page render. `update`/`set` change the value and queue invalidation of the owner. The browser then refreshes that layout and any layout/page snapshots that read that scope. Non-reading child layouts/pages keep their cached render snapshots. Subscribers are captured anew on render and represented by weak references; there is no permanent global subscriber registry.

Tracking is currently at **layout-scope and layout/page render granularity**, not individual slot or arbitrary child-component granularity. Any update to a scope can refresh consumers of other slots in that scope. Updates invalidate even when the value compares equal. This is a scoped state foundation, not a complete signals/effects/memo engine.

Layouts can access a parent with `layout.ancestor("layout.rs")`. Pages receive ancestor contexts through RouteContext:

```rust
let dashboard = route.layout("dashboard/layout.rs").unwrap();
let count = dashboard.state("count", || 0usize).unwrap();
// count.get() inside the page render subscribes this page snapshot.
// count.update(...) from a page event updates the owning layout and its readers.
```

A state mutation during render is rejected. Mutations through handles whose owner is gone return Disposed. Reading a retained stale handle returns its last retained value, but cannot revive an owner or register a live subscription.

Browser invalidations run in microtasks after event callbacks finish. Multiple requests see the latest scope revisions; successful application records committed revisions so redundant refresh tasks become no-ops. Refreshing state does not change history or run route scroll policy. Cached templates/page VNodes are cloned into a composed tree; the current diff still traverses that tree. This is not a performance claim or constant-time update system.

## Cleanup and ownership

`layout.on_cleanup(key, callback)` registers a cleanup once per key and instance. Duplicate registrations retain the original callback. Initialize resources once, such as in a state initializer, rather than allocating new external resources on each render. Cleanup runs once when the scope's last instance ownership ends, with exited descendants disposed before their ancestors (including abandoned candidates and full-session disposal). State values then drop normally. Cleanup callbacks must not panic or reenter borrowed router operations.

Layout contexts, state owner links, reader dependencies and router invalidation closures use weak ownership. Native event registrations remain owned by mounted DOM nodes and are removed before layout scope disposal. A detached DOM node retained in JavaScript cannot invoke its old listener. A stale state handle cannot enqueue work after disposal. Dropping the router clears all active layouts and pending work.

`RouteRegistry::render/prepare` remain one-shot native snapshot APIs. They create temporary layout scopes for serialization; those scopes do not remain alive after the snapshot is returned. Use a retained LayoutSession for custom persistent native ownership, or BrowserRouter for actual browser navigation. Native HTML serialization works with the composed snapshots, but there is no state transfer or hydration yet.

## Limits and next work

- No general component hooks/signals/effects/memos, effect cleanup scheduling, async layouts, Suspense/loading/error boundaries or cross-tab state persistence.
- The fixed-outlet ancestry rule is deliberate; arbitrary outlet reparenting is unsupported.
- Browser callback/render panics are not caught. Unexpected DOM corruption keeps the prior poison/error policy.
- There are no nested not-found boundaries or layout-level route data loaders.
- Chromium was tested; Firefox/WebKit and heap/performance profiling are not claimed.
- Next milestone is native HTTP SSR, initial state transfer and real hydration. Current native HTML serialization alone is not that acceptance criterion.

## Milestone 6 update

[HTTP SSR and hydration](ssr-hydration.md) now implement the next boundary: explicitly opted-in state/identity transfer, marked HTML, native HTTP and DOM adoption. Earlier statements describing SSR/hydration as pending refer to the historical milestone documented above. General signals/production hardening remain pending.
