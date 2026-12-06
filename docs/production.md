# Production deployment contract

A release is a complete `dist` directory: native `server/application`, browser `public` assets, route/asset metadata, ownership marker and `build.json`. `rex build` runs Cargo/Trunk in locked mode, generating Cargo.lock first if absent. Commit application Cargo.lock and use the same Rust/tool versions in CI for repeatable resolution; this does not promise bit-identical binaries across toolchains or machines.

`build.json` records schema version, application/profile/OS/architecture and sorted paths, sizes and SHA-256 digests for all bundle files except the manifest itself. `rex start` verifies the complete set before launching and rejects changed, missing, additional or symlinked artifacts. These checks detect accidental mixed/corrupt deployments; the manifest is unsigned and is not an authenticity or malicious-tampering boundary. Direct executable launch bypasses CLI verification, so verify against a trusted manifest during deployment. Deploy immutable, read-only release directories.

Build output is staged and checked before publication. The previous dist is moved to `.rex/previous` until the new directory rename succeeds; rename failure restores the previous output. A process/machine interruption between renames can leave that backup: inspect the directories before restoring it. Publication is recoverable, not an atomic exchange or a zero-downtime deployment protocol. CLI output commands remain mutually exclusive.

## Run without development tooling

On the build machine:

```sh
rex build
```

Copy the whole dist to a compatible target OS/architecture. On that machine:

```sh
cd /opt/my-app
REX_HOST=127.0.0.1 PORT=3000 ./server/application
```

The starter resolves public assets relative to its executable, independently of cwd. `REX_ASSETS` overrides the asset path. Existing explicit `application --serve ASSETS ADDRESS` and static export commands remain available; explicit arguments override environment values. No Rust, Cargo, Trunk, wasm-bindgen, Node, REX checkout or REX CLI is needed at runtime. Native system libraries/loader compatible with the build target are required; a macOS binary will not run in a Linux image.

For a local release with the CLI: `rex start --host 127.0.0.1 --port 3000`. `REX_HOST` and `PORT` provide defaults. Use `--host 0.0.0.0` or `REX_HOST=0.0.0.0` intentionally to expose the listener. Development remains loopback-only. Ports must be 1–65535.

SIGTERM and Ctrl-C stop acceptance of new connections, request HTTP/1 connection closure and drain accepted work for up to ten seconds by default. The CLI forwards SIGTERM to its child on Unix and waits up to twelve seconds before killing a stuck child. SIGKILL, machine failure, application abort and a renderer blocking the executor cannot be drained. Non-Unix CLI process termination currently uses force-kill. The public `serve_with_shutdown` API accepts a custom shutdown future for embedded servers/tests.

## Process management and TLS

`deploy/rex.service` is an example Linux service for an application copied to `/opt/rex/current`. Create the `rex` service user/group and set ownership/permissions before installation. Its filesystem protection assumes an application without runtime writes. Set a stop timeout longer than the configured drain interval. `deploy/Caddyfile` illustrates a separate TLS reverse proxy; change its hostname and configure the proxy through your deployment environment. REX currently serves HTTP/1; TLS, HTTP/2 and public certificate handling belong to that proxy.

`deploy/Dockerfile` is a runtime-only, non-root example that copies an already-built compatible Linux dist. Build from an application directory as the Docker context. It does not compile the application, and has not been executed on this macOS verification host. Review and pin the runtime image for your deployment. The systemd and proxy examples likewise are provided configuration, not claims of a deployed service.

## Resource and HTTP boundaries

`ServerOptions::with_limits(ServerLimits)` validates positive values and supports:

| Bound | Default |
| --- | --- |
| Accepted live connections | 256 |
| Concurrent request service slots | 64 |
| URI length | 8 KiB |
| Asset response bytes | 16 MiB |
| Rendered document size | 8 MiB |
| HTTP/1 read buffer | 16 KiB |
| Header read deadline | 10 seconds |
| Total connection lifetime | 30 seconds |
| Shutdown drain deadline | 10 seconds |

At the connection cap, new sockets close immediately. Connection lifetime is an absolute bound, including keep-alive use, not an inactivity timeout. The document check happens after application rendering/serialization; it does not bound arbitrary allocations or CPU time inside user render functions. Those are synchronous and request-local on a single executor, so deploy multiple supervised processes or isolate costly work according to measured load. Large assets should use an appropriate static host/CDN or explicitly increased limits. Compression, ranges and streaming are not implemented.

Only GET and HEAD are supported; other methods receive 405 with Allow. Invalid public paths, encoded traversal, dotfiles, malformed encoding, backslashes/NUL and asset symlinks escaping the canonical public root are rejected. Assets are read through a bounded file handle, even if a file grows after metadata inspection. Asset directories must not be writable by untrusted users; filesystem checking is not a sandbox against concurrent hostile file replacement.

HTML and errors use no-store. Public assets use content validators (ETag, conditional 304 and revalidation cache policy); HEAD retains the corresponding content length without a body. Asset ETags are cache validators, not cryptographic security checks. Responses set nosniff, frame denial and strict-origin-when-cross-origin referrer policy. HSTS/CSP/CORS policy requires application/proxy decisions; the framework does not claim to set a universal CSP compatible with all WASM bootstraps.

Renderer errors and unwind panics return generic 500 responses while diagnostics go to server stderr; the listener remains usable. Abort panics/OOM/process termination remain process failures. Invalid document statuses and oversized documents return generic failures. Application-rendered HTML must come from trusted renderer output; only explicit serializable hydration state is sent, and its JSON is raw-text escaped. Never put secrets in hydration state. Data APIs, authentication, cookies/CSRF policies and authorization are application work, not supplied by this static/SSR listener.

## Verification and measurement

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
npm run test:browser
cargo build -p rex-cli --locked
python3 tests/cli/acceptance.py
cargo bench -p rex --bench production --locked
```

The full CLI acceptance creates a disposable project, exercises rebuild/recovery and production hydration, validates SHA-256 metadata/tamper rejection, sends SIGTERM, relocates the complete bundle and runs its executable with an empty PATH from a directory without source/configuration. It verifies hydration, SPA navigation and retained layout state there, then verifies failed-build and cleanup safety. Ports 3090–3093 must be free. Set `REX_TEST_BROWSER` for an existing Chromium executable.

For HTTP measurements on an already-running release listener: `python3 tests/production/http_benchmark.py --url http://127.0.0.1:3000/dashboard?initial=7`. This measures loopback persistent HTTP/1 connections at one/eight client concurrency. It does not measure TLS, network latency, browser hydration, a database or a real production capacity ceiling. The native benchmark and recorded measurements are documented in [benchmark results](benchmarks.md).

A CI workflow runs formatting, native/WASM linting, Rust/browser acceptance and the complete CLI/deployment fixture on Linux. That workflow is provided for the repository; only the local macOS checks listed in the milestone report have been executed in this session.

## Checkout-independent builds

The starter now includes its own source SDK at vendor/rex. Building a generated application no longer requires the original framework checkout. Versioned CLI/source archives, checksum verification and independent-install acceptance are described in [distribution](distribution.md). The reactive runtime and typed loading/error/retry APIs are documented in [reactivity](reactivity.md) and [failure handling](failure-handling.md).
