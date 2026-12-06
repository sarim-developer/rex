# REX implementation report — milestones 1 and 2

This delivery follows the specification's first task: replace the previous starter with the foundation, prove the component tree and macro, then implement the DOM-independent diff engine. The complete eight-milestone framework is not being presented as finished.

## Repository inspection and correction

The directory contained a single-package Yew/yew-router starter created earlier in this chat, not an existing REX framework. There was no Git repository and no applicable AGENTS.md in the project or its ancestors. The old development server was stopped. The previous source, browser tests, Node dependencies, Trunk configuration, and generated browser bundle were moved to `.archive/yew-starter/`. Previous Cargo/README files were copied there for recovery. The archive is ignored and excluded from the active workspace; recovery should copy it out to a separate directory.

Modified root files: `Cargo.toml`, `Cargo.lock`, `.gitignore`, `README.md`. The active Cargo lockfile now contains REX workspace packages and macro syntax dependencies only. `cargo tree --workspace --offline` was executed and contains no Yew or other frontend framework.

## Milestone 1 — workspace and component foundation

**Acceptance: passed.** Rust application code constructs a REX component tree and renders the expected hello-world HTML using REX implementations.

Created files:

- `rust-toolchain.toml`, `rustfmt.toml`.
- `crates/rex/Cargo.toml`, `crates/rex/src/lib.rs`, `crates/rex/tests/components.rs`.
- `crates/rex-core/Cargo.toml`, `crates/rex-core/src/lib.rs`.
- `crates/rex-vdom/Cargo.toml`, `crates/rex-vdom/src/lib.rs`.
- `crates/rex-macros/Cargo.toml`, `crates/rex-macros/src/lib.rs`.
- `crates/rex-render/Cargo.toml`, `crates/rex-render/src/lib.rs`.
- `examples/hello-world/Cargo.toml`, `examples/hello-world/src/main.rs`.
- `docs/architecture.md`, `docs/milestones.md`.

Implemented: clear dependency boundaries; owned element/text/component/fragment nodes; typed component props; `#[component]`; strict HTML-like `view!`; nested components; conditional and collected list expressions; optional children; keys; boolean/optional attributes; DOM-property values; deterministic escaped HTML serialization.

Tests executed: hello-world acceptance (1), component/macro integration (5), parser/signature diagnostics (2), HTML serialization (4), documentation/compile-fail tests (6). **18 passed, 0 failed.** Compile-fail tests verify missing/unknown/wrongly typed properties, malformed closing tags, and rejection of unsupported events.

Additional checks executed: `cargo run -p hello-world --offline` printed the expected HTML. `cargo check -p rex --target wasm32-unknown-unknown --offline` passed; this establishes compile compatibility, not a working browser runtime.

Known limitations: components are stateless snapshots; no lifecycle scheduler, callbacks, signals, route discovery, or browser renderer exists yet. Macro generics, borrowed-prop lifetimes, dependency renaming, SVG namespaces, and attribute spreading are unsupported. Iterators must be collected. The HTML renderer supports a documented subset of form properties and rejects raw-text tags. This is an HTML serializer, not an HTTP SSR server or hydration system.

Next milestone: DOM-independent diffing, implemented below after the foundation acceptance tests passed.

## Milestone 2 — Virtual DOM reconciliation

**Acceptance: passed for the documented DOM-independent patch contract.** Patches transform reference virtual trees into their destination snapshots, with no-op trees producing no patches. Real DOM mutations have not yet been implemented or claimed.

Created files: `crates/rex-vdom/src/diff.rs`, `crates/rex-vdom/tests/reconciliation.rs`.

Modified files within this milestone: `crates/rex-vdom/src/lib.rs` to expose the patch API; the architecture, README, and this report to document reconciliation semantics.

Implemented: SetText, SetAttribute, RemoveAttribute, UpdateProperty, InsertNode, RemoveNode, ReplaceNode, MoveNode; same-type component snapshot reconciliation; fragment traversal; positional children; unique-keyed children; removal before movement; LIS-based selection of stationary nodes; strict duplicate/mixed-key validation before returning patches; sequential path/index semantics.

Tests executed: **10 passed, 0 failed** covering construction, no-op/text patches, attribute/property changes, insertion/removal, tag/key/type replacement, minimum-move rotations, validation, keyed/unkeyed transitions, nested keyed lists/components after ancestor moves, and exhaustive keyed permutations/subsets.

The exhaustive test covers 65 ordered subsets of four keys against all 65 destinations (**4,225 transformations**). It interprets each patch stream independently and compares move counts against a separate longest-common-subsequence oracle. It checks that reusable keyed elements are not replaced.

Known limitations: logical paths require a future mounted DOM node/range mapping. Move count is minimized for retained unique keys, not arbitrary global edit distance. Index-based Vec simulation is currently O(n²) despite O(n log n) LIS selection. There are no performance benchmarks or real-browser identity results yet.

Next milestone: `rex-dom` / WASM runtime with real mounting, patch application, event registration and disposal, followed by browser acceptance tests. Routing and persistent layouts follow after that runtime is working.

## Final verification

- `cargo test --workspace --offline`: **28 tests passed, 0 failed** (22 unit/integration tests, 6 documentation tests).
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: passed after correcting an owned-string-comparison lint.
- `cargo fmt --all --check`: passed.
- `cargo run -p hello-world --offline`: passed with the exact expected HTML.
- `cargo check -p rex --target wasm32-unknown-unknown --offline`: passed.
- `cargo tree --workspace --offline`: inspected; no frontend framework or browser/server runtime dependencies.

No browser tests were run for this implementation: no browser runtime exists yet. Old starter browser-test results are not evidence for REX.

## Subsequent delivery

[Milestone 3 — browser runtime](milestone-3.md) has now been implemented and verified. The limitations above describe the historical milestone-1/2 boundary; the linked report and current README supersede them for current runtime capabilities.

[Milestone 4 — file-based routing and SPA navigation](milestone-4.md) is now implemented; see its acceptance report for current capabilities.

[Milestone 5 — persistent layouts and shared state](milestone-5.md) now supersedes the earlier layout limitations.

[Milestone 6 — native HTTP SSR, hydration and static export](milestone-6.md) now has executed acceptance results.

## Milestone 7 — CLI and developer tooling

Implemented `rex new`, `dev`, `build`, `start`, `routes`, `check`, `clean`, and `doctor`. Embedded scaffolding, project-local content watching, staged native/WASM builds, readiness-gated full browser refresh, production output manifests, public assets, child process cleanup and exclusive output locking are available. Cargo and Trunk remain build infrastructure. See [CLI contracts](cli.md) and [acceptance report](milestone-7.md). Next: milestone 8, production hardening.

## Milestone 8 — Production readiness

Implemented deployable native/browser bundles, SHA-256 integrity verification, recoverable release publication, bounded HTTP handling, cache validators, generic renderer failure responses and graceful SIGTERM/interrupt draining. Full acceptance includes a relocated server with an empty PATH, hydration and retained SPA state. CI configuration, deployment recipes and reproducible native/HTTP benchmarks are included. See [acceptance report](milestone-8.md), [production contracts](production.md) and [benchmark results](benchmarks.md). All eight roadmap milestones now have implemented, scoped acceptance; wider browser/platform certification and remaining framework APIs are documented separately.
