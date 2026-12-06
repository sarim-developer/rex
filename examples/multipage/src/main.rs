use rex::prelude::*;
mod reactive_demo;
thread_local! {static CLEANUPS:std::cell::RefCell<std::collections::BTreeMap<&'static str,usize>>=const {std::cell::RefCell::new(std::collections::BTreeMap::new())};}
fn record_cleanup(name: &'static str) {
    CLEANUPS.with(|counts| *counts.borrow_mut().entry(name).or_default() += 1);
}

mod routes {
    include!(concat!(env!("OUT_DIR"), "/rex-routes.rs"));
}

thread_local! {static PAGE_RENDERS:std::cell::RefCell<std::collections::BTreeMap<&'static str,usize>>=const {std::cell::RefCell::new(std::collections::BTreeMap::new())};}
fn record_page_render(name: &'static str) -> usize {
    PAGE_RENDERS.with(|counts| {
        let mut counts = counts.borrow_mut();
        let n = counts.entry(name).or_default();
        *n += 1;
        *n
    })
}
fn command(id: &str, label: &str, href: &str, replace: bool) -> Element {
    let button = VElement::new("button").attr("id", id).child(label);
    #[cfg(target_arch = "wasm32")]
    let button = {
        let href = href.to_owned();
        button.on("click", move |_| {
            let router = rex::router::use_router().expect("active router");
            let result = if replace {
                router.replace(&href)
            } else {
                router.push(&href)
            };
            result.expect("navigation request");
        })
    };
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (href, replace);
    button.build()
}
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(all(target_arch = "wasm32", feature = "test-api"))]
mod checks;
#[cfg(target_arch = "wasm32")]
fn main() {
    if let Err(error) = browser::start() {
        web_sys::console::error_1(&error);
        browser::show_startup_error();
        if let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = root.set_attribute("data-rex-hydration-error", &format!("{error:?}"));
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
mod server;
#[cfg(not(target_arch = "wasm32"))]
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|a| a == "--serve" || a == "--ssg") {
        return server::run(&args).await;
    }
    if args.is_empty()
        && (std::env::var_os("REX_ASSETS").is_some()
            || std::env::current_exe()?
                .parent()
                .is_some_and(|p| p.join("../public/index.html").is_file()))
    {
        return server::run(&["--serve".into()]).await;
    }
    if !args.is_empty() {
        return Err("usage: application [--serve [ASSETS [ADDRESS]] | --ssg ASSETS OUTPUT]".into());
    }
    for route in routes::ROUTES {
        println!("{}", route.pattern);
    }
    let _ = routes::registry().expect("route registry");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_registry_renders_static_dynamic_and_fallback_pages() {
        let registry = routes::registry().unwrap();
        for (path, expected) in [
            ("/", "Files become routes."),
            ("/about", "A navigation. Not a reload."),
            ("/blog/new", "Static wins."),
            ("/blog/hello%20rex", "hello rex"),
            ("/docs/a/b", "a/b"),
            ("/files", "optional catch-all"),
            ("/pricing", "Route groups."),
            ("/missing", "404"),
        ] {
            let html = rex::render_to_string(
                &registry
                    .render(RouteContext {
                        pathname: path.into(),
                        ..Default::default()
                    })
                    .unwrap(),
            )
            .unwrap();
            assert!(html.contains(expected), "{path}: {html}");
        }
    }
    #[test]
    fn manifest_and_registry_are_generated_from_the_same_files() {
        assert_eq!(routes::ROUTES.len(), 13);
        let manifest = include_str!(concat!(env!("OUT_DIR"), "/rex-routes.json"));
        assert!(manifest.contains("blog/[slug]/page.rs"));
        assert!(manifest.contains("(marketing)/pricing/page.rs"));
    }
}
