//! Small, strict HTML-like parser. Unsupported syntax produces compile errors.
use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens};
use quote::{format_ident, quote};
use std::collections::BTreeSet;
use syn::{
    braced,
    ext::IdentExt,
    parse::{Parse, ParseStream},
    parse_macro_input, Error, Expr, FnArg, Ident, ItemFn, Lit, Pat, Path, Result, Token,
};

#[proc_macro_attribute]
pub fn component(args: TokenStream, input: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(Span::call_site(), "#[component] does not take arguments")
            .to_compile_error()
            .into();
    }
    expand_component(parse_macro_input!(input as ItemFn))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
/// A file route exports Page, with zero props or a single named route context.
#[proc_macro_attribute]
pub fn page(args: TokenStream, input: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(Span::call_site(), "#[page] takes no arguments")
            .to_compile_error()
            .into();
    }
    let function = parse_macro_input!(input as ItemFn);
    let valid = function.sig.ident == "Page"
        && (function.sig.inputs.is_empty()
            || (function.sig.inputs.len() == 1
                && matches!(&function.sig.inputs[0],FnArg::Typed(arg) if matches!(arg.pat.as_ref(),Pat::Ident(p) if p.ident=="route"))));
    if !valid {
        return Error::new_spanned(
            &function.sig,
            "#[page] requires fn Page() or fn Page(route: RouteContext)",
        )
        .to_compile_error()
        .into();
    }
    expand_component(function)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
#[proc_macro_attribute]
pub fn layout(args: TokenStream, input: TokenStream) -> TokenStream {
    if !args.is_empty() {
        return Error::new(Span::call_site(), "#[layout] takes no arguments")
            .to_compile_error()
            .into();
    }
    let function = parse_macro_input!(input as ItemFn);
    let mut names = BTreeSet::new();
    let named = function.sig.inputs.iter().all(|arg| {
        if let FnArg::Typed(arg) = arg {
            if let Pat::Ident(p) = arg.pat.as_ref() {
                names.insert(p.ident.to_string());
                true
            } else {
                false
            }
        } else {
            false
        }
    });
    if function.sig.ident != "Layout"
        || !named
        || !names.contains("children")
        || names
            .iter()
            .any(|name| !matches!(name.as_str(), "children" | "layout"))
        || names.len() != function.sig.inputs.len()
    {
        return Error::new_spanned(
            &function.sig,
            "#[layout] requires fn Layout(children: Element, optional layout: LayoutContext)",
        )
        .to_compile_error()
        .into();
    }
    expand_component(function)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
fn expand_component(function: ItemFn) -> Result<Tokens> {
    let sig = &function.sig;
    if sig.asyncness.is_some()
        || sig.constness.is_some()
        || sig.unsafety.is_some()
        || sig.abi.is_some()
        || !sig.generics.params.is_empty()
        || sig.generics.where_clause.is_some()
        || sig.variadic.is_some()
    {
        return Err(Error::new_spanned(
            sig,
            "components must be safe, synchronous functions without generics or an extern ABI",
        ));
    }
    if matches!(sig.output, syn::ReturnType::Default) {
        return Err(Error::new_spanned(sig, "a component must return Element"));
    }
    let name = &sig.ident;
    if !name.to_string().starts_with(char::is_uppercase) {
        return Err(Error::new_spanned(
            name,
            "component names must begin with an uppercase letter",
        ));
    }
    let props = format_ident!("{}Props", name);
    let vis = &function.vis;
    let mut fields = vec![];
    let mut values = vec![];
    for argument in &sig.inputs {
        let FnArg::Typed(argument) = argument else {
            return Err(Error::new_spanned(
                argument,
                "component methods cannot take self",
            ));
        };
        let Pat::Ident(pattern) = &*argument.pat else {
            return Err(Error::new_spanned(
                &argument.pat,
                "component properties must be named parameters",
            ));
        };
        if pattern.by_ref.is_some() || pattern.subpat.is_some() {
            return Err(Error::new_spanned(
                pattern,
                "destructured and ref properties are not supported",
            ));
        }
        let field = &pattern.ident;
        let ty = &argument.ty;
        fields.push(quote! { pub #field: #ty });
        values.push(quote! { props.#field });
    }
    Ok(quote! {
        #[allow(non_snake_case)] #function
        #vis struct #name { _rex_private: () }
        #vis struct #props { #(#fields,)* }
        impl ::rex::Component for #name {
            type Props = #props;
            fn render(props: Self::Props) -> ::rex::Element { #name(#(#values),*) }
        }
    })
}

#[proc_macro]
pub fn view(input: TokenStream) -> TokenStream {
    let view = parse_macro_input!(input as View);
    view.expand().into()
}
struct View(Vec<Node>);
impl Parse for View {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut nodes = vec![];
        while !input.is_empty() {
            nodes.push(input.parse()?);
        }
        Ok(Self(nodes))
    }
}
impl View {
    fn expand(&self) -> Tokens {
        let children: Vec<_> = self.0.iter().map(Node::expand).collect();
        if children.len() == 1 {
            children[0].clone()
        } else {
            quote! { ::rex::vdom::VNode::fragment(vec![#(#children),*]) }
        }
    }
}
struct Name {
    path: Path,
    text: String,
    component: bool,
}
impl Parse for Name {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let first = input.call(Ident::parse_any)?;
        let mut text = first.to_string();
        let mut path: Path = syn::parse_quote!(#first);
        while input.peek(Token![::]) {
            input.parse::<Token![::]>()?;
            let segment = input.call(Ident::parse_any)?;
            text.push_str("::");
            text.push_str(&segment.to_string());
            path.segments.push(syn::PathSegment::from(segment));
        }
        let component = path
            .segments
            .last()
            .unwrap()
            .ident
            .to_string()
            .starts_with(char::is_uppercase);
        while input.peek(Token![-]) {
            if component || path.segments.len() != 1 {
                return Err(input.error("hyphens are only supported in HTML tag names"));
            }
            input.parse::<Token![-]>()?;
            let part = input.call(Ident::parse_any)?;
            text.push('-');
            text.push_str(&part.to_string());
        }
        if !component && path.segments.len() > 1 {
            return Err(Error::new_spanned(
                &path,
                "component paths must end with an uppercase component name",
            ));
        }
        Ok(Self {
            path,
            text,
            component,
        })
    }
}
struct Attribute {
    name: String,
    ident: Option<Ident>,
    value: Expr,
}
struct Tag {
    name: Name,
    attrs: Vec<Attribute>,
    children: View,
}
enum Node {
    Tag(Tag),
    Fragment(View),
    Expression(Expr),
    Literal(Lit),
}
fn closing(input: ParseStream<'_>) -> bool {
    let fork = input.fork();
    fork.parse::<Token![<]>().is_ok() && fork.peek(Token![/])
}
impl Parse for Node {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        if input.peek(syn::token::Brace) {
            let content;
            braced!(content in input);
            let expression: Expr = content.parse()?;
            if !content.is_empty() {
                return Err(content.error("expected a single expression"));
            }
            return Ok(Self::Expression(expression));
        }
        if input.peek(Lit) {
            return Ok(Self::Literal(input.parse()?));
        }
        if !input.peek(Token![<]) {
            return Err(input.error("expected an HTML tag, literal, or {expression}"));
        }
        input.parse::<Token![<]>()?;
        if input.peek(Token![>]) {
            input.parse::<Token![>]>()?;
            let children = parse_children(input)?;
            input.parse::<Token![<]>()?;
            input.parse::<Token![/]>()?;
            input.parse::<Token![>]>()?;
            return Ok(Self::Fragment(children));
        }
        let name: Name = input.parse()?;
        let mut attrs = vec![];
        let mut seen = BTreeSet::new();
        while !input.peek(Token![>]) && !input.peek(Token![/]) {
            let attr = input.call(Ident::parse_any)?;
            let mut attr_name = attr.to_string();
            while input.peek(Token![-]) || (input.peek(Token![:]) && !input.peek(Token![::])) {
                if input.peek(Token![-]) {
                    input.parse::<Token![-]>()?;
                    attr_name.push('-');
                } else {
                    input.parse::<Token![:]>()?;
                    attr_name.push(':');
                }
                attr_name.push_str(&input.call(Ident::parse_any)?.to_string());
            }
            if name.component && attr_name.starts_with("on:") {
                return Err(Error::new_spanned(attr, "bind events to HTML elements; pass component callbacks through named Rust properties"));
            }
            if !seen.insert(attr_name.clone()) {
                return Err(Error::new_spanned(attr, "duplicate attribute/property"));
            }
            let value = if input.peek(Token![=]) {
                input.parse::<Token![=]>()?;
                if input.peek(syn::token::Brace) {
                    let content;
                    braced!(content in input);
                    let value: Expr = content.parse()?;
                    if !content.is_empty() {
                        return Err(content.error("expected a single attribute expression"));
                    }
                    value
                } else if input.peek(Lit) {
                    let lit: Lit = input.parse()?;
                    syn::parse_quote!(#lit)
                } else if attr_name.starts_with("on:") && input.peek(Ident) {
                    let handler: Path = input.parse()?;
                    syn::parse_quote!(#handler)
                } else {
                    return Err(input.error("wrap dynamic attribute values and event closures in braces: name={expression}"));
                }
            } else {
                syn::parse_quote!(true)
            };
            let ident = if attr == attr_name { Some(attr) } else { None };
            if name.component && ident.is_none() {
                return Err(input.error("component property names must be Rust identifiers"));
            }
            attrs.push(Attribute {
                name: attr_name,
                ident,
                value,
            });
        }
        let children = if input.peek(Token![/]) {
            input.parse::<Token![/]>()?;
            input.parse::<Token![>]>()?;
            View(vec![])
        } else {
            input.parse::<Token![>]>()?;
            let children = parse_children(input)?;
            input.parse::<Token![<]>()?;
            input.parse::<Token![/]>()?;
            let close: Name = input.parse()?;
            if close.text != name.text {
                return Err(Error::new_spanned(
                    close.path,
                    format!("expected closing tag </{}>", name.text),
                ));
            }
            input.parse::<Token![>]>()?;
            children
        };
        if name.component && !children.0.is_empty() && seen.contains("children") {
            return Err(Error::new_spanned(
                &name.path,
                "provide children as a property or nested content, not both",
            ));
        }
        Ok(Self::Tag(Tag {
            name,
            attrs,
            children,
        }))
    }
}
fn parse_children(input: ParseStream<'_>) -> Result<View> {
    let mut nodes = vec![];
    while !closing(input) {
        if input.is_empty() {
            return Err(input.error("unclosed tag or fragment"));
        }
        nodes.push(input.parse()?);
    }
    Ok(View(nodes))
}
impl Node {
    fn expand(&self) -> Tokens {
        match self {
            Self::Expression(expression) => {
                quote! { ::rex::vdom::IntoVNode::into_vnode(#expression) }
            }
            Self::Literal(literal) => quote! { ::rex::vdom::VNode::text(#literal) },
            Self::Fragment(children) => {
                let children: Vec<_> = children.0.iter().map(Node::expand).collect();
                quote! { ::rex::vdom::VNode::fragment(vec![#(#children),*]) }
            }
            Self::Tag(tag) => tag.expand(),
        }
    }
}
impl Tag {
    fn expand(&self) -> Tokens {
        let key = self
            .attrs
            .iter()
            .find(|a| a.name == "key")
            .map(|a| &a.value);
        let mut node = if self.name.component {
            let name = &self.name.path;
            let mut props = name.clone();
            let last = props.segments.last_mut().unwrap();
            last.ident = format_ident!("{}Props", last.ident);
            let fields = self.attrs.iter().filter(|a| a.name != "key").map(|a| {
                let field = a.ident.as_ref().unwrap();
                let value = &a.value;
                quote! { #field: ::core::convert::Into::into(#value) }
            });
            let children = if self.children.0.is_empty() {
                quote! {}
            } else {
                let view = self.children.expand();
                quote! { children: #view, }
            };
            quote! { ::rex::render_component::<#name>(#props { #(#fields,)* #children }) }
        } else {
            let name = &self.name.text;
            let attributes = self.attrs.iter().filter(|a| a.name != "key").map(|a| {
                let value = &a.value;
                if let Some(name) = a.name.strip_prefix("on:") {
                    quote! { .on(#name, #value) }
                } else if let Some(name) = a.name.strip_prefix("prop:") {
                    quote! { .property(#name, ::core::convert::Into::into(#value)) }
                } else {
                    let name = &a.name;
                    quote! { .attribute(#name, #value) }
                }
            });
            let children = self.children.0.iter().map(|n| {
                let node = n.expand();
                quote! { .child(#node) }
            });
            quote! { ::rex::vdom::VElement::new(#name) #(#attributes)* #(#children)* .build() }
        };
        if let Some(key) = key {
            node = quote! { (#node).with_key(#key) };
        }
        node
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_malformed_markup() {
        for source in [
            "<div></span>",
            "<><div></>",
            "<p>",
            "<div class=\"a\" class=\"b\" />",
            "<p>{let x = 1;}</p>",
            "<p>unquoted text</p>",
            "<input value=count />",
            "<Button on:click={handler} />",
            "<Greeting first-name=\"x\" />",
            "<Panel children={x}>\"x\"</Panel>",
        ] {
            assert!(
                syn::parse_str::<View>(source).is_err(),
                "accepted: {source}"
            );
        }
    }
    #[test]
    fn rejects_unsupported_component_signatures() {
        for source in [
            "async fn A() -> Element {}",
            "fn A<T>() -> Element {}",
            "fn A((x, y): (u8, u8)) -> Element {}",
            "fn lower() -> Element {}",
            "fn A() {}",
        ] {
            let function: ItemFn = syn::parse_str(source).unwrap();
            assert!(expand_component(function).is_err(), "accepted: {source}");
        }
    }
}
