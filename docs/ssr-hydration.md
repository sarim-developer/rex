# HTTP SSR, state transfer, hydration and static generation — milestone 6

## Run the native example

From the repository root:

```sh
cd examples/multipage
trunk build --dist ../../dist/ssr
cargo run -- --serve ../../dist/ssr 127.0.0.1:8082
```

Open `http://127.0.0.1:8082/dashboard?initial=7`. The HTTP response already contains the root/dashboard layouts and page HTML with count 7. WASM adopts it, restores the scopes, binds handlers, and subsequent navigation uses the existing REX router. With JavaScript disabled, the initial page remains readable.

`--serve` is an example application's mode, not the future `rex start` CLI. Trunk currently provides browser compilation/bootstrap glue; it is not a REX compiler replacement for framework behavior. Native request handling and HTML/state rendering are implemented by REX.

## Native request boundary

`rex-server` exposes its implementation only on non-WASM targets. Tokio accepts TCP connections, Hyper serves HTTP/1, and Tower limits concurrent request services to 64. A LocalSet supports request-local Rust component/state values that are intentionally not Send. Rendering a request is synchronous; each example request owns a new LayoutSession and drops it after HTML/state generation. No active layout scopes are shared between requests.

The renderer callback receives RequestContext (pathname/search) and returns RenderedPage (HTML, JSON state, status). The server injects it into a validated prebuilt shell with exactly one empty mount div and one closing body. It catches native render panics at the HTTP boundary and returns a generic 500 response without exposing internal errors in the body.

GET and HEAD are supported; other methods return 405 with Allow. Matched example routes return 200; native not-found rendering returns HTTP 404. Existing public assets are served with their actual MIME type, including application/wasm, JavaScript and CSS. SSR/state responses use no-store; nosniff is set. Missing asset requests are not silently served as HTML. Path decoding rejects malformed/NUL/invalid-UTF8 input and traversal/dot paths; canonical asset paths must stay inside the configured public root, including symlink targets.

The server is a working local HTTP foundation, not a finished deployment platform: TLS, HTTP/2, streaming SSR, API request bodies, graceful draining/shutdown controls, timeout/rate-limit policy, authentication and production adapters remain future work. Production asset caching/compression and deployment packaging are not claimed.

## Explicit state transfer

Use `layout.serializable_state(key, initializer)` for values that should cross the server/browser boundary. T must implement Serialize and DeserializeOwned. Ordinary `layout.state` slots, resources, closures, cleanup functions and dependency graphs are never automatically serialized. Shared pages can read an already initialized slot with the existing state API.

`LayoutSession::seed_state` supplies request-local initial values before preparing the first route. The example uses a portable counter/message input from its query for demonstration. After committing the rendered route, hydration_state emits a versioned snapshot containing pathname/search, layout source/parameter identity, runtime generation id, revision/render diagnostics and explicitly opted-in slot values. IDs are restored and the client generation counter advances beyond them; the native process may have served many previous requests without creating browser identity collisions.

The browser validates protocol version, route/search, chain length, source/prefix parameters, unique generation ids, consumed slot names and typed values before DOM ownership is established. Invalid types are collected as preparation errors so application `.unwrap()` calls do not turn malformed transferred values into a silent default-state commit. Invalid state leaves server content in place and exposes the startup error; it does not pretend hydration succeeded.

Use portable shared data types: native and wasm32 integer widths can differ. Invalid cross-target values are rejected by typed deserialization. The version-1 state decoder currently caps the transferred layout chain at 128 scopes. State is public client data; opting a slot into transfer is an explicit application decision, not a secret-detection system.

ServerOptions serializes state to a non-executable application/json script. `<`, `>`, `&`, U+2028 and U+2029 are escaped before HTML embedding, so a value containing `</script>` cannot terminate it. The browser parses text with serde_json, does not eval it, and removes the consumed state element after successful startup.

## Marked HTML and adoption

`rex::render_hydratable` is separate from the plain render_to_string serializer. Components/fragments emit paired `rex:start` / `rex:end` comments. Text emits `rex:text` / `rex:endtext` boundaries so empty and adjacent text nodes retain distinct logical positions through the HTML parser. Event callbacks are omitted from HTML. Form initial properties are serialized into appropriate attributes/RCDATA; textarea text has dedicated handling, including HTML's first-newline rule.

`rex::dom::Mount::hydrate` validates the VNode tree, walks server DOM and builds the same mounted mapping used by normal updates. Matching elements, comments and text are adopted rather than recreated. Empty text may need one real Text node because HTML cannot encode an empty Text node. Listeners are registered exactly once on owned nodes. A host ownership guard rejects a second live mount/hydration on that host.

HydrationReport records reused/inserted/removed nodes, local replacements, text/attribute repairs, root recovery and bounded mismatch diagnostics. Text and attribute differences are repaired in place. Incompatible node kinds/tags are recovered by replacing the affected logical subtree. Broken range boundaries can require rebuilding the owned host; this is explicitly reported as root recovery. It is not reported as zero-replacement hydration. Recovery is structural and local, not an optimal arbitrary-DOM alignment algorithm.

Input/textarea values and checkbox changes made before WASM starts are preserved when dirty. Default attributes/text are reconciled separately from live properties. Subsequent actual VDOM property changes apply normally. There is no replay of pre-hydration application events or automatic model update from those early edits. Matching DOM nodes retain focus and identity.

Static nodes get no event registration when they have no handler, and their server content is usable without JavaScript. Hydration currently traverses the full shared VNode tree; selective islands/partial component hydration and lazy hydration are not implemented.

## Browser router integration

BrowserRouter::hydrate restores a seeded LayoutSession, prepares the client snapshot, adopts the marked host, commits its scopes, and installs the existing History API runtime. BrowserRouter::mount still supports empty-host CSR without a state payload. The example automatically selects based on the reserved JSON state element and exposes completion/report counters for acceptance diagnostics.

After adoption, state refresh, keyed patches, scope retention/disposal, link eligibility, Back/Forward and scroll behavior use the same REX runtime as CSR. Native source-only server code stays outside the browser graph. A malformed payload/schema/build chain is rejected; incompatible DOM with a valid payload can recover. Render panics on WASM and general application error boundaries are still outside this milestone.

## Static generation

```sh
# After building dist/ssr as above; choose a NEW output directory.
cargo run -- --ssg ../../dist/ssr /tmp/rex-static-site
```

The example exports every concrete static pattern, including layouts and the hydration document, and copies the public assets. Dynamic/catch-all patterns are excluded unless an application supplies concrete URLs to rex-server::export_static. Output must not already exist; an error can leave the newly created partial export for inspection. This is separate file generation, not an SSR service handling each request.

Static hosts must map generated URL paths to their index.html files without changing the represented URL. The test host does this directly. State path/search validation remains strict, so arbitrary trailing-slash/query rewrites of exported documents are not certified yet. Direct requests to unexported dynamic URLs need explicit generated documents or an SSR backend. Client-side navigation can still resolve those paths in the WASM registry while the current app is running.

Static generation here is functional export of concrete pages, not the final production build/CLI pipeline. The generated pages hydrate when JavaScript runs; no-JS content is still complete.

## Verified and remaining

Acceptance covers no-JS HTTP content, blocked-WASM DOM reuse, nondefault state restoration, early edits/focus, local mismatch repair, explicit corrupt-boundary recovery, malformed-state rejection, raw-text-safe JSON, request isolation, real statuses/MIME/path checks, listener/property cleanup and post-hydration SPA updates. Exported files are checked on a static host with no SSR request renderer.

Chromium was executed. Firefox/WebKit, HTML namespaces, arbitrary browser parser repairs, partial hydration, suspense/streaming, server functions/data loaders and production hardening remain unverified or unimplemented. The next milestone is developer tooling, not a claim that all eight roadmap milestones are finished.

## Milestone 8 update

The historical limits above are superseded for server resource bounds, graceful shutdown, caching and deployment by [production contracts](production.md). The CLI can now produce and verify complete executable/browser bundles. General streaming, partial hydration and wider browser/namespace support remain pending.
