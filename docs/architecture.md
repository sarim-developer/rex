# REX foundation architecture

## Decision: own framework behavior

REX owns its VNode model, component expansion, HTML serializer, and reconciliation algorithm. Syn, Quote, and Proc-macro2 are syntax infrastructure. There is no dependency on a frontend framework. Ten nonempty crates establish the current dependency boundaries. Milestone 3 added rex-dom/rex-client; milestone 4 added rex-router/rex-build. Milestone 6 adds native rex-server; general reactivity and CLI tooling remain future work.

Dependency direction:

```text
application -> rex facade -> rex-core -> rex-vdom
                        -> rex-render -> rex-vdom
                        -> rex-macros (compile time only)
```

`rex-vdom`, `rex-core`, and `rex-render` depend only on the standard library and each other. Macros run on the host; their generated application code uses REX types and needs no parser at runtime.

## Component contract

`Component` defines associated `Props` and `render(Props) -> Element`. `Element` aliases `VNode`. `render_component::<C>` evaluates a definition and stores its fully qualified Rust type identity alongside the rendered snapshot. Props use ordinary Rust ownership and type checking.

The component macro preserves the callable function, defines a component type in the type namespace, generates a `NameProps` structure, and implements `Component`. Components must be safe, synchronous, nongeneric functions with named parameters and an explicit return type. This prototype expects owned property types; borrowed properties requiring generated lifetimes and generic components are not supported. All props are required. There is no implicit default-prop system.

Ordinary Component definitions still produce immutable render snapshots. Milestone 5 adds router-owned persistent layout scopes, cached templates, named state, reader dependencies and disposal. Shared layouts are not reevaluated merely for navigation; state changes refresh the owning layout and consuming layout/page snapshots. General component hooks, arbitrary child-component scheduling and prop-equality policies remain pending.

## Macro syntax

- Native tags: `<main class="container">"text"</main>`.
- Namespaced components: `<widgets::Greeting name="REX" />`.
- Children expressions: `{expression}` converted via `IntoVNode`.
- Conditional expressions return VNodes: `{if ready { view! { <p>"Ready"</p> } } else { view! {} }}`.
- Lists: `{items.iter().map(|item| view! { <li key={item.id}>{item.name.clone()}</li> }).collect::<Vec<_>>()}`.
- Fragments: `<> ... </>`; multiple top-level nodes also create a fragment.
- Optional children: `Option<T>`; absent values create an empty fragment.
- Nested component children map to a required `children: Element` property.
- String, numeric, and optional HTML attribute values use `IntoAttribute`; boolean true is presence and false is omission.
- `key` is metadata, not a serialized attribute. Text with a key becomes a keyed fragment.
- DOM properties use `prop:name={value}` with `PropertyValue::Text` or `PropertyValue::Bool`.
- Browser events now use `on:click={handler}` or named paths. Dynamic attribute values require braces. Components start with uppercase letters. Props use Rust identifiers. Invalid syntax, duplicate attrs/props, malformed nesting, unsupported signatures, and unsupported syntax yield compile errors.

General component hooks/context are pending. Milestone 5 exports layout state/context and cleanup APIs. UiEvent/EventHandler and WASM DOM/client APIs arrived in milestone 3; milestone 4 adds #[page], RouteContext, Link, route discovery and the browser router. Unsupported features are not silently accepted.

The generated paths currently assume the dependency is named `rex`; Cargo dependency renaming is not supported yet. Markup has no SVG namespace handling or HTML parser normalization. Iterators must be collected into a Vec. Attribute spreading and generic component tags are not supported.

## Reconciliation contract

`diff(old, new) -> Result<Vec<Patch>, DiffError>` validates both entire snapshots before calculating operations. An unchanged tree returns an empty patch list. Matching text changes produce SetText. Matching tags compare attribute and property maps and then their children. Node-kind, tag, key, or component-type changes produce a ReplaceNode. Same-type components reconcile their render snapshots.

Patch paths are **logical VNode paths**, not `childNodes` indices. Elements and fragments have indexed child lists. Component path index `0` addresses the render snapshot. The milestone-3 DOM adapter maintains a mounted mapping and represent fragments/components as ranges, including empty ranges. This separation makes the diff testable without a browser and avoids pretending fragments are real DOM elements.

Operations apply sequentially against the tree produced by previous operations. MoveNode's destination index is measured after removal from its source. UpdateProperty with `None` means resetting the removed property to its platform default; the browser adapter will own the actual DOM reset semantics.

For unkeyed lists, siblings are reconciled by index, removals go from back to front, and new tail nodes are inserted. Identity follows position. For unique keyed lists:

1. Remove keys that do not occur in the destination, in descending index order.
2. Map destination keys to their original positions.
3. Choose an increasing subsequence of existing nodes to leave in place.
4. Work backwards with a stable next-sibling anchor, inserting missing keys and moving existing keys outside that subsequence.
5. Reconcile each surviving node's content at its final index.

This minimizes moves for the retained unique keys; it does not promise a globally minimal edit script for arbitrary changed node types. LIS selection is O(n log n); current Vec/index simulation can make patch generation O(n²). Improving that data structure requires benchmarks, not unsupported speed claims. Snapshot equality checks and owned patch payloads also incur allocation/traversal costs.

Sibling lists must be entirely keyed or entirely unkeyed; mixed mode is rejected. Transitioning between the two modes explicitly removes and reinserts those children. Duplicate keys are errors, even for otherwise equal trees. Identical keys in different sibling scopes are valid.

## HTML serialization

The serializer flattens component/fragment snapshots, escapes text and attribute values, emits sorted attributes, validates names, and rejects children on void elements. Raw-text tags such as script/style are rejected until dedicated APIs can define their escaping behavior. HTML event attributes are rejected; VElement event callbacks are omitted from serialized HTML and are registered by the browser runtime.

The supported serialized DOM properties are input/button/option `value`, input `checked`, option `selected`, select `multiple`, and boolean `disabled` on form controls. These properties override corresponding attributes. Other properties produce errors rather than misleading HTML. The VDOM diff itself supports arbitrary property names, leaving browser support for the next milestone.

Plain render_to_string has no markers; milestone 6 adds render_hydratable, explicit serialized state, native HTTP shells and DOM adoption. Streaming remains pending. Escaping is not a complete URL/content sanitizer. Namespace-aware DOM creation and additional browser parser normalization remain outside the certified hydration subset.

## Ownership boundaries

VNode snapshots own data and reference-counted callback closures. There is no unsafe code or native HTTP dependency. Platform-neutral UiEvent/EventHandler live in rex-vdom; browser event objects and listener registrations live in target-gated rex-dom. AppHandle is weak to avoid mounted callback/owner cycles. Explicit queued local updates are implemented; reactive subscriptions and automatic component lifecycle scheduling are future work.

Native components and the HTML serializer do not depend on browser bindings. Browser DOM/client code is behind wasm32 target boundaries and does not depend on native HTTP/tooling. See [browser runtime contracts](browser-runtime.md) for actual node-range mounting, event cleanup, queued updates, failures, and limitations.

## Routing boundary

rex-router owns the native matcher/registry and WASM History API runtime. rex-build owns host-side discovery and generated registries/manifests. Applications include generated modules from Cargo OUT_DIR. Build dependencies do not become runtime WASM dependencies. Route rendering uses REX components and patches. See [routing contracts](routing.md); milestone 5 now owns nested layout instances/state in rex-router; see layouts.md.

## Layout state boundary

The router owns persistent layout scopes, cached outlet templates, typed named state slots, weak read dependencies and cleanup. No empty reactivity crate was created. These APIs are intentionally scoped to layout/page rendering, not a complete general signal engine. Browser invalidations apply through the existing DOM diff backend; native sessions remain browser-independent. See [layout contracts](layouts.md).

## SSR/hydration boundary

The native rex-server crate wraps low-level Tokio/Hyper/Tower HTTP infrastructure; it does not own UI rendering. Marked HTML comes from rex-render, state/identity transfer from the layout session, and actual node adoption/repair from rex-dom. BrowserRouter selects retained hydration ownership. Server dependencies are target-gated out of WASM. See [SSR/hydration contracts](ssr-hydration.md).

## Production and tooling boundary

The native rex-cli orchestrates Cargo/Trunk builds and records/verifies SHA-256 bundle metadata. It does not add runtime tooling dependencies to compiled applications. The bounded HTTP/1 server supports custom/signal shutdown and graceful draining. The generated native application resolves bundled assets relative to its executable and can run after relocation. See [production contracts](production.md) and [measurements](benchmarks.md).

## Reactive ownership and recoverable views

rex-reactive owns signal dependency tracking, memo evaluation, effect scheduling/cleanup and retained view scopes. rex-client supplies a standalone browser host adapter; rex-router retains those view trees inside layout lifetimes and runs effects after DOM commits. Typed view errors propagate to the nearest boundary; async resources use request generations to reject stale results. The CLI embeds a source SDK and starter snapshot for checkout-independent generation. See [reactive contracts](reactivity.md), [failure recovery](failure-handling.md) and [distribution](distribution.md).
