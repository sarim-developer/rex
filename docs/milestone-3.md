# Milestone 3 — browser runtime

**Acceptance: passed.** REX components compile to WASM, mount into a real browser, handle events, and update through REX's own patch engine. Text/element identity and unrelated DOM survive local updates. Keyed component/fragment ranges retain their surviving native nodes when moved.

## Files created

- `crates/rex-dom/Cargo.toml`, `crates/rex-dom/src/lib.rs`, `crates/rex-dom/src/browser.rs`.
- `crates/rex-client/Cargo.toml`, `crates/rex-client/src/lib.rs`, `crates/rex-client/src/browser.rs`.
- `crates/rex-vdom/src/event.rs`.
- `examples/counter/Cargo.toml`, `examples/counter/Trunk.toml`, `examples/counter/index.html`, `examples/counter/style.css`, `examples/counter/src/main.rs`, `examples/counter/src/browser.rs`, `examples/counter/src/checks.rs`.
- `package.json`, `package-lock.json`, `playwright.config.cjs`, `tests/browser/runtime.spec.cjs` for test tooling.
- `docs/browser-runtime.md`, `docs/milestone-3.md`.

## Files modified

- Root `Cargo.toml`, `Cargo.lock`, `.gitignore`: members, bindings, target/test dependencies, generated-output exclusions.
- `crates/rex-vdom/src/lib.rs`, `crates/rex-vdom/src/diff.rs`, `crates/rex-vdom/tests/reconciliation.rs`: callbacks/payloads, handler patches, property-authority semantics and tests.
- `crates/rex-macros/src/lib.rs`: event expansion and diagnostics.
- `crates/rex/Cargo.toml`, `crates/rex/src/lib.rs`, `crates/rex/tests/components.rs`: target-gated exports, event prelude, documentation and tests.
- `README.md`, `docs/architecture.md`, `docs/milestones.md`: current capability and ownership boundaries, historical report link.

## Implemented

- Real DOM element/text creation and initial mounting into an empty host.
- Mounted structure with stable comment-delimited component/fragment ranges, including empty fragments.
- Every VDOM patch variant: text, attributes, properties, handler changes, insertion, removal, root/subtree replacement, keyed moves and nested updates.
- One native listener per element/event with replaceable Rust callback slots; cleanup on removal/replacement/unmount; no forgotten closures.
- Click/input/change/submit/keyboard/focus/blur/mouse/pointer/custom event registration. Payloads include form values/checked state, key, button/modifiers. Cancellation/propagation controls reach the browser event.
- Explicit local subtree updates with stable sibling-key validation, avoiding sibling reevaluation in the example.
- Retained application owner, weak handles, microtask commits, same-path coalescing, overlap rejection, error reporting and cancellation after disposal.
- Form-property reset from destination virtual attributes/text, including reflected boolean properties.
- Interactive Rust counter, keyed multi-node rows, property/event controls, unmount/remount controls.

## Verification executed

| Check | Final result |
| --- | --- |
| `cargo test --workspace --offline` | **32 passed, 0 failed**: 26 unit/integration and 6 documentation tests |
| `npm run test:browser` using existing Chromium | **9 passed, 0 failed** |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | Passed |
| `cargo clippy -p counter --target wasm32-unknown-unknown --features test-api --offline -- -D warnings` | Passed |
| `cargo check -p counter --features test-api --target wasm32-unknown-unknown --offline` | Passed |
| `cargo fmt --all --check` | Passed |
| Native/WASM `cargo tree -p rex --target ... --offline` | Inspected: no browser bindings in native, no frontend framework or native HTTP/server dependency in WASM |

Browser tests cover:

1. Counter text-node identity, shell/sibling preservation, input value/focus and no child-list mutations during local counter updates.
2. Keyed component/fragment movement preserving inputs, trailing nodes and typed uncontrolled values; retained removed nodes cannot fire old handlers.
3. Callback changes reuse native registration; explicit removal/re-addition fires once.
4. Input payloads update local text; removed properties restore native defaults.
5. Unmount removes listeners; detached old controls cannot revive the app; remount starts fresh.
6. Empty keyed lists support rotation/insertion without panic.
7. Rust checks exercise **256 real DOM transformations** across ordered subsets/permutations of three keys. Nested component/fragment/empty ranges and actual node identity are checked. Additional checks cover no-op patches, text/attrs/properties, root kind changes, invalid-tree rejection, nonempty-host preservation, retained detached listeners and capture disposal.
8. Same-path coalescing, disjoint updates, overlap rejection, invalid-update reporting/recovery, queued-work cancellation and self-unmount inside the owner's active callback.
9. Real keyboard/pointer/change/focus/blur/submit event objects, preventDefault and stopPropagation.

The existing independent virtual-tree oracle still covers 4,225 transformations. No benchmark result is claimed.

A reflected `disabled` reset bug was caught by browser tests, corrected, and covered by the passing suite. The test harness now requires a successful fresh build before starting its server, preventing an old bundle from masking compilation failure.

Browser acceptance exports are behind `test-api`; normal builds exclude them. JavaScript is test automation/WASM glue. Trunk/Python are external build/preview/test infrastructure, not the planned REX CLI or server.

## Limitations

- No automatic signals/effects/memo/context, hooks or component-instance scheduler. Updates use caller-owned state and explicit logical paths.
- Paths require stable caller-owned structure. Overlapping pending paths are rejected; no keyed component-address registry exists yet.
- HTML DOM only; no SVG/MathML namespaces, raw-text elements, arbitrary properties, portals or Shadow DOM. Property support is documented in browser-runtime.md.
- Direct listeners; no delegation, capture/passive/once options, raw targets, coordinates or custom-event detail API.
- External mutation of REX-owned DOM is unsupported. Unexpected patch errors poison a mount; partial browser failures have no rollback.
- No SSR/hydration, route discovery/SPA navigation, routing layouts, REX CLI, HMR or production packaging.
- Chromium was tested. Firefox/WebKit, heap/leak profiling and performance benchmarking remain unverified.

## Next milestone

Milestone 4: automatic file-based discovery, conflict validation, static/dynamic matching, generated route registry, eligible internal-link interception, History API navigation and Back/Forward browser tests. Persistent nested layout routing follows in milestone 5.
