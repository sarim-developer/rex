# Reactive state, failure handling and distribution completion

The three requested areas now have implementations and executable acceptance. This extends the eight-milestone foundation; it does not rename pending platform certification, streaming or registry upload as completed work.

## Reactive state

`rex-reactive` implements owned signals, dependency tracking, dynamic subscriptions, equality-aware memos, queued effects/cleanup, untracked reads and bounded feedback. ViewContext supplies independently scheduled keyed components. LayoutContext::reactive retains these trees inside native SSR/hydration and browser route lifetimes; ReactiveApp supplies a standalone browser adapter. Browser effects run after DOM commits. Removed owners survive rejected candidates until successful commit, then dispose; key restoration before commit reuses their state. Signals shared between runtime instances notify both without ID collisions.

Mutating a view/memo computation returns a typed error. Effect/borrow/disposal/cycle diagnostics are exposed; fallible effect callbacks can report errors while preserving healthy UI. Effects register by stable key and track signal reads; capture signal handles rather than stale render-time scalar snapshots. Explicit serializable application/layout state supplies nondefault SSR initializers; arbitrary signal values are not automatically transferred to clients.

## Failure handling

Typed Result errors reach the nearest view boundary. Generic defaults and custom fallback/retry APIs preserve unaffected component state. Resource Idle/Pending/Ready/Error state supplies loading and retry; keyed generations, cancellation and disposed owners reject stale async completions. The example has navigation failure UI with a working retry, and hydration startup failure preserves SSR with reload recovery. Native HTTP errors keep generic real statuses and existing resource/path boundaries.

Rust aborting WASM panics/traps and arbitrary underlying transport cancellation are explicit execution limits. Recoverable browser failures use Result, not a claim that catch_unwind can recover an abort. An error fallback must itself be infallible. Resource cancellation suppresses completion and may be combined with transport-specific cancellation.

## Distribution

The CLI binary embeds versioned SDK/starter snapshots. Generated applications use relative vendor/rex dependencies and a correctly separated SDK workspace; no build-machine/original-checkout dependency remains. Its build script only needs packaged assets. `scripts/release.py` creates native CLI and complete source archives, version/platform metadata and SHA256SUMS. Source and binary installation are tested from extracted locations; project generation works with empty PATH. Registry/hosted release upload has not been performed. The artifacts are locally generated, unsigned distributions.

## Validation

Executed workspace acceptance: **85 Rust tests and 47 Chromium tests pass**. Formatting, native/WASM Clippy and SDK freshness checks pass. Complete CLI acceptance exercises the bundled SDK; binary/source archive acceptance additionally verifies independent installation. Acceptance sources:

- `crates/rex-reactive/tests/runtime.rs`: ten tests covering dynamic dependencies, batching, memo equality/props, cleanup, disposal, cycles, effect phases/errors, shared runtimes, resources, nearest-boundary retry and commit-timed ownership.
- `tests/browser/reactive.spec.cjs`: SSR/hydration, retained DOM/input/sibling renders, post-commit effects, isolated error retry, resource loading/error/latest-result handling, branch cleanup and navigation retry.
- Additional SSR/runtime checks verify bootstrap reload recovery and standalone ReactiveApp effect/queued-task disposal. Existing 40 browser cases remain enabled.
- `tests/cli/acceptance.py`: complete app workflow against the embedded SDK, dev rebuild/recovery, release integrity, relocation and runtime hydration/state.
- `tests/cli/distribution.py`: archive checksums, extracted CLI generation with empty PATH, generated SDK native/WASM compilation, all framework dependency paths under vendor/rex, and compilation from the extracted complete source archive.
- SDK snapshot freshness, formatting, native/WASM Clippy and workspace tests are CI gates. Release/archive acceptance is also in CI configuration.

See [reactivity](reactivity.md), [failure handling](failure-handling.md), [distribution](distribution.md) and [production](production.md) for usage and exact contracts. Executed evidence in this session is macOS arm64/Chromium; the configured Linux CI job is not a remote-run certification.
