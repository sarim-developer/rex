//! REX route matching and registry; History API bindings exist only on WASM.
use rex_vdom::VNode;
use std::collections::{BTreeMap, BTreeSet};
mod layout;
pub use layout::{
    HydrationState, LayoutContext, LayoutDefinition, LayoutError, LayoutSession, LayoutState,
    PreparedRoute, SerializedLayout,
};

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::{use_router, BrowserRouter, RouterError, RouterHandle};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteError {
    InvalidPattern(String),
    Conflict(String),
    InvalidPath(String),
    InvalidLayout(String),
}
impl std::fmt::Display for RouteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "REX route error: {self:?}")
    }
}
impl std::error::Error for RouteError {}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Segment {
    Static(String),
    Param(String),
    CatchAll { name: String, optional: bool },
}
#[derive(Clone, Debug)]
pub struct RoutePattern {
    pub pattern: String,
    segments: Vec<Segment>,
}
fn valid_parameter(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
impl RoutePattern {
    pub fn parse(pattern: &str) -> Result<Self, RouteError> {
        if !pattern.starts_with('/')
            || pattern.contains(['#', '%'])
            || (pattern.len() > 1 && pattern.ends_with('/'))
            || pattern.contains("//")
        {
            return Err(RouteError::InvalidPattern(pattern.into()));
        }
        let mut names = BTreeSet::new();
        let parts: Vec<_> = pattern
            .trim_start_matches('/')
            .split('/')
            .filter(|p| !p.is_empty())
            .collect();
        let mut segments = vec![];
        for (i, part) in parts.iter().enumerate() {
            let segment = if let Some(name) = part.strip_prefix(':') {
                if !valid_parameter(name) || !names.insert(name.to_owned()) {
                    return Err(RouteError::InvalidPattern(pattern.into()));
                }
                Segment::Param(name.into())
            } else if let Some(name) = part.strip_prefix('*') {
                let (name, optional) = name.strip_suffix('?').map_or((name, false), |n| (n, true));
                if i + 1 != parts.len() || !valid_parameter(name) || !names.insert(name.to_owned())
                {
                    return Err(RouteError::InvalidPattern(pattern.into()));
                }
                Segment::CatchAll {
                    name: name.into(),
                    optional,
                }
            } else {
                if part.contains([':', '*', '?', '[', ']', '(', ')']) || matches!(*part, "." | "..")
                {
                    return Err(RouteError::InvalidPattern(pattern.into()));
                }
                Segment::Static((*part).into())
            };
            segments.push(segment);
        }
        Ok(Self {
            pattern: pattern.into(),
            segments,
        })
    }
    pub(crate) fn parameter_names(&self) -> Vec<&str> {
        self.segments
            .iter()
            .filter_map(|s| match s {
                Segment::Param(name) | Segment::CatchAll { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect()
    }
    fn shape(&self) -> Vec<String> {
        self.segments
            .iter()
            .map(|s| match s {
                Segment::Static(s) => format!("={s}"),
                Segment::Param(_) => ":".into(),
                Segment::CatchAll { .. } => "*".into(),
            })
            .collect()
    }
    fn rank(&self) -> Vec<u8> {
        let mut rank = self
            .segments
            .iter()
            .map(|s| match s {
                Segment::Static(_) => 0,
                Segment::Param(_) => 1,
                Segment::CatchAll { .. } => 3,
            })
            .collect::<Vec<_>>();
        rank.push(2);
        rank
    }
    fn matches(&self, parts: &[String]) -> Option<BTreeMap<String, String>> {
        let mut params = BTreeMap::new();
        let mut index = 0;
        for segment in &self.segments {
            match segment {
                Segment::Static(value) => {
                    if parts.get(index) != Some(value) {
                        return None;
                    }
                    index += 1;
                }
                Segment::Param(name) => {
                    params.insert(name.clone(), parts.get(index)?.clone());
                    index += 1;
                }
                Segment::CatchAll { name, optional } => {
                    if !optional && index == parts.len() {
                        return None;
                    }
                    params.insert(name.clone(), parts[index..].join("/"));
                    index = parts.len();
                }
            }
        }
        (index == parts.len()).then_some(params)
    }
}

/// Strict percent decoding per segment: encoded slashes stay inside a parameter value.
pub fn decode_segment(value: &str) -> Result<String, RouteError> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let digit = |b: u8| (b as char).to_digit(16).map(|x| x as u8);
            let high = bytes.get(i + 1).and_then(|b| digit(*b));
            let low = bytes.get(i + 2).and_then(|b| digit(*b));
            let (Some(high), Some(low)) = (high, low) else {
                return Err(RouteError::InvalidPath(value.into()));
            };
            decoded.push(high * 16 + low);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    let result = String::from_utf8(decoded).map_err(|_| RouteError::InvalidPath(value.into()))?;
    if result.contains('\0') {
        return Err(RouteError::InvalidPath(value.into()));
    }
    Ok(result)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteMatch {
    pub index: usize,
    pub params: BTreeMap<String, String>,
}
#[derive(Clone, Debug)]
pub struct RouteSet {
    patterns: Vec<RoutePattern>,
    order: Vec<usize>,
}
impl RouteSet {
    pub fn new(patterns: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Self, RouteError> {
        let patterns = patterns
            .into_iter()
            .map(|p| RoutePattern::parse(p.as_ref()))
            .collect::<Result<Vec<_>, _>>()?;
        let mut shapes = BTreeMap::new();
        for p in &patterns {
            if let Some(previous) = shapes.insert(p.shape(), p.pattern.clone()) {
                return Err(RouteError::Conflict(format!(
                    "{previous} and {}",
                    p.pattern
                )));
            }
        }
        let mut order = (0..patterns.len()).collect::<Vec<_>>();
        order.sort_by_key(|i| patterns[*i].rank());
        Ok(Self { patterns, order })
    }
    pub fn resolve(&self, pathname: &str) -> Result<Option<RouteMatch>, RouteError> {
        if !pathname.starts_with('/') || pathname.contains(['?', '#']) || pathname.contains("//") {
            return Err(RouteError::InvalidPath(pathname.into()));
        }
        let parts = pathname
            .trim_matches('/')
            .split('/')
            .filter(|p| !p.is_empty())
            .map(decode_segment)
            .collect::<Result<Vec<_>, _>>()?;
        for i in &self.order {
            if let Some(params) = self.patterns[*i].matches(&parts) {
                return Ok(Some(RouteMatch { index: *i, params }));
            }
        }
        Ok(None)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RouteContext {
    pub pathname: String,
    /// Raw search string including `?`, when present.
    pub search: String,
    /// Raw fragment including `#`, when present.
    pub hash: String,
    pub pattern: Option<String>,
    pub params: BTreeMap<String, String>,
    pub layouts: Vec<LayoutContext>,
}
impl RouteContext {
    pub fn layout(&self, id: &str) -> Option<LayoutContext> {
        self.layouts
            .iter()
            .find(|ctx| ctx.name() == Some(id))
            .cloned()
    }
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(String::as_str)
    }
}

pub struct RouteDefinition {
    pub pattern: &'static str,
    pub render: fn(RouteContext) -> VNode,
}
struct ResolvedRoute {
    context: RouteContext,
    renderer: fn(RouteContext) -> VNode,
    layouts: &'static [LayoutDefinition],
}
pub struct RouteRegistry {
    definitions: &'static [RouteDefinition],
    matcher: RouteSet,
    fallback: fn(RouteContext) -> VNode,
    chains: &'static [&'static [LayoutDefinition]],
    fallback_layouts: &'static [LayoutDefinition],
}
impl RouteRegistry {
    pub fn new(
        definitions: &'static [RouteDefinition],
        fallback: fn(RouteContext) -> VNode,
    ) -> Result<Self, RouteError> {
        Ok(Self {
            definitions,
            matcher: RouteSet::new(definitions.iter().map(|d| d.pattern))?,
            fallback,
            chains: &[],
            fallback_layouts: &[],
        })
    }
    pub fn with_layouts(
        definitions: &'static [RouteDefinition],
        fallback: fn(RouteContext) -> VNode,
        chains: &'static [&'static [LayoutDefinition]],
        fallback_layouts: &'static [LayoutDefinition],
    ) -> Result<Self, RouteError> {
        if chains.len() != definitions.len() {
            return Err(RouteError::InvalidLayout(
                "layout chain count must match routes".into(),
            ));
        }
        for chain in chains
            .iter()
            .copied()
            .chain(std::iter::once(fallback_layouts))
        {
            let mut ids = BTreeSet::new();
            for layout in chain {
                RoutePattern::parse(layout.pattern)?;
                if !ids.insert(layout.id) {
                    return Err(RouteError::InvalidLayout(format!(
                        "duplicate layout {}",
                        layout.id
                    )));
                }
            }
        }
        let mut registry = Self::new(definitions, fallback)?;
        registry.chains = chains;
        registry.fallback_layouts = fallback_layouts;
        Ok(registry)
    }
    fn resolve(&self, mut context: RouteContext) -> Result<ResolvedRoute, RouteError> {
        context.layouts.clear();
        if let Some(found) = self.matcher.resolve(&context.pathname)? {
            let definition = &self.definitions[found.index];
            context.params = found.params;
            context.pattern = Some(definition.pattern.into());
            Ok(ResolvedRoute {
                context,
                renderer: definition.render,
                layouts: self.chains.get(found.index).copied().unwrap_or(&[]),
            })
        } else {
            context.params.clear();
            context.pattern = None;
            Ok(ResolvedRoute {
                context,
                renderer: self.fallback,
                layouts: self.fallback_layouts,
            })
        }
    }
    /// One-shot native rendering. Browser routing uses a retained LayoutSession instead.
    pub fn prepare(&self, context: RouteContext) -> Result<(RouteContext, VNode), RouteError> {
        let prepared = LayoutSession::new().prepare(self, context)?;
        Ok((prepared.context.clone(), prepared.tree.clone()))
    }
    pub fn render(&self, context: RouteContext) -> Result<VNode, RouteError> {
        self.prepare(context).map(|(_, node)| node)
    }
}

#[allow(non_snake_case)]
pub fn Link(href: String, children: VNode) -> VNode {
    rex_vdom::VElement::new("a")
        .attr("href", href)
        .child(children)
        .build()
}
pub struct Link {
    _private: (),
}
pub struct LinkProps {
    pub href: String,
    pub children: VNode,
}
impl rex_core::Component for Link {
    type Props = LinkProps;
    fn render(props: Self::Props) -> VNode {
        Link(props.href, props.children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precedence_static_dynamic_catch_all_and_root() {
        let set = RouteSet::new(["/*rest?", "/:id", "/blog/:slug", "/blog/new", "/"]).unwrap();
        assert_eq!(set.resolve("/").unwrap().unwrap().index, 4);
        assert_eq!(set.resolve("/blog/new").unwrap().unwrap().index, 3);
        assert_eq!(
            set.resolve("/blog/test/").unwrap().unwrap().params["slug"],
            "test"
        );
        assert_eq!(set.resolve("/person").unwrap().unwrap().index, 1);
        assert_eq!(
            set.resolve("/many/segments").unwrap().unwrap().params["rest"],
            "many/segments"
        );
    }
    #[test]
    fn optional_and_required_catch_alls() {
        let required = RouteSet::new(["/docs/*path"]).unwrap();
        assert!(required.resolve("/docs").unwrap().is_none());
        assert_eq!(
            required.resolve("/docs/a/b").unwrap().unwrap().params["path"],
            "a/b"
        );
        let optional = RouteSet::new(["/docs/*path?"]).unwrap();
        assert_eq!(
            optional.resolve("/docs").unwrap().unwrap().params["path"],
            ""
        );
    }
    #[test]
    fn rejects_conflicts_and_invalid_patterns() {
        for patterns in [
            vec!["/", "/"],
            vec!["/:id", "/:name"],
            vec!["/*a", "/*b?"],
            vec!["/blog/:slug", "/blog/:id"],
        ] {
            assert!(RouteSet::new(patterns).is_err());
        }
        for pattern in [
            "relative",
            "/a//b",
            "/:id/:id",
            "/*rest/later",
            "/:bad-name",
            "/a/",
            "/a?b",
            "/.",
        ] {
            assert!(RoutePattern::parse(pattern).is_err(), "{pattern}");
        }
    }
    #[test]
    fn decodes_unicode_and_encoded_delimiters_without_changing_segments() {
        let set = RouteSet::new(["/blog/:slug"]).unwrap();
        for (path, value) in [
            ("/blog/hello%20rex", "hello rex"),
            ("/blog/%E2%9C%93", "✓"),
            ("/blog/a%2Fb", "a/b"),
            ("/blog/a+b", "a+b"),
        ] {
            assert_eq!(set.resolve(path).unwrap().unwrap().params["slug"], value);
        }
        for path in [
            "/blog/%",
            "/blog/%GG",
            "/blog/%FF",
            "/blog/%00",
            "/blog/a?x",
            "//blog/a",
        ] {
            assert!(set.resolve(path).is_err());
        }
        assert!(set.resolve("/blog").unwrap().is_none());
    }
    #[test]
    fn registry_invokes_pages_with_context_and_fallback() {
        static ROUTES: &[RouteDefinition] = &[RouteDefinition {
            pattern: "/blog/:slug",
            render: |ctx| VNode::text(format!("{}{}", ctx.param("slug").unwrap(), ctx.search)),
        }];
        let registry =
            RouteRegistry::new(ROUTES, |ctx| VNode::text(format!("404 {}", ctx.pathname))).unwrap();
        let page = registry
            .render(RouteContext {
                pathname: "/blog/a".into(),
                search: "?q=1".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page.children()[0], VNode::text("a?q=1"));
        let missing = registry
            .render(RouteContext {
                pathname: "/missing".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(missing.children()[0], VNode::text("404 /missing"));
    }
}
