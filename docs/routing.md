# File-based routing and SPA navigation — milestone 4

## Application setup

An application depends on `rex` and uses `rex-build` only as a build dependency. Its build.rs contains:

```rust
fn main() {
    rex_build::cargo_routes("src/app").expect("REX route generation failed");
}
```

Its application source includes the generated registry:

```rust
mod routes {
    include!(concat!(env!("OUT_DIR"), "/rex-routes.rs"));
}
```

On WASM, retain `rex::router::BrowserRouter::mount(&host, routes::registry()?)` for the application's lifetime. The host must initially be empty. The multipage example shows a full working setup. This is not SSR or hydration.

`rex-build` scans recursively at Cargo build time, emits modules and render functions into `rex-routes.rs`, and writes `rex-routes.json` alongside it in Cargo OUT_DIR. The manifest records pattern, source relative to src/app, and context-prop presence. Source/module order and manifest serialization are deterministic. Absolute paths in generated Rust locate the actual source modules; those generated Rust files are local build artifacts rather than portable checked-in assets.

Cargo watches the application directory, including additions/removals. No handwritten route enum or registration list is needed. Runtime updates to the route set require a rebuild; the REX development watcher is a later milestone. Trunk supplies the current external preview/build loop.

## File conventions

| File | Pattern |
| --- | --- |
| `src/app/page.rs` | `/` |
| `src/app/about/page.rs` | `/about` |
| `src/app/blog/[slug]/page.rs` | `/blog/:slug` |
| `src/app/dashboard/users/[id]/page.rs` | `/dashboard/users/:id` |
| `src/app/docs/[...path]/page.rs` | `/docs/*path` (one or more segments) |
| `src/app/files/[[...path]]/page.rs` | `/files/*path?` (zero or more segments) |
| `src/app/(marketing)/pricing/page.rs` | `/pricing` |
| `src/app/not-found.rs` | Custom root fallback |

Pages export either `#[page] pub fn Page() -> Element` or `#[page] pub fn Page(route: RouteContext) -> Element`. A custom root fallback exports `#[component] pub fn NotFound()` or `NotFound(route: RouteContext)`. With no custom fallback, a built-in 404 VNode is used. The page attribute generates the same typed component machinery as component and validates its page signature.

`RouteContext` contains encoded pathname, raw search/hash strings (including their `?`/`#` prefixes), resolved pattern, and decoded named parameters. `route.param("slug")` returns an optional string slice. Catch-all values join the decoded segments with `/`; callers needing the original segment boundaries should use pathname for now. The router does not parse query strings into a multimap yet.

Static segments take priority over dynamic ones at each path position; exact routes take priority over trailing catch-alls. Conflicting static paths, equivalent dynamic shapes (even with different parameter names), and equivalent catch-all shapes fail the build. Invalid/repeated parameter names and nonterminal catch-alls fail too. Groups organize files without adding URL segments and cannot create duplicate URL shapes. Symlinks inside the app tree are rejected. Unrelated Rust files are not registered as routes.

Path matching is segment based and accepts a trailing slash. Repeated slashes, embedded query/hash, malformed percent encodings, invalid UTF-8, and decoded NUL are rejected by the core matcher. Each segment is decoded separately, so an encoded slash stays inside a parameter value; `+` is not converted to a space in path parameters. Browser URL normalization happens before matching.

## Links and APIs

```rust
use rex::prelude::*;
let nav = view! { <Link href="/about">"About"</Link> };
```

Link is a real REX component rendering a real anchor, not JavaScript markup. Ordinary anchors also participate in routing. A document-level bubbling listener intercepts eligible clicks; it leaves native behavior for:

- External origins or unsupported protocols.
- Non-primary or modified clicks (Ctrl/Meta/Shift/Alt).
- Already-prevented events.
- Downloads.
- Targets other than empty or `_self`, including a default base target.
- Anchors with `data-rex-reload` or `rel="external"`.

Eligibility uses document.baseURI for relative links. Browser events decide modifier/button behavior; the router does not emulate new tabs or downloads. Same-origin HTTP(S) destinations resolve to a page or the fallback rather than reloading. Unknown routes remain within the SPA.

On WASM, `use_router()` returns a Result<RouterHandle, RouterError>. The handle is weak and offers push, replace, back, forward, location and is_alive. Push/replace accept same-origin HTTP(S) URLs; external requests return an error so callers can explicitly choose native navigation. Pages should use their passed RouteContext while rendering; the router state is borrowed during render, so methods that access it can report Busy if called reentrantly.

## Commit and ownership

Navigation is queued until a microtask; same-tick requests coalesce to the latest destination. Destination rendering and DOM validation happen before URL mutation. The router stores the old entry's scroll position, uses pushState or replaceState, applies REX's VDOM patches, updates its context, and scrolls after the DOM is ready. Navigating to the same exact URL is a no-op. Query/hash changes keep the pathname key; a different pathname selects a new page identity. There is no automatic signal scheduler or application-state restoration yet.

Back/Forward is handled by popstate; pushState/replaceState do not synthesize popstate. Every managed entry uses a namespaced `__rex_v1` marker. Existing object state fields are preserved when updating an entry; a preexisting primitive state is retained under `__rex_previous_state`. New pushed entries contain the router marker. Scroll positions are retained in memory for managed same-document entries. Push/replace scroll to a destination fragment when found, otherwise to the top. Pop restores the saved coordinates. Full reload/restart scroll recovery, foreign-history entry tracking, focus management, and bfcache handling are not complete.

Only one BrowserRouter can be active per browser realm/document. Drop unregisters click/popstate listeners, cancels pending work through weak ownership, restores the previous scrollRestoration setting, and unmounts its outlet. The current example header is now inside a discovered root layout (milestone 5); see layouts.md for the retained scope/outlet implementation.

Scheduling errors are returned immediately. Commit errors are logged and available through BrowserRouter::take_error. Invalid destinations and History API failures leave the visible page in place. An unexpected DOM failure after URL mutation poisons the mount and restores the displayed URL using replaceState when possible; it does not roll back a newly allocated history entry. Application render panics are not caught: error boundaries are still pending.

## Host and scope

A static deployment host must serve the application HTML for navigation requests such as `/blog/hello`; assets must keep their own correct responses/MIME types. The test-only Python server has HTML Accept-based fallback. Client 404 rendering is not an HTTP 404 status response. There is no rex-server implementation yet.

Route loading/error boundaries, server data loaders, lazy route chunks, base-path deployment, async transitions, SSR/hydration, prefetching, middleware and the REX CLI remain outside milestone 4. Milestone 5 now discovers layout.rs and retains scoped instances. See layouts.md; the description of milestone-4-only limitations above is historical.

The native route matcher/registry contains no browser bindings. rex-build is host-only build infrastructure. The WASM runtime uses web-sys/wasm-bindgen and REX DOM patches, with no UI/router framework dependency.

Browser semantics are grounded in [History API](https://developer.mozilla.org/en-US/docs/Web/API/History), [popstate](https://developer.mozilla.org/en-US/docs/Web/API/Window/popstate_event), and [scrollRestoration](https://developer.mozilla.org/en-US/docs/Web/API/History/scrollRestoration).

## Milestone 5 update

The current generated registry also carries ancestor layout chains, and BrowserRouter uses a retained LayoutSession. The manifest records each route's layout source ids. Stateless registry rendering still supports native snapshot serialization; browser ownership and state semantics are specified in [layouts](layouts.md).

## Milestone 6 update

[HTTP SSR and hydration](ssr-hydration.md) now implement the next boundary: explicitly opted-in state/identity transfer, marked HTML, native HTTP and DOM adoption. Earlier statements describing SSR/hydration as pending refer to the historical milestone documented above. General signals/production hardening remain pending.
