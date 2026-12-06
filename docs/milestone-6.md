# Milestone 6 — native HTTP SSR, state transfer and hydration

**Acceptance: passed.** A native Rust HTTP process resolves REX routes/layouts and returns readable initial HTML. The WASM runtime adopts compatible server nodes, restores explicit state/identity, binds events, and continues with the existing SPA router. Static export is a separately executed mode.

## Files created

- `crates/rex-server/Cargo.toml`, `crates/rex-server/src/lib.rs`, `crates/rex-server/src/native.rs`: actual native HTTP/1 service, public assets, response statuses/headers, safe document/state embedding and static generation.
- `examples/multipage/src/server.rs`: request-local application renderer and example --serve/--ssg entry modes.
- `tests/browser/ssr.spec.cjs`, `tests/browser/ssg.spec.cjs`, `tests/browser/ssg_server.py`.
- `docs/ssr-hydration.md`, `docs/milestone-6.md`.

## Files modified

- Root `Cargo.toml`, `Cargo.lock`: real native server crate and low-level Tokio/Hyper/Tower/HTTP dependencies.
- `crates/rex-render/src/lib.rs`: marked hydration HTML, shared initial form-attribute rules, textarea/RCDATA handling and unit tests.
- `crates/rex-dom/Cargo.toml`, `crates/rex-dom/src/lib.rs`, `crates/rex-dom/src/browser.rs`: actual DOM adoption, form-edit preservation, mismatch diagnostics/recovery, text-range mapping and host ownership guard.
- `crates/rex-router/Cargo.toml`, `crates/rex-router/src/lib.rs`, `crates/rex-router/src/layout.rs`, `crates/rex-router/src/browser.rs`: explicit serializable slots, validated state/identity snapshots, request seeding and retained BrowserRouter hydration startup.
- `crates/rex/src/lib.rs`: hydratable-render facade export.
- Multipage `Cargo.toml`, `src/main.rs`, `src/browser.rs`, `src/checks.rs`, `style.css`, and its five layout.rs files: target-gated server startup, automatic CSR/hydration selection, opt-in counter state, state/message example and acceptance exports.
- `playwright.config.cjs`: native SSR and generated-static-site test hosts/projects alongside all prior regression suites.
- `README.md`, `docs/architecture.md`, `docs/layouts.md`, `docs/browser-runtime.md`, `docs/routing.md`, `docs/milestones.md`: current APIs/status, historical links and next boundary.

No UI framework/wrapper was introduced. Browser compilation/bootstrap still uses external Trunk infrastructure; native request/render behavior and DOM hydration are REX implementations.

## Features implemented

- Tokio HTTP listener, Hyper HTTP/1 request handling and Tower concurrency limiting, with local task ownership suitable for Rust component values that are not Send.
- Request-local route/layout rendering; real 200/404/405, GET/HEAD, generic render-error 500, asset MIME types, no-store/nosniff headers and canonical public-path checks.
- Explicit `LayoutContext::serializable_state`, typed restoration, snapshot version/route/layout/parameter/generation checks and rejection of unused or non-serializable seeded slots.
- Preservation of generation ids and scope revisions/render diagnostics across native/browser startup. Ordinary resource/state slots are excluded from transfer.
- Raw-text-safe application/json embedding; no eval or executable state serialization.
- Marked component/fragment and empty/adjacent text protocol, proper textarea initial content, and callback-free HTML.
- Adoption of real existing elements/text/ranges with one-time event binding. Compatible nodes retain identity/focus; early dirty form edits survive. Subsequent VDOM updates and listener cleanup use the existing engine.
- HydrationReport for reuse, repairs, local replacements and explicit root recovery. Invalid state preserves SSR content and reports startup failure; corrupt DOM with valid state can recover.
- Post-hydration scoped state updates and SPA/layout persistence on the same browser document.
- Static export of supplied concrete URLs plus public assets. The example enumerates static patterns; an independent static host serves the generated files.

## Verification executed

| Check | Final result |
| --- | --- |
| `cargo test --workspace --offline` | **64 passed, 0 failed**: 56 unit/integration, 8 documentation tests |
| `npm run test:browser` using existing Chromium | **40 passed, 0 failed**: 8 HTTP/SSR/hydration, 2 static-export, 30 prior runtime/routing/layout regression tests |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | Passed |
| `cargo clippy -p multipage --features test-api --target wasm32-unknown-unknown --offline -- -D warnings` | Passed |
| `cargo check -p multipage --features test-api --target wasm32-unknown-unknown --offline` | Passed |
| `cargo check -p rex-server --target wasm32-unknown-unknown --offline` | Passed with no native server implementation/dependencies compiled |
| `cargo fmt --all --check` | Passed |
| WASM normal dependency graph for `rex` | Inspected: no rex-server, Hyper, Tower or Tokio runtime dependencies |

New Rust checks cover empty/adjacent text markers, textarea value/newline rules, opt-in state/identity round-trip, private resource exclusion, invalid version/route/chain/slot/type rejection (including attempted transfer into a plain private slot), safe JSON round-trip, public paths/MIME, template validation and actual static file/asset generation without overwriting an existing output.

Browser acceptance proves:

1. With JavaScript disabled, native HTTP still returns visible route/layout content and a nondefault count. Dynamic route parameters are rendered natively.
2. WASM is deliberately blocked while server nodes and focus/input edits are captured. On release, original Document/root/header/sidebar/page/input/text references remain identical; replacement count is zero; state 7 increments to 8; navigation retains that state without replacing the document.
3. Independent requests do not reuse another request's state. Malicious `</script>`/markup text round-trips as text without executing code.
4. A deliberately wrong heading tag replaces only that subtree; root/sidebar references and subsequent shared-state updates remain intact.
5. A broken root boundary explicitly reports root recovery while restoring valid transferred state and working events.
6. Invalid state schema/value types reject hydration without replacing the existing server content.
7. HTTP status codes, HEAD body behavior, actual WASM/JS MIME types, missing assets and encoded traversal rejection are exercised against the Rust server.
8. Low-level browser checks exercise adjacent/empty text updates, dirty input/checkbox/textarea values, default restoration, double-owner rejection and listener disposal after adoption.
9. Exported HTML is readable on a plain static host with no SSR request renderer; generated documents hydrate and then navigate with retained layout state.

The 4,225 virtual-tree and 256 real-DOM keyed correctness oracles remain passing regressions. Chromium was executed; no performance benchmark or cross-browser certification is claimed.

## Limitations

- Full shared-tree traversal during hydration; no selective islands, lazy/partial hydration, streaming or Suspense.
- Missing/corrupt boundaries can require full owned-host recovery, explicitly reported. Structural repair is not an optimal arbitrary-DOM alignment algorithm.
- State transfer is opt-in public JSON data and requires compatible application/server/browser builds. There is no atomic deployment fingerprint/version negotiation yet; general serializers/data types must be portable to wasm32.
- The decoder currently caps transferred layout chains at 128. Query/path matching of state is strict; arbitrary static-host URL/query rewrites are not certified.
- Dirty early form edits are preserved, but pre-hydration events are not replayed into application state.
- Invalid payloads keep readable server content and report failure; they do not invent interactive default state. General browser application error boundaries are still pending.
- Native HTTP/1 foundation only: no TLS/HTTP2, streaming, API bodies, graceful draining controls, production caching/compression, auth/server-functions/data-loader system or deployment adapters.
- Static output must be new and may remain partially written on export error. Dynamic routes need concrete supplied URLs. This is not the finished production build/CLI pipeline.
- General signals/effects/memos, HMR, server-only application-code analysis and production hardening remain future work.

## Next milestone

**Milestone 7 — developer tooling:** project generation, REX CLI commands, native/WASM build orchestration, route regeneration, source watching, automatic rebuild/browser refresh and diagnostics. Current example flags and Trunk are explicit development infrastructure, not that completed milestone.
