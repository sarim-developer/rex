# REX — Rust-native web framework

REX owns its component model, Virtual DOM, reconciliation, HTML serialization, and WASM browser runtime. **Milestones 1–8 are implemented:** foundation, diff engine, browser runtime, file-based routing, persistent layouts/state, native HTTP SSR with real hydration/static export, the REX CLI/developer tooling, and the milestone 8 production build/deployment foundation. Dependency-tracked signals/memos/effects, recoverable view/resource failures and a checkout-independent bundled SDK are implemented. Streaming, wider browser certification and production-scale load validation remain later work.

The old Yew starter is preserved in `.archive/yew-starter/`, excluded from the workspace. The active framework uses no frontend framework or JavaScript application runtime. Browser bindings use wasm-bindgen/web-sys; syntax infrastructure uses Syn/Quote/Proc-macro2.

## REX CLI

```sh
cargo install --path crates/rex-cli --locked
rex doctor
rex new my-app
cd my-app
rex dev
```

Install Trunk, wasm-bindgen-cli 0.2.130 and the WASM target first; see the [CLI guide](docs/cli.md). `rex build` produces an optimized server plus browser assets; `rex start` serves it. Generated projects contain their own versioned SDK under vendor/rex and use relative dependencies; the original framework checkout is not needed.

## Run

Native hello-world:

```sh
cargo run -p hello-world
```

Interactive Rust/WASM demo:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
cd examples/counter
trunk serve
```

Open http://127.0.0.1:8080. For the automatically routed multipage application:

```sh
cd examples/multipage # from the repository root
trunk serve
```

Open http://127.0.0.1:8081. Its build.rs calls `rex_build::cargo_routes("src/app")`; adding a page.rs registers it on the next build without manual route lists.

Trunk supplies compilation and the preview server for now; it is not the planned `rex dev` command. Its rebuilds use document refresh, not state-preserving HMR. Application behavior is Rust; generated JavaScript is WASM interoperability/bootstrap glue.

## HTTP SSR and hydration

```sh
cd examples/multipage # from repository root
trunk build --dist ../../dist/ssr
cargo run -- --serve ../../dist/ssr 127.0.0.1:8082
```

Open http://127.0.0.1:8082/dashboard?initial=7. HTML is rendered by the native server before WASM loads; hydration reuses the compatible DOM, restores the layout state, binds handlers and continues with SPA navigation. GET/HEAD, real 404/405 responses and correct asset MIME types are implemented. Native HTTP uses Tokio/Hyper/Tower, not a frontend/server framework wrapper.

Layout slots opt into transfer with `layout.serializable_state(...)`; ordinary state/resources are excluded. Versioned state is embedded as raw-text-safe non-executable JSON. Corrupt state is rejected, while compatible server DOM is adopted and incompatible DOM is repaired with a hydration report.

Separate static export is available after the same browser build:

```sh
cargo run -- --ssg ../../dist/ssr /tmp/rex-static-site
```

Choose a new output directory. The example exports concrete static routes; dynamic routes need supplied concrete paths. These are example native modes, not the future REX CLI. See [SSR/hydration contracts](docs/ssr-hydration.md) for state, protocol, recovery, host requirements and limitations.

## Components

```rust
use rex::prelude::*;

#[component]
pub fn Greeting(name: String) -> Element {
    view! { <h1>{format!("Hello, {name}!")}</h1> }
}

let tree = view! { <Greeting name="REX" /> };
```

`#[component]` defines a component type and typed `GreetingProps`. `view!` constructs REX virtual nodes directly. Missing, unknown, and incorrectly typed props fail compilation. Fragments, conditional expressions, optional children, collected iterators, keys, attributes, and DOM properties are supported.

Events are Rust callbacks:

```rust
use rex::prelude::*;
let button = view! {
    <button on:click={|event| event.prevent_default()}>"Click"</button>
};
```

Dynamic event closures require braces; named callback paths also work. `UiEvent` exposes input value/checked state, keyboard key, mouse/pointer button, modifier keys, `prevent_default()`, and `stop_propagation()`. Event callbacks do not become HTML attributes. Builder users can reuse an `EventHandler` through `.event(name, handler)`.

## File-based routes

```rust
use rex::prelude::*;

// src/app/blog/[slug]/page.rs
#[page]
pub fn Page(route: RouteContext) -> Element {
    view! { <main><h1>{route.param("slug").unwrap_or("").to_owned()}</h1><Link href="/">"Home"</Link></main> }
}
```

Static routes, dynamic parameters, nested paths, required/optional catch-alls, route groups, build-time conflict diagnostics, and a custom root not-found page are implemented. REX generates the registry and JSON manifest. Internal navigation uses History API push/replace/popstate with link eligibility checks, queued page updates, hash scrolling, and same-document Back/Forward scroll restoration. See [routing contracts](docs/routing.md) for setup, naming, exceptions, ownership and limitations.

## Persistent layouts

Place `layout.rs` next to a page or above a route subtree:

```rust
use rex::prelude::*;

#[layout]
pub fn Layout(children: Element, layout: LayoutContext) -> Element {
    let count = layout.state("count", || 0usize).unwrap();
    let increment = count.clone();
    view! {
        <section>
            <button on:click={move |_| increment.update(|n| *n += 1).unwrap()}>{count.get()}</button>
            <div>{children}</div>
        </section>
    }
}
```

Shared layouts render once on entry and remain mounted while their source/prefix-parameter identity matches. Sibling navigation updates the page outlet. State updates refresh the layout and its tracked layout/page readers; unrelated snapshots are reused. Pages share ancestor state through `route.layout("dashboard/layout.rs")`. Leaving a branch disposes its state/resources; returning creates fresh instances.

The multipage demo now has actual root/dashboard/users/dynamic-user layouts, retained inputs, counters and cross-page state. See [layout contracts](docs/layouts.md) for scope identity, dependency granularity, cleanup and the fixed-outlet-location constraint.

## Current runtime

- Element/text/component/fragment VNodes, stable keys and component type identity.
- Explicit text, attribute, property, event-handler, insertion, removal, replacement, and move patches.
- Keyed reconciliation selects stationary nodes with an increasing subsequence and moves existing DOM ranges.
- Mounted fragments/components use comment boundaries, including empty fragments. Logical VNode paths map to mounted nodes/ranges rather than raw DOM child indices.
- `rex::dom::Mount` owns a DOM root and supports synchronous root or local `update_at` operations. The mount host must initially be empty.
- `rex::client::App` owns a mounted application. Its weak `AppHandle` queues root/local snapshots, coalesces same-path requests, rejects overlapping ancestor/descendant requests in the same pending batch, and cancels pending work on disposal.
- Event callback changes reuse the original native listener registration. Removal, replacement, and unmount detach listeners and release their Rust captures.
- Local updates render/diff only the explicitly selected subtree. The example counter does not reevaluate the lab or shell.
- Boolean/text DOM properties are validated and reset from the destination snapshot when removed, including reflected attributes such as `disabled`.

This is an explicit low-level update API. General signal subscriptions, arbitrary component scheduling and lifecycle hooks have not been implemented; router-owned layout scopes now provide named state, tracked layout/page reads and disposal. Subtree addressing currently uses logical paths and requires caller-owned stable structure. It is not the final ergonomic application API.

## Workspace

| Crate | Responsibility |
| --- | --- |
| `rex-vdom` | Owned nodes, event callback identity, diffing, patch operations |
| `rex-core` | Component contract and render snapshots |
| `rex-macros` | `#[component]`, strict `view!` parsing/code generation |
| `rex-render` | Plain/marked HTML serialization and form initialization |
| `rex-dom` | Browser mounting, node/range mapping, patch application, listener ownership |
| `rex-client` | Application ownership and queued explicit local updates |
| `rex-router` | Native matcher/registry, Link, target-gated browser History API runtime |
| `rex-build` | Host-side file discovery, conflict validation, code/manifest generation |
| `rex-server` | Native HTTP SSR, bounded public assets, safe shell/state embedding, static export |
| `rex` | Public facade and prelude |

Browser bindings are target-gated and excluded from native builds. No native HTTP/server tooling enters the browser dependency tree.

## Verify

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p counter --target wasm32-unknown-unknown --features test-api -- -D warnings
cargo clippy -p multipage --target wasm32-unknown-unknown --features test-api -- -D warnings
cargo fmt --all --check
npm ci
npx playwright install chromium
npm run test:browser
```

Browser tests need Trunk and Python 3 on PATH. The harness builds with the `test-api` feature before starting a static test server, so build failure cannot be masked by an older bundle. An optional `REX_TEST_BROWSER` absolute executable path selects an existing Chromium installation. Test-only WASM exports are absent from the normal example build.

Current acceptance: **85 Rust tests and 47 Chromium tests pass**, alongside CLI live-development, production and lifecycle acceptance. Reconciliation is checked against 4,225 virtual-tree transformations and **256 real DOM transformations** using component/fragment ranges. Browser checks cover input/focus/node identity, sibling render isolation, registration counts, callbacks on retained detached nodes, property defaults, event cancellation, queued update coalescing, validation recovery, and cancellation after disposal. These checks are not performance benchmarks or cross-browser certification.

## Production deployment

`rex build` creates a verified native/WASM bundle with SHA-256 metadata. `rex start --host 127.0.0.1 --port 3000` verifies and runs it. Copy the complete dist to a compatible deployment host and run `REX_HOST=127.0.0.1 PORT=3000 ./server/application` there; no Rust, Cargo, Trunk, Node, framework checkout or REX CLI is needed at runtime. SIGTERM drains connections within a bounded deadline.

See the [production contract](docs/production.md), [measured benchmarks](docs/benchmarks.md), [milestone 8 report](docs/milestone-8.md) and [CLI guide](docs/cli.md). Runtime-only container, systemd and reverse-proxy examples live in deploy/. Linux CI is configured; this session's executed acceptance is macOS/Chromium.

## Reactive state, recovery and distribution

The `/reactivity` example SSR-renders and hydrates real signals/memos/effects, independently scheduled child views, resource loading/error/retry and route-owned cleanup. See [reactive APIs](docs/reactivity.md), [failure handling](docs/failure-handling.md), [distribution](docs/distribution.md) and the [completion report](docs/completion.md).

`rex new` embeds its own SDK. Versioned native CLI/source archives with SHA-256 checksums are built by `python3 scripts/release.py --output NEW_DIRECTORY`; no registry publication is required to install those artifacts. Full CLI and archive acceptance verify independent application native/WASM builds and relocated runtime operation.

## Remaining work

State-preserving HMR remains pending.

Streaming, partial hydration, server functions/data loaders, remote registry publication, cross-platform deployment certification and production workload profiling remain pending. Hydration currently traverses the shared tree, with no listeners for nodes without events.

See [architecture](docs/architecture.md), [layout contracts](docs/layouts.md), [SSR/hydration contracts](docs/ssr-hydration.md), and [milestone 8 report](docs/milestone-8.md) for exact boundaries and verification.
