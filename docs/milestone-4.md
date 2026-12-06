# Milestone 4 — file-based routing and SPA navigation

**Acceptance: passed.** Routes are discovered from application files, compiled into a registry, and navigated using REX's own History API runtime and DOM patch engine. Eligible internal navigation keeps the same browser document; Back/Forward, query/hash URLs, deep-link refresh and same-document scroll restoration are verified.

## Files created

- `crates/rex-router/Cargo.toml`, `crates/rex-router/src/lib.rs`, `crates/rex-router/src/browser.rs`: native patterns/matcher/registry, Link component, browser runtime and native tests.
- `crates/rex-build/Cargo.toml`, `crates/rex-build/src/lib.rs`: discovery/code generation, manifest serialization, signature/conflict diagnostics and filesystem tests.
- `examples/multipage/Cargo.toml`, `build.rs`, `Trunk.toml`, `index.html`, `style.css`, `src/main.rs`, `src/browser.rs`, `src/checks.rs`.
- Eight automatically registered page files under `examples/multipage/src/app`: root, about, blog/new, blog/[slug], dashboard/users/[id], docs/[...path], files/[[...path]], and (marketing)/pricing. Also `src/app/not-found.rs` for the root fallback.
- `tests/browser/routing.spec.cjs`, `tests/browser/serve.py` (test-only static navigation fallback host).
- `docs/routing.md`, `docs/milestone-4.md`.

## Files modified

- Root `Cargo.toml`, `Cargo.lock`: real crate/example members and host-side syntax/manifest dependencies.
- `crates/rex/Cargo.toml`, `crates/rex/src/lib.rs`: router dependency, facade/prelude exports.
- `crates/rex-macros/src/lib.rs`: actual #[page] component expansion with signature validation.
- `crates/rex-dom/src/browser.rs`: destination preflight for routing before URL mutation.
- `playwright.config.cjs`: separate runtime/routing projects and fresh-built test hosts.
- `README.md`, `docs/architecture.md`, `docs/milestones.md`: current status, routing contract and report links.

Generated artifacts are not source files: Cargo OUT_DIR receives `rex-routes.rs` and `rex-routes.json`; Trunk output remains under ignored dist/.

## Features implemented

- Recursive page.rs discovery with Cargo directory watching for additions/removals on rebuild.
- Zero-prop/context-prop #[page] conventions, generated module imports/render functions/registry, JSON route manifest and custom/built-in not-found rendering.
- Static, dynamic, nested, required catch-all, optional catch-all and grouped routes.
- Per-segment static precedence, terminal catch-all rules, deterministic discovery and conflict diagnostics for equivalent URL shapes. Invalid parameter names/repeated names and symlinks are rejected.
- Strict per-segment UTF-8 percent decoding, preserving encoded delimiters inside parameter values; raw query/hash available in RouteContext.
- Native REX Link component/ordinary-anchor interception with external/protocol/target/download/modifier/prevented/opt-out exceptions and document base-URL handling.
- Weak router handles, push/replace/back/forward/location APIs, queued latest-destination coalescing, popstate registration, disposal and restart.
- Destination render/DOM preflight before URL changes; REX page reconciliation with pathname identity; same-exact-URL no-op.
- Namespaced history metadata, preservation of existing entry object fields, same-document scroll positions, fragment scrolling after DOM updates, and restoring the previous browser scrollRestoration policy on disposal.
- Working multipage Rust/WASM example with eight generated routes and custom 404.

## Executed verification

| Check | Final result |
| --- | --- |
| `cargo test --workspace --offline` | **43 passed, 0 failed**: 37 unit/integration tests and 6 documentation tests |
| `npm run test:browser` with existing Chromium executable | **21 passed, 0 failed**: 12 routing tests and 9 browser-runtime regression tests |
| `cargo check -p multipage --features test-api --target wasm32-unknown-unknown --offline` | Passed |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | Passed |
| `cargo clippy -p multipage --features test-api --target wasm32-unknown-unknown --offline -- -D warnings` | Passed |
| `cargo fmt --all --check` | Passed |
| `cargo run -p multipage --offline` | Printed automatically discovered route patterns |
| Native/WASM `cargo tree -p rex --target ... --offline` | Inspected: build/Serde tooling excluded from browser runtime; browser bindings excluded from native core |

New native tests: five matcher/registry tests, four build/discovery tests and two example integration tests. They cover precedence, dynamic/catch-all params, decoding, conflicting/invalid patterns, discovery additions/removals, deterministic manifests, signature errors, group conflicts and actual generated-code rendering.

The 12 browser routing tests prove:

1. Internal/descendant anchor navigation keeps the original Document/header, emits no new document request and follows browser Back/Forward.
2. Deep-link loads/refreshes, encoded Unicode/space/slash params, query/hash and escaped text rendering.
3. Static-over-dynamic priority, nested params, both catch-all modes, groups and custom 404.
4. push adds an entry, replace does not, same-URL push is a no-op, and router back/forward follow history.
5. Hash scrolling occurs after patching; Back/Forward restores saved coordinates.
6. Thirteen modifier/protocol/origin/target/download/opt-out cases keep native click handling.
7. Already-prevented events do not navigate.
8. A real modified click opens an independent tab.
9. data-rex-reload actually performs full document navigation.
10. Relative anchors honor document.baseURI.
11. Same-tick destination requests coalesce; disposal cancels pending work/removes global interception; remount works.
12. External programmatic destinations are rejected; a simulated History API failure preserves the visible page/URL and subsequent valid navigation recovers.

All milestone-3 browser checks also passed, including 256 real DOM keyed transformations. The native virtual-tree oracle continues covering 4,225 transformations. These are correctness checks, not performance benchmarks.

## Known limitations

- **No persistent nested layouts yet.** The example's header is separately mounted outside the outlet; it is not a framework layout or retained-layout-state test.
- One active document router; no subrouter/base-path configuration. Paths are rooted at the origin.
- No async route data loading, lazy chunks, prefetching, middleware, loading/error boundaries or route metadata system.
- No automatic signals/component-state scheduler. Route views remain immutable render snapshots; existing explicit runtime APIs are still available separately.
- Scroll state is for managed entries during the live document session; full reload/bfcache/foreign-entry restoration is incomplete. No route focus-management policy yet.
- Unexpected DOM failures after history mutation can poison a mount. The visible URL is restored when possible, but an allocated history entry is not transactionally rolled back. Render panics are not caught.
- Strict malformed path decoding produces a routing error, not a dedicated error boundary.
- Trunk/Python provide current preview/test infrastructure. There is no rex dev/build/start CLI or HTTP server; production hosts must supply HTML navigation fallback and correct asset responses. Client fallback rendering does not set HTTP status 404.
- Chromium was tested; Firefox/WebKit and performance/memory profiling remain unverified.

## Next milestone

**Milestone 5 — persistent nested layouts:** discover layout.rs, define stable layout identities/mounted instances, retain shared state across sibling navigation, update only changed route segments, and prove arbitrary-depth preservation/cleanup in browser tests.
