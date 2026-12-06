# REX CLI

Install from this checkout:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo install --path crates/rex-cli --locked
rex doctor
rex new my-app
cd my-app
rex dev
```

Open http://127.0.0.1:3000. Development also reserves loopback port 3001 for browser refresh. `--port 3100` changes these to 3100/3101. The tested environment uses Trunk 0.22.2, wasm-bindgen 0.2.130, Rust 1.92 and macOS arm64. The CLI orchestrates Cargo and Trunk; REX continues to own UI rendering, reconciliation, routing, state and hydration. Tool installation is explicit, and compiler output passes through to the terminal.

`new` creates an independent Cargo workspace containing the routing/layout showcase: editable Rust pages, nested layouts, retained state, browser hydration, native SSR, CSS and build-time route generation. Templates are embedded in the CLI executable at compile time. Framework dependencies use relative paths into the generated vendor/rex SDK. The CLI embeds that SDK; the original checkout is not required. Versioned binary/source archives are described in [distribution](distribution.md). New projects require an unused directory and a lowercase Cargo-style name.

| Command | Behavior |
| --- | --- |
| `rex new NAME` | Generate the runnable project, without overwriting an existing directory. |
| `rex dev [--port PORT]` | Build native and WASM targets; serve HTTP SSR; watch local project files; restart and refresh after successful builds. |
| `rex build` | Stage optimized native/WASM outputs and replace the previous REX-owned `dist` only after a successful build. |
| `rex start [--host IP] [--port PORT]` | Run the compiled production server from `dist`, without invoking a compiler. |
| `rex routes` | Print the JSON manifest from the same discovery engine used by build.rs. |
| `rex check` | Validate route discovery, then run Cargo checks for native and WASM. |
| `rex clean` | Delete only marked `dist` and `.rex` outputs; retain Cargo's incremental target cache. |
| `rex doctor` | Check Rust/Cargo/Trunk/wasm-bindgen availability and installation of the WASM target. |

Run application commands from the package directory containing Cargo.toml, index.html and src/app. `help`/`--help` and `--version` are available. Unsupported arguments fail with a nonzero exit code. Subprocess failures include their real compiler diagnostics.

## Development behavior

Every 500 ms the watcher compares file paths and content hashes, detecting additions, deletions and same-size edits. It skips symlinks and target/dist/.rex/.git/node_modules directories. Cargo provides incremental compilation; both native and WASM use the same discovered routes. Changes outside the project tree, including the framework dependency checkout, are not watched.

Each build gets a fresh marked directory in `.rex`. Compiler failures retain the previous running executable and assets. Successful builds stop the previous child, start the new native executable, wait up to five seconds for its listener, then notify browsers through a loopback revision endpoint. Retired successful builds and failed staging directories are deleted. Initial startup failure exits with diagnostics. A runtime startup failure after stopping the old executable also exits; automatic rollback is not implemented.

The injected development script polls that endpoint every 700 ms and reloads the whole document when the revision changes. This resets browser/application state. This is live refresh, not state-preserving HMR. The endpoint is local to the development machine. CLI-owned child servers are stopped when the CLI exits normally or handles Ctrl-C/SIGTERM. Unix children receive SIGTERM and get up to twelve seconds to exit before force-kill; force-killing the CLI may leave a child process. Compilation subprocesses inherit terminal signals. Output commands hold an exclusive `.rex-cli.lock` containing the owning PID. Concurrent dev/build/start/clean commands are rejected. A force-killed process can leave a stale lock: confirm that the process stopped before removing the lock. Stop a running CLI server before rebuilding or cleaning.

## Production output

```text
dist/
  .rex-owned
  server/application
  public/index.html
  public/<hashed JS, WASM and CSS assets>
  routes.json
  assets.json
  build.json
```

Trunk produces hashed compiled asset filenames. Optional project `public/` files are copied into the served asset root with their existing names. Asset symlinks and collisions with generated files are errors. `assets.json` lists sorted public paths and byte sizes; `routes.json` records source routes and layout chains. `build.json` adds SHA-256 artifact integrity metadata, verified by CLI start. These manifests are unsigned.

The native executable and public assets can be moved together; the server uses their runtime absolute location. CLI `start` binds loopback by default, accepts `--host IP` and `--port PORT`, and uses the starter's native `--serve` contract. `REX_HOST`/`PORT` provide production listener defaults. The compiled starter can run directly without development tools; see [production deployment](production.md). Existing applications using the multipage example contract can use the commands directly; arbitrary Cargo binaries require that same contract. Custom binary names, cross-compilation, configuration files, streaming, error overlays, built-in TLS, managed deployment, and Windows certification remain pending. Milestone 8 adds bounded graceful draining and deployment/integrity contracts.

`build` and `clean` reject unmarked outputs. Output-directory symlinks are rejected. A production compile failure leaves the existing dist intact; staging may remain for diagnostics and can be removed with `clean`. Cargo caches are deliberately retained. Do not place user files inside marked generated directories.

## Verification

`cargo test --workspace` includes output-ownership, symlink and watcher-content tests. Existing framework browser tests remain `npm run test:browser`.

For the live CLI acceptance, generate a disposable app, run `rex dev --port 3090`, then run from the framework checkout:

```sh
REX_CLI_APP=/absolute/path/to/disposable-app node tests/cli/live.cjs
```

Set `REX_TEST_BROWSER` if Chromium needs an explicit executable path. This acceptance intentionally edits/restores the home page and temporarily adds `src/app/cli-proof/page.rs`. Use a disposable scaffold, not a working application with a route of that name.

After `rex build`, run `rex start --port 3092` and use `REX_CLI_APP=/absolute/path/to/disposable-app node tests/cli/production.cjs` for optimized SSR/hydration, hashed assets and SPA verification. That fixture expects `public/images/proof.txt` containing `REX public asset` before the build.

Stop the server and run `REX_CLI_APP=/absolute/path/to/disposable-app REX_CLI=/absolute/path/to/rex python3 tests/cli/lifecycle.py` to verify failed-build preservation and clean ownership. It backs up/restores the disposable production output, intentionally removes generated caches, and confirms unmanaged files survive.

The complete disposable-project acceptance is now `python3 tests/cli/acceptance.py` after building the CLI. It includes relocated, tool-free deployment and production integrity checks; see [production contracts](production.md).
