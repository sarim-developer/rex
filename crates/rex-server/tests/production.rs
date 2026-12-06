#![cfg(not(target_arch = "wasm32"))]
use rex_server::{serve_with_shutdown, RenderedPage, ServerError, ServerLimits, ServerOptions};
use std::{net::SocketAddr, path::PathBuf, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let root = std::env::temp_dir().join(format!(
            "rex-http-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("small.css"), "body{}").unwrap();
        std::fs::write(root.join("large.wasm"), "0123456789").unwrap();
        Self(root)
    }
    fn options(&self, limits: ServerLimits) -> ServerOptions {
        ServerOptions::new(
            &self.0,
            "<html><body><div id=\"outlet\"></div></body></html>".into(),
            "outlet",
        )
        .unwrap()
        .with_limits(limits)
        .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn address() -> SocketAddr {
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap()
}
async fn connect(address: SocketAddr) -> tokio::net::TcpStream {
    for _ in 0..100 {
        if let Ok(stream) = tokio::net::TcpStream::connect(address).await {
            return stream;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("listener did not start")
}
async fn request(address: SocketAddr, method: &str, path: &str, headers: &str) -> String {
    let mut stream = connect(address).await;
    stream
        .write_all(
            format!(
                "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{headers}\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut bytes = vec![];
    tokio::time::timeout(Duration::from_secs(3), stream.read_to_end(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8(bytes).unwrap()
}
#[tokio::test(flavor = "current_thread")]
async fn http_limits_error_isolation_cache_and_security_boundaries() {
    let fixture = Fixture::new();
    #[cfg(unix)]
    let outside = Fixture::new();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.0.join("small.css"), fixture.0.join("escape.css")).unwrap();
    let limits = ServerLimits {
        asset_bytes: 8,
        document_bytes: 2048,
        uri_bytes: 64,
        ..Default::default()
    };
    let options = fixture.options(limits);
    let address = address();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let serve = serve_with_shutdown(
        address,
        options,
        |request| {
            match request.pathname.as_str() {
                "/panic" => panic!("private panic detail"),
                "/error" => return Err(ServerError("private render detail".into())),
                _ => {}
            }
            Ok(RenderedPage {
                html: if request.pathname == "/oversize" {
                    "x".repeat(3000)
                } else {
                    "<h1>healthy</h1>".into()
                },
                state: serde_json::json!({}),
                status: if request.pathname == "/bad-status" {
                    204
                } else {
                    200
                },
            })
        },
        async {
            let _ = rx.await;
        },
    );
    let scenario = async {
        let css = request(address, "GET", "/small.css", "").await;
        assert!(css.starts_with("HTTP/1.1 200"));
        assert!(css.contains("x-content-type-options: nosniff"));
        assert!(css.contains("x-frame-options: DENY"));
        assert!(css.contains("cache-control: public, max-age=0, must-revalidate"));
        let etag = css.lines().find_map(|s| s.strip_prefix("etag: ")).unwrap();
        let cached = request(
            address,
            "GET",
            "/small.css",
            &format!("If-None-Match: W/{etag}\r\n"),
        )
        .await;
        assert!(cached.starts_with("HTTP/1.1 304"));
        assert!(cached.ends_with("\r\n\r\n"));
        let head = request(address, "HEAD", "/small.css", "").await;
        assert!(head.contains("content-length: 6"));
        assert!(head.ends_with("\r\n\r\n"));
        for (method, path, code) in [
            ("GET", "/large.wasm", 413),
            ("POST", "/", 405),
            ("GET", "/%2e%2e/private", 403),
            ("GET", "/.secret", 403),
            ("GET", "/missing.js", 404),
            ("GET", "/%zz", 400),
        ] {
            assert!(
                request(address, method, path, "")
                    .await
                    .starts_with(&format!("HTTP/1.1 {code}")),
                "{path}"
            );
        }
        #[cfg(unix)]
        assert!(request(address, "GET", "/escape.css", "")
            .await
            .starts_with("HTTP/1.1 403"));
        // Oversized unread request data can make the OS reset the socket after
        // Hyper rejects its headers. Both a 431 response and that reset reject it.
        let mut oversized = connect(address).await;
        let wire = format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nX-Large: {}\r\n\r\n",
            "x".repeat(20000)
        );
        oversized.write_all(wire.as_bytes()).await.unwrap();
        let mut reply = vec![];
        match tokio::time::timeout(Duration::from_secs(2), oversized.read_to_end(&mut reply))
            .await
            .unwrap()
        {
            Ok(_) => assert!(reply.starts_with(b"HTTP/1.1 431")),
            Err(error) => {
                assert_eq!(error.kind(), std::io::ErrorKind::ConnectionReset);
                assert!(reply.is_empty() || reply.starts_with(b"HTTP/1.1 431"));
            }
        }
        let long = format!("/{}", "a".repeat(80));
        assert!(request(address, "GET", &long, "")
            .await
            .starts_with("HTTP/1.1 414"));
        for path in ["/panic", "/error", "/oversize", "/bad-status"] {
            let result = request(address, "GET", path, "").await;
            assert!(result.starts_with("HTTP/1.1 500"), "{path}: {result}");
            assert!(!result.contains("private"));
            assert!(result.ends_with("Rendering failed"));
        }
        let healthy = request(address, "GET", "/", "").await;
        assert!(healthy.starts_with("HTTP/1.1 200"));
        assert!(healthy.contains("cache-control: no-store"));
        assert!(healthy.contains("<h1>healthy</h1>"));
        tx.send(()).unwrap();
    };
    let (result, ()) = tokio::join!(serve, scenario);
    result.unwrap();
    assert!(std::net::TcpStream::connect(address).is_err());
}
#[tokio::test(flavor = "current_thread")]
async fn connection_cap_lifetime_and_shutdown_deadline_release_resources() {
    let fixture = Fixture::new();
    let limits = ServerLimits {
        connections: 1,
        connection_lifetime: Duration::from_millis(200),
        drain_timeout: Duration::from_millis(100),
        ..Default::default()
    };
    let address = address();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let serve = serve_with_shutdown(
        address,
        fixture.options(limits),
        |_| {
            Ok(RenderedPage {
                html: "ok".into(),
                state: serde_json::json!({}),
                status: 200,
            })
        },
        async {
            let _ = rx.await;
        },
    );
    let scenario = async {
        let mut first = connect(address).await;
        first.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        let mut rejected = connect(address).await;
        let mut byte = [0u8; 1];
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), rejected.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), first.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
        assert!(request(address, "GET", "/", "")
            .await
            .starts_with("HTTP/1.1 200"));
        let mut stalled = connect(address).await;
        stalled.write_all(b"GET / HTTP/1.1\r\n").await.unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
        tx.send(()).unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), stalled.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    };
    let started = std::time::Instant::now();
    let (result, ()) = tokio::join!(serve, scenario);
    result.unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
}
#[test]
fn invalid_limits_are_rejected_before_serving() {
    let fixture = Fixture::new();
    let options = ServerOptions::new(
        &fixture.0,
        "<body><div id=\"outlet\"></div></body>".into(),
        "outlet",
    )
    .unwrap();
    assert!(options
        .with_limits(ServerLimits {
            connections: 0,
            ..Default::default()
        })
        .is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn shutdown_finishes_an_accepted_asset_response() {
    let fixture = Fixture::new();
    let payload = vec![b'x'; 8 * 1024 * 1024];
    std::fs::write(fixture.0.join("transfer.wasm"), &payload).unwrap();
    let address = address();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let serve = serve_with_shutdown(
        address,
        fixture.options(ServerLimits::default()),
        |_| unreachable!(),
        async {
            let _ = rx.await;
        },
    );
    let scenario = async {
        let mut stream = connect(address).await;
        stream
            .write_all(
                b"GET /transfer.wasm HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
        let mut initial = [0; 1024];
        let count = stream.read(&mut initial).await.unwrap();
        assert!(count > 0);
        tx.send(()).unwrap();
        let mut result = initial[..count].to_vec();
        tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut result))
            .await
            .unwrap()
            .unwrap();
        let boundary = result.windows(4).position(|p| p == b"\r\n\r\n").unwrap() + 4;
        assert!(result.starts_with(b"HTTP/1.1 200"));
        assert_eq!(&result[boundary..], payload.as_slice());
    };
    let (result, ()) = tokio::join!(serve, scenario);
    result.unwrap();
}
