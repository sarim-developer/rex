# Failure handling and recovery

Reactive render functions return `Result<Element, ErrorInfo>`. Use `cx.boundary(key, fallback, render)` around a fallible subtree. Ordinary `cx.component` descendants propagate typed failures to the nearest enclosing boundary; the root supplies a generic default boundary. A custom fallback receives ErrorInfo and a weak Retry handle:

```rust
cx.boundary("request", |_, retry| {
    view! {
        <section role="alert">
            <p>"The operation failed."</p>
            <button on:click={move |_| { let _ = retry.retry(); }}>"Retry"</button>
        </section>
    }
}, |cx| {
    // Produce your fallible view here.
    Ok(view! { <p>"Ready"</p> })
})
```

Retry schedules that boundary's renderer again. Unaffected components keep their state and DOM. Failed descendant scopes are disposed once the fallback commits; retry recreates those descendants. State directly owned by the boundary can remain available for recovery. Reactive inputs in a still-live renderer can also recover it automatically. Keep fallback functions simple and infallible. Display generic user-facing messages and put sensitive diagnostics only in appropriate internal reporting.

Resources supply explicit Idle/Pending/Ready/Error states, loading UI and retry by starting a new request. Their generation tokens reject stale results; disposed owners reject updates. The demo `/reactivity` includes loading, intentional failure, retry and a counter which stays intact through sibling failure. These are application-owned resources, not a hidden data-loader or streaming/Suspense protocol.

Native render unwind panics additionally become generic component failures, and the native HTTP boundary already returns generic 500 responses after failed rendering. Rust WASM builds use aborting panics; arbitrary panics, OOM and JS/WASM traps cannot be made recoverable by `catch_unwind`. Use typed Result for recoverable browser failures. This is an explicit execution boundary, not an assertion that every arbitrary failure can be recovered.

View/memo mutation is rejected; feedback loops and borrow/disposal errors are typed. Fallible effects report diagnostics through `Runtime::take_errors`, `ReactiveApp::take_error`/`take_reactive_errors` or `LayoutContext::take_reactive_errors(key)`. An effect failure does not tear down healthy UI. Mount/diff validation errors leave the previous valid DOM in place; removed reactive scopes are disposed only when replacement commits. Unexpected browser DOM mutation can still poison a DOM mount according to its existing contract.

## Navigation and startup

`BrowserRouter::on_error` registers an application notification handler for queued navigation failures. It receives a generic failure message and an empty message after successful recovery. `RouterHandle::retry` retries the failed navigation. The example renders an accessible notice with a working retry button while preserving the previous page/state. Synchronous invalid navigation requests still return RouterError to the caller. The notification callback should report/schedule UI work rather than synchronously borrowing the router again.

Hydration/bootstrap failures preserve readable server content. The starter now displays an accessible reload recovery notice outside the owned server host. Its reload link fetches a fresh document; malformed state is not silently applied to a different application snapshot. Server-side failures still return a real generic 500 status, with private details limited to server diagnostics.

Acceptance covers nearest-boundary propagation, isolated retry, resource failure/loading/retry, latest-result isolation, route-exit disposal, navigation retry, invalid hydration with readable SSR/reload recovery, and standalone ReactiveApp post-commit effects/queued-work cancellation.
