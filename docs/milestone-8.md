# Milestone 8 — Production readiness

Status: the scoped roadmap acceptance is implemented and exercised. A complete multi-page application can be built as a native/browser release, moved to another directory and run without Rust/Cargo/Trunk/Node/the framework checkout/REX CLI at runtime, then hydrate and preserve shared state during SPA navigation. This is a verified deployment foundation, not certification for every platform, browser or production workload.

## Delivered behavior

**Release construction and startup:** Cargo/Trunk builds use locked dependency resolution; a missing application lockfile is generated before compilation. Builds emit `build.json` with schema, application/profile/OS/architecture, sorted file paths, byte counts and SHA-256 digests. CLI startup verifies the complete artifact set and rejects modified, missing, unexpected and symlinked files. Publication retains the previous output until replacement rename succeeds and restores it on rename failure. Recovery after process interruption is documented. Manifests are unsigned and do not establish artifact authenticity.

**Standalone application:** the compiled starter finds assets relative to its executable. Its default bundled entry point starts HTTP SSR directly, with REX_ASSETS, REX_HOST and PORT overrides. Explicit native server/export arguments remain available. CLI production startup accepts `--host` and `--port`; wildcard listeners are probed through loopback for readiness. Development remains local.

**HTTP resource/failure boundaries:** validated server limits bound live connections, asset reads, document/URI sizes, header buffering/deadlines, connection lifetime and shutdown drain time. Files are read through a bounded handle. Existing canonical path/encoding restrictions remain. Public assets support ETag/conditional 304 and revalidation; HTML/errors remain no-store. Responses include nosniff, frame denial and referrer policy. Invalid document statuses, renderer errors, unwind panics and oversized output return generic failures without exposing private diagnostic text in the response; later requests remain healthy.

**Graceful lifecycle:** SIGTERM/Ctrl-C stop accepting connections and drain accepted HTTP/1 work up to a deadline. The server also exposes `serve_with_shutdown` for custom lifecycle integration. Unix CLI shutdown forwards SIGTERM to the child and waits before force-killing a stuck process. Accepted asset responses are tested through shutdown, including full body delivery.

**Operations and evidence:** a runtime-only non-root Dockerfile, systemd service and reverse proxy example are included. A Linux CI workflow covers native/WASM checks and browser/CLI acceptance. Native microbenchmarks and loopback HTTP measurements have runnable harnesses and committed raw results. Detailed installation, deployment, trust/resource boundaries and recovery instructions are in [production contracts](production.md).

## Executed verification

On macOS arm64 / Apple M4, Rust 1.92.0:

- `cargo test --workspace --locked --offline`: **75 passing Rust tests**, including 7 CLI tests and 4 real HTTP production integration tests.
- `npm run test:browser`: **40 passing Chromium tests**, covering runtime reconciliation, routing, retained layouts/state, HTTP SSR/hydration and static export.
- Workspace/all-target Clippy and WASM application Clippy with `-D warnings`: pass; formatting check passes. rex-server also checks for the WASM target without its native server implementation.
- Complete disposable-project CLI acceptance passed twice, including the final wildcard-listener readiness path: new/doctor/routes/check, dev SSR/hydration, source refresh, new route discovery, compiler-failure availability and recovery, optimized build/start, SHA-256 digest validation, same-size asset corruption rejection, lock enforcement, SIGTERM exit, standalone relocation, interactive hydration and retained shared state, failed-build preservation and safe clean.
- Standalone relocation ran with **empty PATH** from a directory without source/Cargo configuration; no development process was used to serve it. Its default native entry point located its copied public directory.
- REX_ASSETS/REX_HOST/PORT also launched the native example without command arguments; SIGTERM shutdown succeeded.
- Real HTTP tests cover asset/URI limits, malformed paths, escaping asset symlinks, oversized headers (431 or OS reset), GET/HEAD/method rejection, ETags, no-store documents, generic panic/error responses followed by a healthy request, connection admission/lifetime, bounded shutdown and an accepted 8 MiB asset finishing during drain.
- Native operation benchmarks and 1/8-client loopback HTTP SSR measurements executed. See [methodology/results](benchmarks.md), [native JSON](benchmarks/milestone-8-native.json) and [HTTP JSON](benchmarks/milestone-8-http.json).

The header test accounts for OS connection reset when unread oversized request data is rejected. Test fixture directories use an atomic per-process counter so parallel cases cannot collide on coarse clock timestamps. Neither case is hidden by retries. CI configuration and Linux deployment recipes are supplied; a remote CI run, Docker execution and systemd/Caddy deployment were not performed here.

## Measurement snapshot

Native median per operation: unchanged 100-row keyed diff 12.48 µs; one-position rotation 55.13 µs; reversal 40.22 µs; plain HTML serialization 4.81 µs; hydration HTML serialization 5.61 µs; dynamic lookup among 100 routes 0.70 µs.

Loopback HTTP SSR, 500 measured requests per case: one client median 0.114 ms/p95 0.131 ms; eight clients median 0.479 ms/p95 0.797 ms. Short local throughput observations include client warmup and are not real deployment capacity claims. Browser timings, memory profiling and sustained production saturation remain unmeasured.

## Main files

- `crates/rex-server/src/native.rs`: resource options, bounded HTTP handling, cache validators, signal/custom shutdown and draining.
- `crates/rex-server/tests/production.rs`: socket-level limits, error isolation, caching, admission, shutdown and transfer tests.
- `crates/rex-cli/src/main.rs`, `Cargo.toml`, `Cargo.lock`: bundle hashing/verification, recoverable publication, host configuration, child lifecycle and CLI tests; SHA-256 uses sha2.
- `examples/multipage/src/main.rs`, `src/server.rs`: relocated/default entry point and environment configuration, embedded by CLI scaffolding.
- `crates/rex/benches/production.rs`, `tests/production/http_benchmark.py`: native and HTTP benchmark harnesses.
- `tests/cli/acceptance.py`, `standalone.cjs`: complete disposable-project/deployment verification, using the existing live/production/lifecycle fixtures.
- `.github/workflows/ci.yml`, `deploy/Dockerfile`, `deploy/rex.service`, `deploy/Caddyfile`: CI and deployment examples.
- README and architecture/CLI/SSR/milestone documentation, `docs/production.md`, `docs/benchmarks.md`, raw benchmark JSON and this report.

## Remaining boundaries

Only the tested macOS/Chromium environment is executed evidence. Linux CI, container runtime compatibility, Windows, Firefox/WebKit, namespace/parser edge cases and real public deployments need further validation. Use a compatible OS/architecture/native loader and immutable trusted release files. REX does not implement TLS, HTTP/2, compression, ranges, streaming, a database/auth/data API layer, or state-preserving HMR. The template still uses local framework source dependencies at build time; published crate distribution remains pending.

Synchronous render functions can block/allocate before output limits run; the server is not a CPU/memory sandbox. Arbitrary application abort/OOM/SIGKILL cannot drain. Direct native startup does not authenticate or reverify an unsigned bundle. Production scale, application security, proxy/CSP policy and capacity limits must be evaluated for the actual application. All eight roadmap milestones now have scoped implementations and acceptance evidence, while these later capabilities remain explicit.
