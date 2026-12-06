//! Deterministic HTML serialization. HTTP serving and hydration are separate milestones.
use rex_vdom::{PropertyValue, VNode};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    InvalidTag(String),
    InvalidAttribute(String),
    VoidChildren(String),
    RawTextElement(String),
    UnsupportedProperty { tag: String, name: String },
}
impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HTML serialization error: {self:?}")
    }
}
impl std::error::Error for RenderError {}

pub fn render_to_string(node: &VNode) -> Result<String, RenderError> {
    let mut output = String::new();
    write_node(node, &mut output, false)?;
    Ok(output)
}
/// HTML protocol consumed by rex-dom::Mount::hydrate. Text boundaries preserve empty/adjacent text.
pub fn render_hydratable(node: &VNode) -> Result<String, RenderError> {
    let mut output = String::new();
    write_node(node, &mut output, true)?;
    Ok(output)
}
/// Attributes emitted by HTML serialization, including initial form-property values.
pub fn html_attributes(
    element: &rex_vdom::VElement,
) -> Result<std::collections::BTreeMap<String, String>, RenderError> {
    let mut attributes = element.attributes.clone();
    for (name, value) in &element.properties {
        match (
            element.tag.to_ascii_lowercase().as_str(),
            name.as_str(),
            value,
        ) {
            ("input" | "button" | "option", "value", PropertyValue::Text(value)) => {
                attributes.insert(name.clone(), value.clone());
            }
            ("textarea", "value", PropertyValue::Text(_)) => {}
            ("input", "checked", PropertyValue::Bool(value))
            | ("option", "selected", PropertyValue::Bool(value))
            | ("select", "multiple", PropertyValue::Bool(value))
            | (
                "button" | "input" | "select" | "textarea" | "option" | "optgroup" | "fieldset",
                "disabled",
                PropertyValue::Bool(value),
            ) => {
                if *value {
                    attributes.insert(name.clone(), String::new());
                } else {
                    attributes.remove(name);
                }
            }
            _ => {
                return Err(RenderError::UnsupportedProperty {
                    tag: element.tag.clone(),
                    name: name.clone(),
                })
            }
        }
    }
    for name in attributes.keys() {
        if !valid_name(name) || name.to_ascii_lowercase().starts_with("on") {
            return Err(RenderError::InvalidAttribute(name.clone()));
        }
    }
    Ok(attributes)
}
fn escape(value: &str, output: &mut String) {
    for c in value.chars() {
        match c {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            _ => output.push(c),
        }
    }
}
fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
}
fn write_node(node: &VNode, output: &mut String, hydration: bool) -> Result<(), RenderError> {
    match node {
        VNode::Text(text) => {
            if hydration {
                output.push_str("<!--rex:text-->");
            }
            escape(text, output);
            if hydration {
                output.push_str("<!--rex:endtext-->");
            }
        }
        VNode::Fragment { children, .. } => {
            if hydration {
                output.push_str("<!--rex:start-->");
            }
            for child in children {
                write_node(child, output, hydration)?;
            }
            if hydration {
                output.push_str("<!--rex:end-->");
            }
        }
        VNode::Component(component) => {
            if hydration {
                output.push_str("<!--rex:start-->");
            }
            write_node(&component.rendered, output, hydration)?;
            if hydration {
                output.push_str("<!--rex:end-->");
            }
        }
        VNode::Element(element) => {
            let tag = &element.tag;
            if !valid_name(tag) {
                return Err(RenderError::InvalidTag(tag.clone()));
            }
            let lower = tag.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "script" | "style" | "xmp" | "iframe" | "noembed" | "noframes" | "plaintext"
            ) {
                return Err(RenderError::RawTextElement(tag.clone()));
            }
            let void = matches!(
                lower.as_str(),
                "area"
                    | "base"
                    | "br"
                    | "col"
                    | "embed"
                    | "hr"
                    | "img"
                    | "input"
                    | "link"
                    | "meta"
                    | "param"
                    | "source"
                    | "track"
                    | "wbr"
            );
            if void && !element.children.is_empty() {
                return Err(RenderError::VoidChildren(tag.clone()));
            }
            let attributes = html_attributes(element)?;
            output.push('<');
            output.push_str(tag);
            for (name, value) in attributes {
                if !valid_name(&name) || name.to_ascii_lowercase().starts_with("on") {
                    return Err(RenderError::InvalidAttribute(name));
                }
                output.push(' ');
                output.push_str(&name);
                output.push_str("=\"");
                escape(&value, output);
                output.push('"');
            }
            output.push('>');
            if !void {
                if lower == "textarea" {
                    let text = match element.children.as_slice() {
                        [] => "",
                        [VNode::Text(text)] => text.as_str(),
                        _ => {
                            return Err(RenderError::RawTextElement(
                                "textarea requires zero or one text child".into(),
                            ))
                        }
                    };
                    let value = match element.properties.get("value") {
                        Some(PropertyValue::Text(value)) => value.as_str(),
                        _ => text,
                    };
                    // HTML strips the first textarea newline; double it to preserve source text.
                    if value.starts_with('\n') {
                        output.push('\n');
                    }
                    escape(value, output);
                } else {
                    for child in &element.children {
                        write_node(child, output, hydration)?;
                    }
                }
                output.push_str("</");
                output.push_str(tag);
                output.push('>');
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rex_vdom::{VComponent, VElement};
    #[test]
    fn escapes_text_and_attributes_deterministically() {
        let node = VElement::new("p")
            .attr("title", "\"<&'")
            .attr("class", "greeting")
            .child("<script>&\"'")
            .build();
        assert_eq!(render_to_string(&node).unwrap(), "<p class=\"greeting\" title=\"&quot;&lt;&amp;&#39;\">&lt;script&gt;&amp;&quot;&#39;</p>");
    }
    #[test]
    fn serializes_components_fragments_and_form_properties() {
        let input = VElement::new("input")
            .property("value", "<hello>".into())
            .property("checked", true.into())
            .build()
            .with_key("field");
        let tree = VNode::Component(VComponent {
            identity: "test::Input",
            key: None,
            rendered: Box::new(VNode::fragment([input, VNode::text("tail")])),
        });
        assert_eq!(
            render_to_string(&tree).unwrap(),
            "<input checked=\"\" value=\"&lt;hello&gt;\">tail"
        );
    }
    #[test]
    fn rejects_invalid_names_void_children_raw_text_and_unsupported_properties() {
        for node in [
            VElement::new("p><script").build(),
            VElement::new("p").attr("bad\"name", "x").build(),
            VElement::new("p").attr("onclick", "x").build(),
            VElement::new("br").child("bad").build(),
            VElement::new("script").child("alert(1)").build(),
            VElement::new("div")
                .property("innerHTML", "<p>x</p>".into())
                .build(),
        ] {
            assert!(render_to_string(&node).is_err());
        }
    }
    #[test]
    fn false_properties_override_present_attributes() {
        let node = VElement::new("input")
            .attr("checked", "")
            .property("checked", false.into())
            .build();
        assert_eq!(render_to_string(&node).unwrap(), "<input>");
    }
}

#[cfg(test)]
mod hydration_tests {
    use super::*;
    use rex_vdom::VElement;
    #[test]
    fn marked_text_and_ranges_preserve_empty_and_adjacent_nodes() {
        let node = VNode::fragment([VNode::text(""), VNode::text("a"), VNode::text("<b>")]);
        assert_eq!(render_hydratable(&node).unwrap(),"<!--rex:start--><!--rex:text--><!--rex:endtext--><!--rex:text-->a<!--rex:endtext--><!--rex:text-->&lt;b&gt;<!--rex:endtext--><!--rex:end-->");
    }
    #[test]
    fn textarea_has_raw_text_with_correct_initial_value_and_no_markers_inside() {
        let node = VElement::new("textarea")
            .child("fallback")
            .property("value", "\n<hello>".into())
            .build();
        assert_eq!(
            render_hydratable(&node).unwrap(),
            "<textarea>\n\n&lt;hello&gt;</textarea>"
        );
        assert_eq!(
            render_to_string(&node).unwrap(),
            render_hydratable(&node).unwrap()
        );
    }
}
