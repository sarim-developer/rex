use bytes::Bytes;
use http_body_util::Full;
use hyper::{body::Incoming, header, Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::time::Duration;
use std::{
    convert::Infallible,
    net::SocketAddr,
    path::{Component, Path, PathBuf},
    rc::Rc,
};
use tokio::net::TcpListener;
use tower::{ServiceBuilder, ServiceExt};

#[derive(Debug)]
pub struct ServerError(pub String);
impl std::fmt::Display for ServerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ServerError {}
impl From<std::io::Error> for ServerError {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}
#[derive(Clone, Debug)]
pub struct RequestContext {
    pub pathname: String,
    pub search: String,
}
pub struct RenderedPage {
    pub html: String,
    pub state: serde_json::Value,
    pub status: u16,
}
#[derive(Clone)]
pub struct ServerOptions {
    assets: PathBuf,
    template: String,
    placeholder: String,
    limits: ServerLimits,
}
/// Resource bounds apply to this single-process HTTP/1 listener.
#[derive(Clone, Debug)]
pub struct ServerLimits {
    pub connections: usize,
    pub asset_bytes: u64,
    pub document_bytes: usize,
    pub uri_bytes: usize,
    pub connection_lifetime: Duration,
    pub drain_timeout: Duration,
}
impl Default for ServerLimits {
    fn default() -> Self {
        Self {
            connections: 256,
            asset_bytes: 16 * 1024 * 1024,
            document_bytes: 8 * 1024 * 1024,
            uri_bytes: 8192,
            connection_lifetime: Duration::from_secs(30),
            drain_timeout: Duration::from_secs(10),
        }
    }
}
impl ServerOptions {
    pub fn new(
        assets: impl AsRef<Path>,
        template: String,
        mount_id: &str,
    ) -> Result<Self, ServerError> {
        if mount_id.is_empty()
            || !mount_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            return Err(ServerError("invalid mount id".into()));
        }
        let placeholder = format!("<div id=\"{mount_id}\"></div>");
        if template.matches(&placeholder).count() != 1
            || template.matches("</body>").count() != 1
            || template.contains("id=\"__rex_state\"")
        {
            return Err(ServerError(
                "template must have exactly one empty mount div/body and no reserved state element"
                    .into(),
            ));
        }
        let assets = std::fs::canonicalize(assets)?;
        if !assets.is_dir() {
            return Err(ServerError("assets path is not a directory".into()));
        }
        Ok(Self {
            assets,
            template,
            placeholder,
            limits: ServerLimits::default(),
        })
    }
    pub fn with_limits(mut self, limits: ServerLimits) -> Result<Self, ServerError> {
        if limits.connections == 0
            || limits.asset_bytes == 0
            || limits.document_bytes == 0
            || limits.uri_bytes == 0
            || limits.connection_lifetime.is_zero()
            || limits.drain_timeout.is_zero()
        {
            return Err(ServerError("server limits must be positive".into()));
        }
        self.limits = limits;
        Ok(self)
    }
    pub fn document(&self, page: &RenderedPage) -> Result<String, ServerError> {
        let json = safe_state_json(&page.state)?;
        if page
            .html
            .len()
            .saturating_add(json.len())
            .saturating_add(self.template.len())
            .saturating_add(128)
            > self.limits.document_bytes
        {
            return Err(ServerError(
                "rendered document exceeds configured limit".into(),
            ));
        }
        let mount = self
            .placeholder
            .replace("></div>", &format!(">{}</div>", page.html));
        let html = self.template.replacen(&self.placeholder, &mount, 1);
        Ok(html.replacen(
            "</body>",
            &format!("<script id=\"__rex_state\" type=\"application/json\">{json}</script></body>"),
            1,
        ))
    }
}
/// Raw-text-safe JSON, never executable JavaScript. Only explicit app state is supplied here.
pub fn safe_state_json(value: &serde_json::Value) -> Result<String, ServerError> {
    let json = serde_json::to_string(value).map_err(|e| ServerError(e.to_string()))?;
    Ok(json
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029"))
}
fn response(
    status: StatusCode,
    mime: &str,
    body: impl Into<Bytes>,
    head: bool,
) -> Response<Full<Bytes>> {
    let bytes = body.into();
    let length = bytes.len();
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, length)
        .header(header::CACHE_CONTROL, "no-store")
        .header("x-content-type-options", "nosniff")
        .header("referrer-policy", "strict-origin-when-cross-origin")
        .header("x-frame-options", "DENY")
        .body(Full::new(if head { Bytes::new() } else { bytes }))
        .expect("constant response headers")
}
pub fn mime_type(path: &Path) -> &'static str {
    match path.extension().and_then(|s| s.to_str()).unwrap_or("") {
        "wasm" => "application/wasm",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
fn public_path(root: &Path, pathname: &str) -> Result<PathBuf, StatusCode> {
    let decoded = rex_router::decode_segment(pathname).map_err(|_| StatusCode::BAD_REQUEST)?;
    if !decoded.starts_with('/') || decoded.contains("//") || decoded.contains('\\') {
        return Err(StatusCode::BAD_REQUEST);
    }
    let relative = decoded.trim_start_matches('/');
    if Path::new(relative)
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
        || relative.split('/').any(|s| s.starts_with('.'))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(root.join(relative))
}
type Renderer = Rc<dyn Fn(RequestContext) -> Result<RenderedPage, ServerError>>;
fn asset_response(
    bytes: Vec<u8>,
    mime: &str,
    head: bool,
    request: &Request<Incoming>,
) -> Response<Full<Bytes>> {
    // A stable validator, not a security digest or authenticated build identifier.
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    let etag = format!("\"{hash:016x}-{}\"", bytes.len());
    let matched = request
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| {
            s.split(',')
                .any(|tag| tag.trim() == "*" || tag.trim().trim_start_matches("W/") == etag)
        });
    let mut result = if matched {
        response(StatusCode::NOT_MODIFIED, mime, Bytes::new(), true)
    } else {
        response(StatusCode::OK, mime, bytes, head)
    };
    if matched {
        result.headers_mut().remove(header::CONTENT_LENGTH);
    }
    result
        .headers_mut()
        .insert(header::ETAG, etag.parse().expect("generated ETag"));
    result.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("public, max-age=0, must-revalidate"),
    );
    result
}
async fn handle(
    request: Request<Incoming>,
    options: Rc<ServerOptions>,
    render: Renderer,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let head = request.method() == Method::HEAD;
    if request.uri().to_string().len() > options.limits.uri_bytes {
        return Ok(response(
            StatusCode::URI_TOO_LONG,
            "text/plain; charset=utf-8",
            "URI too long",
            head,
        ));
    }
    if request.method() != Method::GET && !head {
        let mut result = response(
            StatusCode::METHOD_NOT_ALLOWED,
            "text/plain; charset=utf-8",
            "Method not allowed",
            false,
        );
        result
            .headers_mut()
            .insert(header::ALLOW, header::HeaderValue::from_static("GET, HEAD"));
        return Ok(result);
    }
    let pathname = request.uri().path();
    let candidate = match public_path(&options.assets, pathname) {
        Ok(path) => path,
        Err(status) => {
            return Ok(response(
                status,
                "text/plain; charset=utf-8",
                "Invalid public path",
                head,
            ))
        }
    };
    if candidate.is_file()
        && candidate
            .file_name()
            .is_none_or(|name| name != "index.html")
    {
        let canonical = match tokio::fs::canonicalize(&candidate).await {
            Ok(p) if p.starts_with(&options.assets) => p,
            _ => {
                return Ok(response(
                    StatusCode::FORBIDDEN,
                    "text/plain; charset=utf-8",
                    "Forbidden",
                    head,
                ))
            }
        };
        let metadata = tokio::fs::metadata(&canonical).await;
        if !metadata.is_ok_and(|m| m.is_file() && m.len() <= options.limits.asset_bytes) {
            return Ok(response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "text/plain; charset=utf-8",
                "Asset exceeds configured limit",
                head,
            ));
        }
        // Read through a bounded handle even if the file grows after metadata inspection.
        use tokio::io::AsyncReadExt;
        let read = async {
            let file = tokio::fs::File::open(&canonical).await?;
            let mut bytes = Vec::new();
            file.take(options.limits.asset_bytes.saturating_add(1))
                .read_to_end(&mut bytes)
                .await?;
            Ok::<_, std::io::Error>(bytes)
        }
        .await;
        return Ok(match read {
            Ok(bytes) if bytes.len() as u64 > options.limits.asset_bytes => response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "text/plain; charset=utf-8",
                "Asset exceeds configured limit",
                head,
            ),
            Ok(bytes) => asset_response(bytes, mime_type(&canonical), head, &request),
            Err(_) => response(
                StatusCode::NOT_FOUND,
                "text/plain; charset=utf-8",
                "Asset not found",
                head,
            ),
        });
    }
    let html_request = request
        .headers()
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| s.contains("text/html"));
    if !html_request && Path::new(pathname).extension().is_some() {
        return Ok(response(
            StatusCode::NOT_FOUND,
            "text/plain; charset=utf-8",
            "Asset not found",
            head,
        ));
    }
    let context = RequestContext {
        pathname: pathname.into(),
        search: request
            .uri()
            .query()
            .map(|q| format!("?{q}"))
            .unwrap_or_default(),
    };
    let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| render(context)));
    let result = match rendered {
        Ok(Ok(page))
            if !(200..=599).contains(&page.status) || matches!(page.status, 204 | 205 | 304) =>
        {
            response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "text/plain; charset=utf-8",
                "Rendering failed",
                head,
            )
        }
        Ok(Ok(page)) => match options.document(&page) {
            Ok(html) => response(
                StatusCode::from_u16(page.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                "text/html; charset=utf-8",
                html,
                head,
            ),
            Err(e) => {
                eprintln!("REX SSR: {e}");
                response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "text/plain; charset=utf-8",
                    "Rendering failed",
                    head,
                )
            }
        },
        Ok(Err(error)) => {
            eprintln!("REX SSR: {error}");
            response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "text/plain; charset=utf-8",
                "Rendering failed",
                head,
            )
        }
        Err(_) => response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "text/plain; charset=utf-8",
            "Rendering failed",
            head,
        ),
    };
    Ok(result)
}
/// Wait for Ctrl-C or SIGTERM (Unix). Deployments can supply their own shutdown future.
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("SIGTERM handler");
        tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = terminate.recv() => {} }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
/// Native HTTP/1 server with bounded connections and graceful signal shutdown.
pub async fn serve(
    address: SocketAddr,
    options: ServerOptions,
    render: impl Fn(RequestContext) -> Result<RenderedPage, ServerError> + 'static,
) -> Result<(), ServerError> {
    serve_with_shutdown(address, options, render, shutdown_signal()).await
}
/// Stops accepting on shutdown, asks HTTP/1 connections to close, then drains up to the deadline.
pub async fn serve_with_shutdown(
    address: SocketAddr,
    options: ServerOptions,
    render: impl Fn(RequestContext) -> Result<RenderedPage, ServerError> + 'static,
    shutdown: impl std::future::Future<Output = ()>,
) -> Result<(), ServerError> {
    let listener = TcpListener::bind(address).await?;
    println!("REX SSR listening on http://{}", listener.local_addr()?);
    let limits = options.limits.clone();
    let options = Rc::new(options);
    let render: Renderer = Rc::new(render);
    tokio::task::LocalSet::new().run_until(async move {
        let service = ServiceBuilder::new().concurrency_limit(64).service(tower::service_fn(move |request| handle(request, options.clone(), render.clone())));
        let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(limits.connections));
        let (stop, _) = tokio::sync::watch::channel(false);
        let mut tasks = tokio::task::JoinSet::new();
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                biased;
                _ = &mut shutdown => break,
                accepted = listener.accept() => {
                    let (stream, _) = accepted?;
                    let Ok(permit) = permits.clone().try_acquire_owned() else { drop(stream); continue; };
                    let service = service.clone();
                    let mut stopping = stop.subscribe();
                    let lifetime = limits.connection_lifetime;
                    tasks.spawn_local(async move {
                        let _permit = permit;
                        let hyper_service = hyper::service::service_fn(move |request| service.clone().oneshot(request));
                        let mut builder = hyper::server::conn::http1::Builder::new();
                        builder.max_buf_size(16 * 1024).timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(10));
                        let connection = builder.serve_connection(TokioIo::new(stream), hyper_service);
                        tokio::pin!(connection);
                        tokio::select! {
                            result = &mut connection => { if let Err(e) = result { eprintln!("REX connection: {e}"); } },
                            _ = tokio::time::sleep(lifetime) => {},
                            _ = stopping.changed() => {
                                connection.as_mut().graceful_shutdown();
                                let _ = connection.await;
                            }
                        }
                    });
                    while tasks.try_join_next().is_some() {}
                }
            }
        }
        drop(listener);
        let _ = stop.send(true);
        if tokio::time::timeout(limits.drain_timeout, async { while tasks.join_next().await.is_some() {} }).await.is_err() {
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
            eprintln!("REX shutdown: drain deadline reached");
        }
        Ok::<(), ServerError>(())
    }).await
}
/// Static generation of explicitly supplied concrete URLs with the same hydration document format.
/// Output must not exist; asset copying is bounded to the configured public root.
pub fn export_static(
    output: &Path,
    options: &ServerOptions,
    paths: impl IntoIterator<Item = String>,
    render: impl Fn(RequestContext) -> Result<RenderedPage, ServerError>,
) -> Result<usize, ServerError> {
    if output.exists() {
        return Err(ServerError("static output already exists".into()));
    }
    std::fs::create_dir_all(output)?;
    fn copy(source: &Path, dest: &Path) -> Result<(), ServerError> {
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            if entry.file_type()?.is_symlink() {
                return Err(ServerError("static assets cannot contain symlinks".into()));
            }
            let target = dest.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                std::fs::create_dir_all(&target)?;
                copy(&entry.path(), &target)?;
            } else if entry.file_name() != "index.html" {
                std::fs::copy(entry.path(), target)?;
            }
        }
        Ok(())
    }
    let canonical = std::fs::canonicalize(output)?;
    if canonical.starts_with(&options.assets) {
        return Err(ServerError(
            "static output cannot be inside public assets".into(),
        ));
    }
    copy(&options.assets, output)?;
    let mut count = 0;
    for pathname in paths {
        let target = public_path(output, &pathname)
            .map_err(|_| ServerError("invalid static path".into()))?;
        let page = render(RequestContext {
            pathname,
            search: String::new(),
        })?;
        if page.status != 200 {
            return Err(ServerError(
                "static generation only exports successful routes".into(),
            ));
        }
        std::fs::create_dir_all(&target)?;
        std::fs::write(target.join("index.html"), options.document(&page)?)?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inline_json_is_raw_text_safe_and_round_trips() {
        let value = serde_json::json!({"text":"</script><script>bad()</script>&\u{2028}\u{2029}"});
        let json = safe_state_json(&value).unwrap();
        assert!(!json.contains('<'));
        assert!(!json.contains('&'));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&json).unwrap(),
            value
        );
    }
    #[test]
    fn paths_and_mimes_are_bounded() {
        let root = Path::new("/public");
        for path in [
            "/../secret",
            "/%2e%2e/secret",
            "/.env",
            "/a\\secret",
            "/%00",
        ] {
            assert!(public_path(root, path).is_err());
        }
        assert_eq!(
            public_path(root, "/app.wasm").unwrap(),
            root.join("app.wasm")
        );
        assert_eq!(mime_type(Path::new("app.wasm")), "application/wasm");
        assert!(mime_type(Path::new("app.js")).starts_with("text/javascript"));
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!(
                "rex-server-tests-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(root.join("assets")).unwrap();
            std::fs::write(root.join("assets/app.wasm"), b"wasm").unwrap();
            Self(root)
        }
        fn options(&self) -> ServerOptions {
            ServerOptions::new(
                self.0.join("assets"),
                "<!doctype html><body><div id=\"outlet\"></div></body>".into(),
                "outlet",
            )
            .unwrap()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn template_validation_and_safe_payload_embedding() {
        let fixture = Fixture::new();
        assert!(ServerOptions::new(
            fixture.0.join("assets"),
            "<body>missing</body>".into(),
            "outlet"
        )
        .is_err());
        let html = fixture
            .options()
            .document(&RenderedPage {
                html: "<p>Server HTML</p>".into(),
                state: serde_json::json!({"message":"</script>"}),
                status: 200,
            })
            .unwrap();
        assert!(html.contains("<div id=\"outlet\"><p>Server HTML</p></div>"));
        assert!(html.contains("\\u003c/script\\u003e"));
        assert_eq!(html.matches("id=\"__rex_state\"").count(), 1);
    }
    #[test]
    fn static_export_copies_assets_and_writes_route_documents_without_overwriting() {
        let fixture = Fixture::new();
        let options = fixture.options();
        let output = fixture.0.join("site");
        let count = export_static(
            &output,
            &options,
            ["/".into(), "/about".into()],
            |request| {
                Ok(RenderedPage {
                    html: format!("<h1>{}</h1>", request.pathname),
                    state: serde_json::json!({"version":1}),
                    status: 200,
                })
            },
        )
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(std::fs::read(output.join("app.wasm")).unwrap(), b"wasm");
        assert!(std::fs::read_to_string(output.join("about/index.html"))
            .unwrap()
            .contains("<h1>/about</h1>"));
        assert!(export_static(&output, &options, Vec::new(), |_| unreachable!()).is_err());
    }
}
