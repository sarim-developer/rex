use rex_vdom::{diff, EventHandler, Patch, PropertyValue, UiEvent, VNode};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::{Document, DocumentFragment, Element, Event, EventTarget, Node};

#[derive(Debug)]
pub enum DomError {
    Browser(String),
    InvalidTree(String),
    HostNotEmpty,
    HostOwned,
    Hydration(String),
    CorruptedMount,
    Poisoned,
}
impl std::fmt::Display for DomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "REX DOM error: {self:?}")
    }
}
impl std::error::Error for DomError {}
impl From<JsValue> for DomError {
    fn from(value: JsValue) -> Self {
        Self::Browser(format!("{value:?}"))
    }
}

struct Listener {
    target: EventTarget,
    name: String,
    callback: Closure<dyn FnMut(Event)>,
    handler: Rc<RefCell<EventHandler>>,
}
impl Listener {
    fn new(element: &Element, name: &str, handler: EventHandler) -> Result<Self, DomError> {
        let handler = Rc::new(RefCell::new(handler));
        let slot = handler.clone();
        let callback = Closure::new(move |event: Event| {
            // Release the slot borrow before user code runs.
            let handler = slot.borrow().clone();
            handler.emit(event_payload(event));
        });
        let target: EventTarget = element.clone().into();
        target.add_event_listener_with_callback(name, callback.as_ref().unchecked_ref())?;
        Ok(Self {
            target,
            name: name.to_owned(),
            callback,
            handler,
        })
    }
}
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback(
            &self.name,
            self.callback.as_ref().unchecked_ref(),
        );
    }
}
fn event_payload(event: Event) -> UiEvent {
    let prevent = event.clone();
    let stop = event.clone();
    let mut result = UiEvent::new(event.type_()).with_controls(
        move || prevent.prevent_default(),
        move || stop.stop_propagation(),
    );
    if let Some(target) = event.target() {
        if let Some(input) = target.dyn_ref::<web_sys::HtmlInputElement>() {
            result.value = Some(input.value());
            result.checked = Some(input.checked());
        } else if let Some(input) = target.dyn_ref::<web_sys::HtmlTextAreaElement>() {
            result.value = Some(input.value());
        } else if let Some(select) = target.dyn_ref::<web_sys::HtmlSelectElement>() {
            result.value = Some(select.value());
        }
    }
    if let Some(key) = event.dyn_ref::<web_sys::KeyboardEvent>() {
        result.key = Some(key.key());
        result.ctrl_key = key.ctrl_key();
        result.meta_key = key.meta_key();
        result.shift_key = key.shift_key();
        result.alt_key = key.alt_key();
    }
    if let Some(mouse) = event.dyn_ref::<web_sys::MouseEvent>() {
        result.button = Some(mouse.button());
        result.ctrl_key = mouse.ctrl_key();
        result.meta_key = mouse.meta_key();
        result.shift_key = mouse.shift_key();
        result.alt_key = mouse.alt_key();
    }
    result
}

struct Mounted {
    first: Node,
    last: Node,
    kind: Kind,
}
enum Kind {
    Text {
        node: Node,
    },
    Element {
        element: Element,
        children: Vec<Mounted>,
        listeners: BTreeMap<String, Listener>,
    },
    Range {
        children: Vec<Mounted>,
    },
}
impl Mounted {
    fn create(document: &Document, vnode: &VNode) -> Result<(Self, DocumentFragment), DomError> {
        let stage = document.create_document_fragment();
        let mounted = match vnode {
            VNode::Text(text) => {
                let node: Node = document.create_text_node(text).into();
                stage.append_child(&node)?;
                Self {
                    first: node.clone(),
                    last: node.clone(),
                    kind: Kind::Text { node },
                }
            }
            VNode::Element(v) => {
                let element = document.create_element(&v.tag)?;
                for (name, value) in &v.attributes {
                    element.set_attribute(name, value)?;
                }
                let mut children = vec![];
                for child in &v.children {
                    let (mounted, nodes) = Self::create(document, child)?;
                    element.append_child(&nodes)?;
                    children.push(mounted);
                }
                for (name, value) in &v.properties {
                    set_property(&element, name, Some(value), vnode)?;
                }
                let mut listeners = BTreeMap::new();
                for (name, handler) in &v.events {
                    listeners.insert(
                        name.clone(),
                        Listener::new(&element, name, handler.clone())?,
                    );
                }
                stage.append_child(&element)?;
                Self {
                    first: element.clone().into(),
                    last: element.clone().into(),
                    kind: Kind::Element {
                        element,
                        children,
                        listeners,
                    },
                }
            }
            VNode::Fragment { .. } | VNode::Component(_) => {
                let first: Node = document.create_comment("rex:start").into();
                let last: Node = document.create_comment("rex:end").into();
                stage.append_child(&first)?;
                let mut children = vec![];
                for child in vnode.children() {
                    let (mounted, nodes) = Self::create(document, child)?;
                    stage.append_child(&nodes)?;
                    children.push(mounted);
                }
                stage.append_child(&last)?;
                Self {
                    first,
                    last,
                    kind: Kind::Range { children },
                }
            }
        };
        Ok((mounted, stage))
    }
    fn at_mut(&mut self, path: &[usize]) -> Result<&mut Self, DomError> {
        if path.is_empty() {
            return Ok(self);
        }
        self.children_mut()?
            .get_mut(path[0])
            .ok_or(DomError::CorruptedMount)?
            .at_mut(&path[1..])
    }
    fn children_mut(&mut self) -> Result<&mut Vec<Mounted>, DomError> {
        match &mut self.kind {
            Kind::Element { children, .. } | Kind::Range { children } => Ok(children),
            _ => Err(DomError::CorruptedMount),
        }
    }
    fn element(&self) -> Result<&Element, DomError> {
        match &self.kind {
            Kind::Element { element, .. } => Ok(element),
            _ => Err(DomError::CorruptedMount),
        }
    }
    fn container(&self) -> Result<(Node, Option<Node>), DomError> {
        match &self.kind {
            Kind::Element { element, .. } => Ok((element.clone().into(), None)),
            Kind::Range { .. } => Ok((
                self.first.parent_node().ok_or(DomError::CorruptedMount)?,
                Some(self.last.clone()),
            )),
            _ => Err(DomError::CorruptedMount),
        }
    }
    fn transfer(&self, parent: &Node, before: Option<&Node>) -> Result<(), DomError> {
        let mut current = self.first.clone();
        loop {
            let last = current.is_same_node(Some(&self.last));
            let next = current.next_sibling();
            parent.insert_before(&current, before)?;
            if last {
                break;
            }
            current = next.ok_or(DomError::CorruptedMount)?;
        }
        Ok(())
    }
    fn detach(&self) -> Result<(), DomError> {
        let parent = self.first.parent_node().ok_or(DomError::CorruptedMount)?;
        let mut current = self.first.clone();
        loop {
            let last = current.is_same_node(Some(&self.last));
            let next = current.next_sibling();
            parent.remove_child(&current)?;
            if last {
                break;
            }
            current = next.ok_or(DomError::CorruptedMount)?;
        }
        Ok(())
    }
    fn patch(&mut self, document: &Document, patch: &Patch, next: &VNode) -> Result<(), DomError> {
        match patch {
            Patch::SetText { path, text } => {
                let node = self.at_mut(path)?;
                let Kind::Text { node: text_node } = &node.kind else {
                    return Err(DomError::CorruptedMount);
                };
                text_node.set_node_value(Some(text));
            }
            Patch::SetAttribute { path, name, value } => {
                self.at_mut(path)?.element()?.set_attribute(name, value)?
            }
            Patch::RemoveAttribute { path, name } => {
                self.at_mut(path)?.element()?.remove_attribute(name)?
            }
            Patch::UpdateProperty { path, name, value } => set_property(
                self.at_mut(path)?.element()?,
                name,
                value.as_ref(),
                snapshot_ref(next, path)?,
            )?,
            Patch::SetEventHandler {
                path,
                name,
                handler,
            } => {
                let node = self.at_mut(path)?;
                let Kind::Element {
                    element, listeners, ..
                } = &mut node.kind
                else {
                    return Err(DomError::CorruptedMount);
                };
                if let Some(handler) = handler {
                    if let Some(listener) = listeners.get(name) {
                        *listener.handler.borrow_mut() = handler.clone();
                    } else {
                        listeners
                            .insert(name.clone(), Listener::new(element, name, handler.clone())?);
                    }
                } else {
                    listeners.remove(name);
                }
            }
            Patch::ReplaceNode { path, node } => {
                let old = self.at_mut(path)?;
                let parent = old.first.parent_node().ok_or(DomError::CorruptedMount)?;
                let (next, nodes) = Self::create(document, node)?;
                parent.insert_before(&nodes, Some(&old.first))?;
                old.detach()?;
                *old = next; // Drops old listeners, including listeners on detached descendants.
            }
            Patch::InsertNode {
                parent,
                index,
                node,
            } => {
                let parent = self.at_mut(parent)?;
                let (container, end) = parent.container()?;
                let children = parent.children_mut()?;
                if *index > children.len() {
                    return Err(DomError::CorruptedMount);
                }
                let before = children.get(*index).map(|c| c.first.clone()).or(end);
                let (next, nodes) = Self::create(document, node)?;
                container.insert_before(&nodes, before.as_ref())?;
                children.insert(*index, next);
            }
            Patch::RemoveNode { parent, index } => {
                let children = self.at_mut(parent)?.children_mut()?;
                if *index >= children.len() {
                    return Err(DomError::CorruptedMount);
                }
                children[*index].detach()?;
                children.remove(*index);
            }
            Patch::MoveNode { parent, from, to } => {
                let parent = self.at_mut(parent)?;
                let (container, end) = parent.container()?;
                let children = parent.children_mut()?;
                if *from >= children.len() || *to >= children.len() {
                    return Err(DomError::CorruptedMount);
                }
                let child = children.remove(*from);
                let before = children.get(*to).map(|c| c.first.clone()).or(end);
                let result = child.transfer(&container, before.as_ref());
                children.insert(*to, child);
                result?;
            }
        }
        Ok(())
    }
}

fn set_property(
    element: &Element,
    name: &str,
    value: Option<&PropertyValue>,
    next: &VNode,
) -> Result<(), DomError> {
    let VNode::Element(vnode) = next else {
        return Err(DomError::CorruptedMount);
    };
    let value = match value {
        Some(PropertyValue::Text(value)) => JsValue::from_str(value),
        Some(PropertyValue::Bool(value)) => JsValue::from_bool(*value),
        None => match name {
            "value" => JsValue::from_str(&match element.local_name().as_str() {
                "textarea" => text_of(next),
                "option" => vnode
                    .attributes
                    .get("value")
                    .cloned()
                    .unwrap_or_else(|| text_of(next)),
                _ => vnode.attributes.get("value").cloned().unwrap_or_default(),
            }),
            // Reflected properties may have changed the live DOM attributes. The desired
            // snapshot, rather than those reflected attributes, defines the reset value.
            _ => JsValue::from_bool(vnode.attributes.contains_key(name)),
        },
    };
    if js_sys::Reflect::get(element, &name.into())? != value
        && !js_sys::Reflect::set(element, &name.into(), &value)?
    {
        return Err(DomError::Browser(format!(
            "property {name} is not writable"
        )));
    }
    Ok(())
}
fn text_of(node: &VNode) -> String {
    match node {
        VNode::Text(text) => text.clone(),
        _ => node.children().iter().map(text_of).collect(),
    }
}
fn snapshot_ref<'a>(node: &'a VNode, path: &[usize]) -> Result<&'a VNode, DomError> {
    if path.is_empty() {
        return Ok(node);
    }
    snapshot_ref(
        node.children()
            .get(path[0])
            .ok_or(DomError::CorruptedMount)?,
        &path[1..],
    )
}

fn valid_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}
fn validate(node: &VNode) -> Result<(), DomError> {
    if let VNode::Element(e) = node {
        let tag = e.tag.to_ascii_lowercase();
        if !valid_name(&e.tag)
            || matches!(
                tag.as_str(),
                "script"
                    | "style"
                    | "xmp"
                    | "iframe"
                    | "noembed"
                    | "noframes"
                    | "plaintext"
                    | "svg"
                    | "math"
            )
        {
            return Err(DomError::InvalidTree(format!(
                "unsupported HTML tag {}",
                e.tag
            )));
        }
        if matches!(
            tag.as_str(),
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
        ) && !e.children.is_empty()
        {
            return Err(DomError::InvalidTree(format!(
                "void element {} has children",
                e.tag
            )));
        }
        for name in e.attributes.keys() {
            if !valid_name(name) || name.to_ascii_lowercase().starts_with("on") {
                return Err(DomError::InvalidTree(format!("invalid attribute {name}")));
            }
        }
        for (name, value) in &e.properties {
            let supported = matches!(
                (tag.as_str(), name.as_str(), value),
                (
                    "input" | "textarea" | "button" | "option",
                    "value",
                    PropertyValue::Text(_)
                ) | ("input", "checked", PropertyValue::Bool(_))
                    | ("option", "selected", PropertyValue::Bool(_))
                    | ("select", "multiple", PropertyValue::Bool(_))
                    | (
                        "button"
                            | "input"
                            | "select"
                            | "textarea"
                            | "option"
                            | "optgroup"
                            | "fieldset",
                        "disabled",
                        PropertyValue::Bool(_)
                    )
            );
            if !supported {
                return Err(DomError::InvalidTree(format!(
                    "unsupported property {}.{name}",
                    e.tag
                )));
            }
        }
        for name in e.events.keys() {
            if name.is_empty() || name.chars().any(char::is_whitespace) {
                return Err(DomError::InvalidTree(format!(
                    "invalid event name {name:?}"
                )));
            }
        }
    }
    for child in node.children() {
        validate(child)?;
    }
    Ok(())
}

/// Owns one mounted root. Dropping it unmounts only that root and releases every listener.
/// The host must initially be empty. This is mounting, not hydration.
pub struct Mount {
    host: Element,
    document: Document,
    snapshot: VNode,
    root: Mounted,
    poisoned: bool,
}
impl Mount {
    pub fn new(host: &Element, snapshot: VNode) -> Result<Self, DomError> {
        if owned(host) {
            return Err(DomError::HostOwned);
        }
        if host.has_child_nodes() {
            return Err(DomError::HostNotEmpty);
        }
        diff(&snapshot, &snapshot).map_err(|e| DomError::InvalidTree(e.to_string()))?;
        validate(&snapshot)?;
        let document = host.owner_document().ok_or(DomError::CorruptedMount)?;
        let (root, nodes) = Mounted::create(&document, &snapshot)?;
        host.append_child(&nodes)?;
        set_owned(host, true)?;
        Ok(Self {
            host: host.clone(),
            document,
            snapshot,
            root,
            poisoned: false,
        })
    }
    /// Preflight a complete destination before changing URL/history in a router.
    pub fn validate_update(&self, next: &VNode) -> Result<(), DomError> {
        if self.poisoned {
            return Err(DomError::Poisoned);
        }
        diff(&self.snapshot, next).map_err(|e| DomError::InvalidTree(e.to_string()))?;
        validate(next)
    }
    /// Returns the emitted patch count. Invalid snapshots are rejected before DOM mutation.
    pub fn update(&mut self, next: VNode) -> Result<usize, DomError> {
        self.update_at(&[], next)
    }
    /// Explicit local update. Non-root subtree keys cannot change their sibling identity.
    pub fn update_at(&mut self, path: &[usize], next: VNode) -> Result<usize, DomError> {
        if self.poisoned {
            return Err(DomError::Poisoned);
        }
        let old = snapshot_at(&mut self.snapshot, path)?;
        if !path.is_empty() && old.key() != next.key() {
            return Err(DomError::InvalidTree(
                "subtree updates cannot change their sibling key".into(),
            ));
        }
        let patches = diff(old, &next).map_err(|e| DomError::InvalidTree(e.to_string()))?;
        validate(&next)?;
        let mounted = self.root.at_mut(path)?;
        for patch in &patches {
            if let Err(error) = mounted.patch(&self.document, patch, &next) {
                self.poisoned = true;
                return Err(error);
            }
        }
        *snapshot_at(&mut self.snapshot, path)? = next;
        Ok(patches.len())
    }
}
impl Drop for Mount {
    fn drop(&mut self) {
        let _ = self.root.detach();
        let _ = set_owned(&self.host, false);
    }
}

fn snapshot_at<'a>(node: &'a mut VNode, path: &[usize]) -> Result<&'a mut VNode, DomError> {
    if path.is_empty() {
        return Ok(node);
    }
    let child = match node {
        VNode::Element(e) => e.children.get_mut(path[0]),
        VNode::Fragment { children, .. } => children.get_mut(path[0]),
        VNode::Component(c) if path[0] == 0 => Some(c.rendered.as_mut()),
        _ => None,
    }
    .ok_or(DomError::InvalidTree("invalid subtree path".into()))?;
    snapshot_at(child, &path[1..])
}

#[derive(Clone, Debug, Default)]
pub struct HydrationReport {
    pub reused_nodes: usize,
    pub replaced_subtrees: usize,
    pub inserted_nodes: usize,
    pub removed_nodes: usize,
    pub patched_text: usize,
    pub patched_attributes: usize,
    pub root_recovered: bool,
    pub mismatches: Vec<String>,
}
impl HydrationReport {
    fn mismatch(&mut self, message: impl Into<String>) {
        if self.mismatches.len() < 128 {
            self.mismatches.push(message.into());
        }
    }
}
fn owned(host: &Element) -> bool {
    js_sys::Reflect::get(host, &"__rex_mount_owned".into())
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}
fn set_owned(host: &Element, value: bool) -> Result<(), DomError> {
    if !js_sys::Reflect::set(host, &"__rex_mount_owned".into(), &value.into())? {
        return Err(DomError::HostOwned);
    }
    Ok(())
}
fn comment(node: &Node, value: &str) -> bool {
    node.node_type() == Node::COMMENT_NODE && node.node_value().as_deref() == Some(value)
}
fn same(node: &Node, other: Option<&Node>) -> bool {
    other.is_some_and(|other| node.is_same_node(Some(other)))
}
fn end_marker(first: &Node, limit: Option<&Node>) -> Result<Node, DomError> {
    let text = comment(first, "rex:text");
    let mut depth = 1;
    let mut next = first.next_sibling();
    while let Some(node) = next {
        if same(&node, limit) {
            break;
        }
        if !text && comment(&node, "rex:start") {
            depth += 1;
        }
        if (text && comment(&node, "rex:endtext")) || (!text && comment(&node, "rex:end")) {
            depth -= 1;
            if depth == 0 {
                return Ok(node);
            }
        }
        next = node.next_sibling();
    }
    Err(DomError::Hydration(
        "missing/corrupt hydration boundary".into(),
    ))
}
fn remove_until(
    parent: &Node,
    cursor: &mut Option<Node>,
    limit: Option<&Node>,
    report: &mut HydrationReport,
) -> Result<(), DomError> {
    while let Some(node) = cursor.clone() {
        if same(&node, limit) {
            break;
        }
        *cursor = node.next_sibling();
        parent.remove_child(&node)?;
        report.removed_nodes += 1;
        report.mismatch("unexpected server node removed");
    }
    Ok(())
}
impl Mounted {
    fn adopt(
        document: &Document,
        vnode: &VNode,
        parent: &Node,
        cursor: &mut Option<Node>,
        limit: Option<&Node>,
        report: &mut HydrationReport,
    ) -> Result<Self, DomError> {
        let current = cursor.clone().filter(|node| !same(node, limit));
        match (vnode, current.as_ref()) {
            (VNode::Element(v), Some(current))
                if current.dyn_ref::<Element>().is_some_and(|e| {
                    e.local_name().eq_ignore_ascii_case(&v.tag)
                        && e.namespace_uri().as_deref() == Some("http://www.w3.org/1999/xhtml")
                }) =>
            {
                let element: Element = current.clone().unchecked_into();
                *cursor = current.next_sibling();
                report.reused_nodes += 1;
                // Dirty form properties must be captured before attributes/default text are reconciled.
                let dirty_value = if let Some(input) =
                    element.dyn_ref::<web_sys::HtmlInputElement>()
                {
                    input.value() != input.default_value()
                } else if let Some(textarea) = element.dyn_ref::<web_sys::HtmlTextAreaElement>() {
                    textarea.value() != textarea.default_value().unwrap_or_default()
                } else {
                    false
                };
                let dirty_checked = element
                    .dyn_ref::<web_sys::HtmlInputElement>()
                    .is_some_and(|i| i.checked() != i.default_checked());
                let mut expected = rex_render::html_attributes(v)
                    .map_err(|e| DomError::InvalidTree(e.to_string()))?;
                // Non-reflecting properties need their VDOM default attributes restored separately.
                for name in ["value", "checked", "selected"] {
                    if v.properties.contains_key(name) {
                        if let Some(value) = v.attributes.get(name) {
                            expected.insert(name.into(), value.clone());
                        } else {
                            expected.remove(name);
                        }
                    }
                }
                for name in element
                    .get_attribute_names()
                    .iter()
                    .filter_map(|n| n.as_string())
                    .collect::<Vec<_>>()
                {
                    if !expected.contains_key(&name) {
                        element.remove_attribute(&name)?;
                        report.patched_attributes += 1;
                        report.mismatch(format!("extra attribute {name}"));
                    }
                }
                for (name, value) in &expected {
                    if element.get_attribute(name).as_ref() != Some(value) {
                        element.set_attribute(name, value)?;
                        report.patched_attributes += 1;
                        report.mismatch(format!("attribute {name} differs"));
                    }
                }
                let mut children = vec![];
                let mut child_cursor = element.first_child();
                if element.local_name() == "textarea" {
                    match v.children.as_slice() {
                        [] => remove_until(&element, &mut child_cursor, None, report)?,
                        [VNode::Text(text)] => {
                            let node = if let Some(node) = child_cursor
                                .clone()
                                .filter(|n| n.node_type() == Node::TEXT_NODE)
                            {
                                report.reused_nodes += 1;
                                node
                            } else {
                                let node: Node = document.create_text_node("").into();
                                element.insert_before(&node, child_cursor.as_ref())?;
                                report.inserted_nodes += 1;
                                node
                            };
                            child_cursor = node.next_sibling();
                            if node.node_value().as_deref() != Some(text) {
                                node.set_node_value(Some(text));
                                report.patched_text += 1;
                            }
                            children.push(Self {
                                first: node.clone(),
                                last: node.clone(),
                                kind: Kind::Text { node },
                            });
                            remove_until(&element, &mut child_cursor, None, report)?;
                        }
                        _ => {
                            return Err(DomError::InvalidTree(
                                "textarea requires zero or one text child".into(),
                            ))
                        }
                    }
                } else {
                    for child in &v.children {
                        children.push(Self::adopt(
                            document,
                            child,
                            &element,
                            &mut child_cursor,
                            None,
                            report,
                        )?);
                    }
                    remove_until(&element, &mut child_cursor, None, report)?;
                }
                for (name, value) in &v.properties {
                    if (name == "value" && dirty_value) || (name == "checked" && dirty_checked) {
                        continue;
                    }
                    set_property(&element, name, Some(value), vnode)?;
                }
                let mut listeners = BTreeMap::new();
                for (name, handler) in &v.events {
                    listeners.insert(
                        name.clone(),
                        Listener::new(&element, name, handler.clone())?,
                    );
                }
                Ok(Self {
                    first: element.clone().into(),
                    last: element.clone().into(),
                    kind: Kind::Element {
                        element,
                        children,
                        listeners,
                    },
                })
            }
            (VNode::Text(text), Some(first)) if comment(first, "rex:text") => {
                let last = end_marker(first, limit)?;
                let mut next = first.next_sibling();
                let node = if let Some(node) = next
                    .clone()
                    .filter(|n| !same(n, Some(&last)) && n.node_type() == Node::TEXT_NODE)
                {
                    report.reused_nodes += 1;
                    node
                } else {
                    let node: Node = document.create_text_node("").into();
                    parent.insert_before(&node, next.as_ref())?;
                    report.inserted_nodes += 1;
                    node
                };
                if node.node_value().as_deref() != Some(text) {
                    node.set_node_value(Some(text));
                    report.patched_text += 1;
                    report.mismatch("text differs");
                }
                next = node.next_sibling();
                remove_until(parent, &mut next, Some(&last), report)?;
                *cursor = last.next_sibling();
                report.reused_nodes += 2;
                Ok(Self {
                    first: first.clone(),
                    last,
                    kind: Kind::Text { node },
                })
            }
            (VNode::Fragment { .. } | VNode::Component(_), Some(first))
                if comment(first, "rex:start") =>
            {
                let last = end_marker(first, limit)?;
                let mut child_cursor = first.next_sibling();
                let mut children = vec![];
                for child in vnode.children() {
                    children.push(Self::adopt(
                        document,
                        child,
                        parent,
                        &mut child_cursor,
                        Some(&last),
                        report,
                    )?);
                }
                remove_until(parent, &mut child_cursor, Some(&last), report)?;
                *cursor = last.next_sibling();
                report.reused_nodes += 2;
                Ok(Self {
                    first: first.clone(),
                    last,
                    kind: Kind::Range { children },
                })
            }
            _ => {
                let (mounted, nodes) = Self::create(document, vnode)?;
                if let Some(first) = current {
                    let last = if comment(&first, "rex:start") || comment(&first, "rex:text") {
                        end_marker(&first, limit)?
                    } else {
                        first.clone()
                    };
                    let after = last.next_sibling();
                    parent.insert_before(&nodes, Some(&first))?;
                    let mut old = Some(first);
                    remove_until(parent, &mut old, after.as_ref(), report)?;
                    *cursor = after;
                    report.replaced_subtrees += 1;
                    report.mismatch("incompatible server subtree replaced");
                } else {
                    parent.insert_before(&nodes, limit)?;
                    report.inserted_nodes += 1;
                    report.mismatch("missing server subtree inserted");
                }
                Ok(mounted)
            }
        }
    }
}
impl Mount {
    /// Adopt marked server HTML, binding handlers without replacing compatible DOM.
    /// Broken boundaries recover the owned host; tag/content mismatches recover locally.
    pub fn hydrate(host: &Element, snapshot: VNode) -> Result<(Self, HydrationReport), DomError> {
        if owned(host) {
            return Err(DomError::HostOwned);
        }
        diff(&snapshot, &snapshot).map_err(|e| DomError::InvalidTree(e.to_string()))?;
        validate(&snapshot)?;
        let document = host.owner_document().ok_or(DomError::CorruptedMount)?;
        let mut cursor = host.first_child();
        let mut report = HydrationReport::default();
        let root = match Mounted::adopt(&document, &snapshot, host, &mut cursor, None, &mut report)
        {
            Ok(root) => {
                remove_until(host, &mut cursor, None, &mut report)?;
                root
            }
            Err(DomError::Hydration(message)) => {
                report = HydrationReport {
                    root_recovered: true,
                    replaced_subtrees: 1,
                    mismatches: vec![message],
                    ..Default::default()
                };
                let (root, nodes) = Mounted::create(&document, &snapshot)?;
                while let Some(node) = host.first_child() {
                    host.remove_child(&node)?;
                    report.removed_nodes += 1;
                }
                host.append_child(&nodes)?;
                root
            }
            Err(error) => return Err(error),
        };
        set_owned(host, true)?;
        Ok((
            Self {
                host: host.clone(),
                document,
                snapshot,
                root,
                poisoned: false,
            },
            report,
        ))
    }
}
