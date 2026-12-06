//! Build-time file discovery and deterministic route registry generation.
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct BuildError(String);
impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for BuildError {}
impl From<std::io::Error> for BuildError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct DiscoveredRoute {
    pub pattern: String,
    pub source: String,
    pub receives_context: bool,
    pub layouts: Vec<String>,
}
pub struct GeneratedRoutes {
    pub routes: Vec<DiscoveredRoute>,
    pub rust: String,
    pub manifest: String,
}
fn scan(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), BuildError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            return Err(BuildError(format!(
                "symlink not allowed inside app: {}",
                entry.path().display()
            )));
        }
        if kind.is_dir() {
            scan(&entry.path(), files)?;
        } else if entry.file_name() == "page.rs" || entry.file_name() == "layout.rs" {
            files.push(entry.path());
        }
    }
    Ok(())
}
fn pattern(path: &Path) -> Result<String, BuildError> {
    let mut segments = vec![];
    for part in path.iter() {
        let part = part
            .to_str()
            .ok_or_else(|| BuildError("non-UTF8 route directory".into()))?;
        let segment = if part.starts_with('(') && part.ends_with(')') && part.len() > 2 {
            if part[1..part.len() - 1].contains(['(', ')', '[', ']']) {
                return Err(BuildError(format!("invalid route group {part}")));
            }
            continue;
        } else if let Some(inner) = part
            .strip_prefix("[[...")
            .and_then(|s| s.strip_suffix("]]"))
        {
            format!("*{inner}?")
        } else if let Some(inner) = part.strip_prefix("[...").and_then(|s| s.strip_suffix(']')) {
            format!("*{inner}")
        } else if let Some(inner) = part.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            format!(":{inner}")
        } else {
            part.into()
        };
        segments.push(segment);
    }
    let pattern = format!("/{}", segments.join("/"));
    rex_router::RoutePattern::parse(&pattern)
        .map_err(|e| BuildError(format!("{}: {e}", path.display())))?;
    Ok(pattern)
}
fn signature(file: &Path, name: &str, attribute: &str) -> Result<bool, BuildError> {
    let source = fs::read_to_string(file)?;
    let parsed =
        syn::parse_file(&source).map_err(|e| BuildError(format!("{}: {e}", file.display())))?;
    let function = parsed
        .items
        .iter()
        .find_map(|item| match item {
            syn::Item::Fn(f) if f.sig.ident == name => Some(f),
            _ => None,
        })
        .ok_or_else(|| {
            BuildError(format!(
                "{} must export #[{attribute}] pub fn {name}",
                file.display()
            ))
        })?;
    if !matches!(function.vis, syn::Visibility::Public(_))
        || !function.attrs.iter().any(|a| a.path().is_ident(attribute))
    {
        return Err(BuildError(format!(
            "{} must export #[{attribute}] pub fn {name}",
            file.display()
        )));
    }
    if function.sig.inputs.is_empty() {
        return Ok(false);
    }
    if function.sig.inputs.len() == 1 {
        if let syn::FnArg::Typed(arg) = &function.sig.inputs[0] {
            if let syn::Pat::Ident(arg) = arg.pat.as_ref() {
                if arg.ident == "route" && arg.subpat.is_none() && arg.by_ref.is_none() {
                    return Ok(true);
                }
            }
        }
    }
    Err(BuildError(format!(
        "{}: {name} accepts no props or a single route: RouteContext prop",
        file.display()
    )))
}
fn layout_signature(file: &Path) -> Result<bool, BuildError> {
    let parsed = syn::parse_file(&fs::read_to_string(file)?)
        .map_err(|e| BuildError(format!("{}: {e}", file.display())))?;
    let f = parsed
        .items
        .iter()
        .find_map(|i| match i {
            syn::Item::Fn(f) if f.sig.ident == "Layout" => Some(f),
            _ => None,
        })
        .ok_or_else(|| {
            BuildError(format!(
                "{} must export #[layout] pub fn Layout",
                file.display()
            ))
        })?;
    if !matches!(f.vis, syn::Visibility::Public(_))
        || !f.attrs.iter().any(|a| a.path().is_ident("layout"))
    {
        return Err(BuildError(format!(
            "{} must export #[layout] pub fn Layout",
            file.display()
        )));
    }
    let mut names = std::collections::BTreeSet::new();
    for arg in &f.sig.inputs {
        let syn::FnArg::Typed(arg) = arg else {
            return Err(BuildError("layout cannot take self".into()));
        };
        let syn::Pat::Ident(name) = arg.pat.as_ref() else {
            return Err(BuildError(
                "layout props must be named children and optional layout".into(),
            ));
        };
        names.insert(name.ident.to_string());
    }
    if !names.contains("children")
        || names
            .iter()
            .any(|name| !matches!(name.as_str(), "children" | "layout"))
        || names.len() != f.sig.inputs.len()
    {
        return Err(BuildError(format!(
            "{}: Layout requires children: Element and optional layout: LayoutContext",
            file.display()
        )));
    }
    Ok(names.contains("layout"))
}
/// Discover page.rs and layout.rs recursively; physical ancestry determines layout nesting.
pub fn generate(app_dir: &Path) -> Result<GeneratedRoutes, BuildError> {
    let root = fs::canonicalize(app_dir)?;
    if !root.is_dir() {
        return Err(BuildError("app path must be a directory".into()));
    }
    let mut all = vec![];
    scan(&root, &mut all)?;
    all.sort();
    let files = all
        .iter()
        .filter(|p| p.ends_with("page.rs"))
        .collect::<Vec<_>>();
    let layouts = all
        .iter()
        .filter(|p| p.ends_with("layout.rs"))
        .collect::<Vec<_>>();
    let relative = |file: &Path| {
        file.strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/")
    };
    let mut rust = String::from("// Generated by rex-build. Do not edit.\n");
    let mut definitions = vec![];
    for (i, file) in layouts.iter().enumerate() {
        let has_context = layout_signature(file)?;
        let props = if has_context {
            "children, layout"
        } else {
            "children"
        };
        let arg = if has_context { "layout" } else { "_layout" };
        let id = relative(file);
        let pattern = pattern(file.parent().unwrap().strip_prefix(&root).unwrap())?;
        rust.push_str(&format!("#[allow(dead_code)] #[path = {file:?}] mod layout_{i};\n#[allow(dead_code)] fn render_layout_{i}(children: ::rex::Element, {arg}: ::rex::router::LayoutContext) -> ::rex::Element {{ ::rex::render_component::<layout_{i}::Layout>(layout_{i}::LayoutProps {{ {props} }}) }}\n"));
        definitions.push(format!("::rex::router::LayoutDefinition {{ id: {id:?}, pattern: {pattern:?}, render: render_layout_{i} }}"));
    }
    let mut routes = vec![];
    let mut chains = vec![];
    for (i, file) in files.iter().enumerate() {
        let receives_context = signature(file, "Page", "page")?;
        let mut chain = layouts
            .iter()
            .enumerate()
            .filter(|(_, l)| file.parent().unwrap().starts_with(l.parent().unwrap()))
            .map(|(i, l)| (i, l.components().count()))
            .collect::<Vec<_>>();
        chain.sort_by_key(|(_, depth)| *depth);
        let layout_ids = chain.iter().map(|(id, _)| relative(layouts[*id])).collect();
        chains.push(
            chain
                .iter()
                .map(|(id, _)| definitions[*id].clone())
                .collect::<Vec<_>>(),
        );
        routes.push(DiscoveredRoute {
            pattern: pattern(file.parent().unwrap().strip_prefix(&root).unwrap())?,
            source: relative(file),
            receives_context,
            layouts: layout_ids,
        });
        rust.push_str(&format!("#[path = {file:?}] mod page_{i};\n"));
        let props = if receives_context { "route" } else { "" };
        let arg = if receives_context { "route" } else { "_route" };
        rust.push_str(&format!("fn render_{i}({arg}: ::rex::router::RouteContext) -> ::rex::Element {{ ::rex::render_component::<page_{i}::Page>(page_{i}::PageProps {{ {props} }}) }}\n"));
    }
    rex_router::RouteSet::new(routes.iter().map(|r| &r.pattern))
        .map_err(|e| BuildError(e.to_string()))?;
    let fallback = root.join("not-found.rs");
    if fallback.is_file() {
        let context = signature(&fallback, "NotFound", "component")?;
        let props = if context { "route" } else { "" };
        let arg = if context { "route" } else { "_route" };
        rust.push_str(&format!("#[path = {fallback:?}] mod not_found;\nfn fallback({arg}: ::rex::router::RouteContext) -> ::rex::Element {{ ::rex::render_component::<not_found::NotFound>(not_found::NotFoundProps {{ {props} }}) }}\n"));
    } else {
        rust.push_str("fn fallback(_route: ::rex::router::RouteContext) -> ::rex::Element { ::rex::vdom::VElement::new(\"main\").child(::rex::vdom::VElement::new(\"h1\").child(\"404\")).child(\"Page not found\").build() }\n");
    }
    rust.push_str("pub static ROUTES: &[::rex::router::RouteDefinition] = &[\n");
    for (i, route) in routes.iter().enumerate() {
        rust.push_str(&format!(
            "::rex::router::RouteDefinition {{ pattern: {:?}, render: render_{i} }},\n",
            route.pattern
        ));
    }
    rust.push_str("];\n");
    rust.push_str("pub static LAYOUT_CHAINS: &[&[::rex::router::LayoutDefinition]] = &[\n");
    for chain in chains {
        rust.push_str(&format!("&[{}],\n", chain.join(",")));
    }
    rust.push_str("];\n");
    let root_layout = layouts
        .iter()
        .position(|p| p.parent() == Some(root.as_path()))
        .map(|id| definitions[id].clone())
        .unwrap_or_default();
    rust.push_str(&format!(
        "pub static FALLBACK_LAYOUTS: &[::rex::router::LayoutDefinition] = &[{root_layout}];\n"
    ));
    rust.push_str("pub fn registry() -> Result<::rex::router::RouteRegistry, ::rex::router::RouteError> { ::rex::router::RouteRegistry::with_layouts(ROUTES, fallback, LAYOUT_CHAINS, FALLBACK_LAYOUTS) }\n");
    let manifest = serde_json::to_string_pretty(&routes).map_err(|e| BuildError(e.to_string()))?;
    Ok(GeneratedRoutes {
        routes,
        rust,
        manifest,
    })
}
/// Call from an application build.rs. Cargo watches the directory, including additions/removals.
pub fn cargo_routes(app_dir: impl AsRef<Path>) -> Result<(), BuildError> {
    let app_dir = app_dir.as_ref();
    println!("cargo:rerun-if-changed={}", app_dir.display());
    let generated = generate(app_dir)?;
    let out =
        PathBuf::from(std::env::var_os("OUT_DIR").ok_or_else(|| {
            BuildError("OUT_DIR is absent; call cargo_routes from build.rs".into())
        })?);
    fs::write(out.join("rex-routes.rs"), generated.rust)?;
    fs::write(out.join("rex-routes.json"), generated.manifest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Fixture(PathBuf);
    impl Fixture {
        fn new(paths: &[&str]) -> Self {
            static ID: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "rex-route-tests-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            let fixture = Self(dir);
            for p in paths {
                fixture.page(p);
            }
            fixture
        }
        fn page(&self, path: &str) {
            let file = self.0.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file,"use rex::prelude::*; #[page] pub fn Page(route: RouteContext) -> Element { view! {} }").unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn discovers_groups_dynamic_catch_all_and_writes_deterministic_manifest() {
        let fixture = Fixture::new(&[
            "page.rs",
            "about/page.rs",
            "blog/[slug]/page.rs",
            "(marketing)/pricing/page.rs",
            "docs/[...path]/page.rs",
            "files/[[...path]]/page.rs",
        ]);
        let output = generate(&fixture.0).unwrap();
        let patterns = output
            .routes
            .iter()
            .map(|r| r.pattern.as_str())
            .collect::<Vec<_>>();
        for pattern in [
            "/",
            "/about",
            "/blog/:slug",
            "/pricing",
            "/docs/*path",
            "/files/*path?",
        ] {
            assert!(patterns.contains(&pattern));
        }
        assert_eq!(output.rust, generate(&fixture.0).unwrap().rust);
        let manifest: serde_json::Value = serde_json::from_str(&output.manifest).unwrap();
        assert_eq!(manifest.as_array().unwrap().len(), 6);
    }
    #[test]
    fn additions_and_removals_are_rediscovered_without_manual_registration() {
        let fixture = Fixture::new(&["page.rs"]);
        assert_eq!(generate(&fixture.0).unwrap().routes.len(), 1);
        fixture.page("new/page.rs");
        assert_eq!(generate(&fixture.0).unwrap().routes.len(), 2);
        fs::remove_file(fixture.0.join("page.rs")).unwrap();
        assert_eq!(generate(&fixture.0).unwrap().routes[0].pattern, "/new");
    }
    #[test]
    fn conflicts_malformed_files_and_invalid_patterns_fail() {
        for paths in [
            vec!["blog/[id]/page.rs", "blog/[slug]/page.rs"],
            vec!["(one)/page.rs", "(two)/page.rs"],
            vec!["[...path]/nested/page.rs"],
            vec!["[bad-name]/page.rs"],
        ] {
            let fixture = Fixture::new(&paths);
            assert!(generate(&fixture.0).is_err());
        }
        let fixture = Fixture::new(&["page.rs"]);
        fs::write(fixture.0.join("page.rs"), "pub fn Other() {}").unwrap();
        assert!(generate(&fixture.0).is_err());
        fs::write(
            fixture.0.join("page.rs"),
            "#[page] pub fn Page(wrong: String)->Element {}",
        )
        .unwrap();
        assert!(generate(&fixture.0).is_err());
    }
    #[test]
    fn optional_context_and_custom_fallback_compile_into_registry() {
        let fixture = Fixture::new(&["page.rs"]);
        fs::write(
            fixture.0.join("page.rs"),
            "#[page] pub fn Page()->Element {view! {}}",
        )
        .unwrap();
        fs::write(
            fixture.0.join("not-found.rs"),
            "#[component] pub fn NotFound(route: RouteContext)->Element {view! {}}",
        )
        .unwrap();
        let output = generate(&fixture.0).unwrap();
        assert!(!output.routes[0].receives_context);
        assert!(output.rust.contains("not_found::NotFoundProps { route }"));
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn layout_discovery_follows_physical_ancestry_including_groups_and_dynamic_segments() {
        let root =
            std::env::temp_dir().join(format!("rex-layout-discovery-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for path in [
            "layout.rs",
            "dashboard/layout.rs",
            "dashboard/users/[id]/layout.rs",
            "(group)/layout.rs",
        ] {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file,"#[layout] pub fn Layout(children: Element, layout: LayoutContext)->Element {children}").unwrap();
        }
        for path in ["dashboard/users/[id]/page.rs", "(group)/pricing/page.rs"] {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "#[page] pub fn Page()->Element {view! {}}").unwrap();
        }
        let generated = generate(&root).unwrap();
        let user = generated
            .routes
            .iter()
            .find(|r| r.pattern == "/dashboard/users/:id")
            .unwrap();
        assert_eq!(
            user.layouts,
            [
                "layout.rs",
                "dashboard/layout.rs",
                "dashboard/users/[id]/layout.rs"
            ]
        );
        let group = generated
            .routes
            .iter()
            .find(|r| r.pattern == "/pricing")
            .unwrap();
        assert_eq!(group.layouts, ["layout.rs", "(group)/layout.rs"]);
        assert!(generated.rust.contains("pattern: \"/dashboard/users/:id\""));
        assert!(generated.rust.contains("FALLBACK_LAYOUTS"));
        fs::write(
            root.join("dashboard/layout.rs"),
            "#[layout] pub fn Layout(wrong: Element)->Element {wrong}",
        )
        .unwrap();
        assert!(generate(&root).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
