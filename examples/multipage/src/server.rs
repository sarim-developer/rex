use rex::{prelude::*, router::LayoutSession};
use rex_server::{RenderedPage, RequestContext, ServerError, ServerOptions};
use std::path::PathBuf;
fn render(request: RequestContext) -> Result<RenderedPage, ServerError> {
    // These are example diagnostics, not request-persistent app state.
    crate::PAGE_RENDERS.with(|counts| counts.borrow_mut().clear());
    let registry = crate::routes::registry().map_err(|e| ServerError(e.to_string()))?;
    let mut session = LayoutSession::new();
    for part in request.search.trim_start_matches('?').split('&') {
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        let value = rex::router::decode_segment(&value.replace('+', " "))
            .map_err(|e| ServerError(e.to_string()))?;
        match name {
            "initial" => {
                let value = value
                    .parse::<u32>()
                    .map_err(|_| ServerError("invalid initial count".into()))?;
                session.seed_state("layout.rs", "count", serde_json::json!(value));
            }
            "message" => session.seed_state("layout.rs", "message", serde_json::json!(value)),
            _ => {}
        }
    }
    let prepared = session
        .prepare(
            &registry,
            RouteContext {
                pathname: request.pathname,
                search: request.search,
                ..Default::default()
            },
        )
        .map_err(|e| ServerError(e.to_string()))?;
    let status = if prepared.context.pattern.is_some() {
        200
    } else {
        404
    };
    let html = rex::render_hydratable(&prepared.tree).map_err(|e| ServerError(e.to_string()))?;
    session.commit(prepared);
    let state = serde_json::to_value(
        session
            .hydration_state()
            .map_err(|e| ServerError(e.to_string()))?,
    )
    .map_err(|e| ServerError(e.to_string()))?;
    Ok(RenderedPage {
        html,
        state,
        status,
    })
}
pub async fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let bundled = std::env::current_exe()?
        .parent()
        .ok_or("executable has no parent")?
        .join("../public");
    let assets = args
        .get(1)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("REX_ASSETS").map(PathBuf::from))
        .unwrap_or(bundled);
    let options = ServerOptions::new(
        &assets,
        std::fs::read_to_string(assets.join("index.html"))?,
        "outlet",
    )?;
    if args[0] == "--ssg" {
        let output = PathBuf::from(
            args.get(2)
                .ok_or("--ssg requires assets directory and a new output directory")?,
        );
        let paths = crate::routes::ROUTES
            .iter()
            .filter(|r| !r.pattern.contains([':', '*']))
            .map(|r| r.pattern.to_owned());
        let count = rex_server::export_static(&output, &options, paths, render)?;
        println!("REX exported {count} static pages to {}", output.display());
    } else {
        let address = if let Some(address) = args.get(2) {
            address.parse()?
        } else {
            let host: std::net::IpAddr = std::env::var("REX_HOST")
                .unwrap_or_else(|_| "127.0.0.1".into())
                .parse()?;
            let port = std::env::var("PORT")
                .unwrap_or_else(|_| "3000".into())
                .parse()?;
            std::net::SocketAddr::new(host, port)
        };
        rex_server::serve(address, options, render).await?;
    }
    Ok(())
}
