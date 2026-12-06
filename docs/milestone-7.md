# Milestone 7 — REX CLI and developer tooling

Status: implemented and exercised on macOS arm64. A developer can generate an independent application, validate discovered routes, run HTTP SSR with WASM hydration in development, edit/add routes with automatic rebuilding and browser refresh, then build/run optimized production artifacts through the CLI.

## Delivered

`rex-cli` is a native Rust binary named `rex`, with `new`, `dev`, `build`, `start`, `routes`, `check`, `clean`, `doctor`, help and version commands. No placeholder commands remain.

- Embedded project templates generate the complete multipage routing/layout starter. Existing directories are never overwritten. Generated Cargo workspaces use explicit local framework path dependencies.
- Route listing uses rex-build, the same implementation as application build.rs. Structure validation checks the native entry point, HTML mount and route signatures/conflicts; check also compiles native and WASM targets. Doctor reports compiler/bundler tools, WASM target and application structure when present.
- Development watches project file paths/content, including additions/deletions and same-length edits. Cargo incremental builds are reused. Build output is staged per generation; compiler failure retains the last working server/assets.
- Successful development builds restart the native child, verify listener readiness, then publish a loopback revision for automatic full-document refresh. Ctrl-C stops the child. Readiness prevents refresh from racing server startup.
- Production builds optimize native/WASM targets and emit a native executable, hashed browser assets, routes JSON and sorted public asset path/size metadata. Optional public assets copy recursively, rejecting symlinks and generated-file collisions. Trunk's internal lock file is excluded from delivered assets. Production documents contain no development refresh script.
- Output ownership markers protect unmanaged directories. Symlink outputs are rejected for mutation. Exclusive project locks reject competing dev/build/start/clean commands. Clean removes generated REX output while retaining Cargo caches.

## Verification performed

- `cargo test --workspace --offline`: **68 passing Rust tests**, including four CLI ownership, symlink, watcher and output-lock tests.
- `npm run test:browser`: **40 passing Chromium tests**, retaining the complete prior runtime/routing/layout/SSR/static-export acceptance.
- Native workspace Clippy/all targets and WASM application Clippy with `-D warnings`: pass. `cargo fmt --all --check`: pass.
- `cargo install --path crates/rex-cli --root /tmp/rex-m7-install --offline --locked`: installed executable successfully. A CLI-generated independent project passed doctor, routes and native/WASM check.
- `tests/cli/live.cjs`: generated HTTP SSR and hydration, interactive counter, automatic source-edit refresh, new route discovery, failed-build availability and successful recovery passed. Repeated against readiness-gated orchestration.
- `tests/cli/production.cjs`: optimized production HTTP SSR, readable HTML without JavaScript, zero-replacement hydration, interactive updates, navigation preserving the document, hashed JS/WASM, nested public asset delivery and absence of refresh injection passed.
- `tests/cli/lifecycle.py`: invalid production source failed without replacing the prior executable; clean removed owned output, retained Cargo caches and rejected unmanaged user files. Active server locking also rejected clean without modifying the running output.
- Development child termination and production CLI startup/shutdown were exercised. Production was served on loopback port 3092; development acceptance used 3090/3091.

An early browser run exposed refresh racing native readiness; the implementation now waits for readiness before advancing the revision. Concurrent verification also demonstrated why output staging requires mutual exclusion; output commands now hold an exclusive lock. The final acceptance includes these fixes.

## Files

- `crates/rex-cli/Cargo.toml`, `build.rs`, `src/main.rs`: CLI, embedded starter, tool/build orchestration, watcher, revision host, subprocess ownership and tests.
- `Cargo.lock`: workspace CLI package/dependencies.
- `tests/cli/live.cjs`, `production.cjs`, `lifecycle.py`: executable CLI acceptance fixtures for disposable generated projects.
- `docs/cli.md`: installation, commands, output/runtime contracts, acceptance instructions and limitations.
- `README.md`, `docs/milestones.md`, `.gitignore`: current status, usage and generated-output exclusions.

## Boundaries and next milestone

Cargo compiles Rust; Trunk/wasm-bindgen bundle the WASM application. REX owns the framework runtime and CLI orchestration. This is full browser refresh, not state-preserving HMR. Templates currently require the local framework source checkout at compile time; crates.io distribution and published dependency versions are pending. The default scaffold is a routing/layout showcase rather than a minimal blank app.

Development watches only the local project tree. Restart failure after stopping the old server exits rather than rolling back. Force-kill can leave child processes or a stale lock; inspect the owning PID before removing a stale lock. Configurable binary contracts, remote-device refresh, overlays, Windows/cross-target certification, streaming, deployment, graceful draining and benchmarks remain pending. The existing native server's documented security/HTTP boundaries still apply.

Next: **milestone 8 — production readiness**, including deployment contracts, stronger failure/security boundaries, wider integration coverage, documentation and measured performance.
