# Milestone 5 — persistent nested layouts and shared state

**Acceptance: passed.** REX automatically discovers layout.rs files, retains shared mounted layout scopes across navigation, reconciles only the changing outlet, and preserves layout state/DOM/handlers. Layout/page readers refresh when shared state changes. Exited scopes release resources and reject stale mutations.

## Files created

- `crates/rex-router/src/layout.rs`: layout contexts/state, weak dependency capture, persistent sessions, cached outlet templates, transactional preparation/commit, lifecycle guards and native tests.
- `examples/multipage/src/app/layout.rs`.
- `examples/multipage/src/app/dashboard/layout.rs`.
- `examples/multipage/src/app/dashboard/users/layout.rs`.
- `examples/multipage/src/app/dashboard/users/[id]/layout.rs`.
- `examples/multipage/src/app/(marketing)/layout.rs`.
- New page files: `dashboard/page.rs`, `dashboard/settings/page.rs`, `dashboard/users/page.rs`, `dashboard/users/[id]/activity/page.rs` under the same app directory.
- `tests/browser/layouts.spec.cjs`.
- `docs/layouts.md`, `docs/milestone-5.md`.

## Files modified

- `crates/rex-build/src/lib.rs`: discover/validate layouts, generate source-based layout definitions and ancestor chains, root fallback chain, manifest layout ids and tests.
- `crates/rex-macros/src/lib.rs`: actual #[layout] typed component expansion/signature diagnostics.
- `crates/rex-router/src/lib.rs`: layout-aware registry planning, context access, stateless native rendering and layout exports.
- `crates/rex-router/src/browser.rs`: retained session ownership, commit only after successful DOM application, queued scope invalidations.
- `crates/rex/src/lib.rs`: facade/prelude exports and tested layout API documentation.
- `crates/rex-core/src/lib.rs`: component-contract documentation updated for router-owned scopes.
- Multipage `src/browser.rs`, `src/main.rs`, `src/checks.rs`, `index.html`, `style.css`, root `src/app/page.rs` and `dashboard/users/[id]/page.rs`: real layout-hosted header, state/read/cleanup diagnostics, example routes and test exports. The previous separately mounted header has been removed.
- `tests/browser/routing.spec.cjs`: disposal check now operates after the actual root layout unmounts.
- `playwright.config.cjs`: include layout browser tests and retain traces on failure. `tests/browser/serve.py`: increase the test host connection backlog for simultaneous fresh browser contexts.
- `README.md`, `docs/architecture.md`, `docs/routing.md`, `docs/milestones.md`: current contracts/status and historical report links.

No new dependency or empty subsystem crate was introduced. Existing REX component/VDOM/DOM implementations remain the rendering engine. Generated route Rust/JSON and browser bundles stay in ignored build output.

## Implemented behavior

- Physical root-to-leaf layout ancestry, including route groups and dynamic directories, is generated automatically. Static layouts take children; stateful layouts additionally take LayoutContext.
- A scope identity contains source id and decoded dynamic prefix parameters. Only the longest shared prefix of the active/destination chains is retained.
- Shared templates and component instances are reused without calling their render functions solely for sibling navigation. Each template contains one validated stable outlet.
- Pages stay keyed by pathname. Nested shared DOM, uncontrolled inputs, focus, event registrations and typed named state survive transitions within the same branch.
- Typed state initializers, tracked get(), update()/set(), ancestor/page access, weak ownership, keyed once-only cleanup, disposed-handle checks and mutation-during-render errors are implemented.
- Scope revisions refresh the changed layout and consuming layout/page snapshots. Non-readers keep their render snapshots. This is scope-level tracking, not a general fine-grained signal engine.
- Dynamic-parameter changes replace only the affected layout suffix. Returning to an exited branch creates new state; no hidden keep-alive cache exists.
- Transition candidates do not dispose the active branch before history/DOM success. Rejected candidates clean up independently.
- Cleanup runs descendants before ancestors on branch exit, full session drop, abandoned completed candidates and early preparation failures. Event removal still happens through mounted DOM ownership before committed branch scopes are disposed.
- Root fallback routing keeps the root layout; route groups have their own retained physical scope identities.

## Verification executed

| Check | Final result |
| --- | --- |
| `cargo test --workspace --offline` | **56 passed, 0 failed**: 48 unit/integration tests, 8 documentation tests |
| `npm run test:browser` with existing Chromium | **30 passed, 0 failed**: 9 layout tests, 12 routing regressions, 9 DOM/runtime regressions |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | Passed |
| `cargo clippy -p multipage --features test-api --target wasm32-unknown-unknown --offline -- -D warnings` | Passed |
| `cargo check -p multipage --features test-api --target wasm32-unknown-unknown --offline` | Passed |
| `cargo fmt --all --check` | Passed |

New native checks cover discovery chains/groups/signatures/manifest entries, stable instances and render counts, dynamic suffix replacement, state persistence/fresh reentry, active/candidate cleanup ordering, stale/type-mismatched state, reader dependencies, root fallback, invalid/moving outlets, mutation during render, and eight-deep nesting. Rustdoc compiles the new API example and verifies a missing-children signature fails.

The nine Chromium layout tests prove:

1. Root/dashboard scopes and actual DOM survive sibling navigation. Input values/focus remain, page-local input resets, shared layout render counts stay unchanged, and the sidebar has zero DOM mutations from the transition.
2. Four levels retain identity on parent/child navigation; leaving users disposes only users/user. Retained detached controls and saved stale state cannot mutate a disposed instance.
3. Changing user id replaces only the dynamic scope; higher scope state remains. Back creates a fresh scope for an exited id.
4. A page can mutate shared layout state; both sidebar and reading page update without resetting unrelated local DOM. Ancestor shared reads also update their consumers.
5. Non-reading pages and nested layouts do not execute their render functions on unrelated scope changes.
6. Group exit/reset and root fallback preserve root state.
7. Query/hash changes and equivalent decoded prefix params retain layout identity; page identity follows pathname.
8. Simulated History API failure does not dispose the active branch and cleans new candidates; valid navigation then preserves shared state.
9. Router disposal cleans the whole tree once, releases saved state owners and supports a fresh remount.

A final parallel run exposed one startup WASM fetch failure. The test host backlog was increased and failure tracing enabled; the full rerun passed without test retries. No runtime test is marked complete from that failing run.

The prior correctness oracles still cover 4,225 virtual-tree and 256 real DOM keyed transformations. No performance/memory benchmark or Firefox/WebKit certification is claimed.

## Limitations

- Exactly one children outlet is required. Its logical location and ancestor kinds/tags/keys must remain stable while a layout is active. Reparenting/changing that ancestry reports an error instead of remounting descendants.
- State tracking is at layout-scope and layout/page-render granularity. Arbitrary child components, per-slot fine-grained scheduling, signals/effects/memos and equal-value suppression are not implemented.
- Exited layout state is disposed, including on navigation followed by Back. Reload persistence and SSR state transfer are not implemented.
- Cleanup callbacks are synchronous once-only functions, not a complete effect/resource API; they must not panic or reenter borrowed router operations.
- Runtime instance ids are diagnostic generation ids, not stable hydration markers. One-shot native registry rendering has temporary scopes; retain LayoutSession for persistent native ownership.
- No nested not-found/loading/error boundaries, async route data/layouts, SSR hydration, REX CLI or production packaging yet. The root not-found policy is explicitly documented.
- Existing unexpected-DOM-corruption poison policy and one-router-per-document limitation remain.

## Next milestone

**Milestone 6 — server rendering and hydration:** native HTTP request handling, route/layout HTML, safe initial-state transfer, consistent server/browser identity, hydration validation/recovery and browser acceptance that existing server DOM becomes interactive without unnecessary replacement. The current native HTML serializer is a foundation, not that completed milestone.
