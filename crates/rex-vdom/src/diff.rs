use crate::{EventHandler, Key, PropertyValue, VNode};
use std::collections::{BTreeMap, BTreeSet};

/// Logical virtual-tree indices. Components have one child (their render snapshot).
/// Fragments retain their own path; a DOM adapter must map them to DOM ranges.
pub type Path = Vec<usize>;

/// Operations are ordered and use the tree's CURRENT indices after earlier operations.
/// MoveNode's `to` index is measured after removing the node at `from`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Patch {
    SetText {
        path: Path,
        text: String,
    },
    SetAttribute {
        path: Path,
        name: String,
        value: String,
    },
    RemoveAttribute {
        path: Path,
        name: String,
    },
    UpdateProperty {
        path: Path,
        name: String,
        value: Option<PropertyValue>,
    },
    SetEventHandler {
        path: Path,
        name: String,
        handler: Option<EventHandler>,
    },
    InsertNode {
        parent: Path,
        index: usize,
        node: VNode,
    },
    RemoveNode {
        parent: Path,
        index: usize,
    },
    ReplaceNode {
        path: Path,
        node: VNode,
    },
    MoveNode {
        parent: Path,
        from: usize,
        to: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffError {
    DuplicateKey { parent: Path, key: Key },
    MixedKeys { parent: Path },
}
impl std::fmt::Display for DiffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateKey { parent, key } => {
                write!(f, "duplicate sibling key {:?} at {parent:?}", key.0)
            }
            Self::MixedKeys { parent } => {
                write!(f, "all siblings must be keyed or unkeyed at {parent:?}")
            }
        }
    }
}
impl std::error::Error for DiffError {}

/// Validate both snapshots before producing any mutations.
pub fn diff(old: &VNode, new: &VNode) -> Result<Vec<Patch>, DiffError> {
    validate(old, &mut vec![])?;
    validate(new, &mut vec![])?;
    let mut patches = vec![];
    compare(old, new, &mut vec![], &mut patches);
    Ok(patches)
}
fn validate(node: &VNode, path: &mut Path) -> Result<(), DiffError> {
    let children = node.children();
    let mut keys = BTreeSet::new();
    let mut keyed = false;
    let mut unkeyed = false;
    // A component's render snapshot is not a sibling list.
    if !matches!(node, VNode::Component(_)) {
        for child in children {
            if let Some(key) = child.key() {
                keyed = true;
                if !keys.insert(key) {
                    return Err(DiffError::DuplicateKey {
                        parent: path.clone(),
                        key: key.clone(),
                    });
                }
            } else {
                unkeyed = true;
            }
        }
        if keyed && unkeyed {
            return Err(DiffError::MixedKeys {
                parent: path.clone(),
            });
        }
    }
    for (i, child) in children.iter().enumerate() {
        path.push(i);
        validate(child, path)?;
        path.pop();
    }
    Ok(())
}
fn compare(old: &VNode, new: &VNode, path: &mut Path, out: &mut Vec<Patch>) {
    if old == new {
        return;
    }
    if old.key() != new.key() {
        out.push(Patch::ReplaceNode {
            path: path.clone(),
            node: new.clone(),
        });
        return;
    }
    match (old, new) {
        (VNode::Text(_), VNode::Text(text)) => out.push(Patch::SetText {
            path: path.clone(),
            text: text.clone(),
        }),
        (VNode::Element(a), VNode::Element(b)) if a.tag == b.tag => {
            for name in a
                .attributes
                .keys()
                .filter(|name| !b.attributes.contains_key(*name))
            {
                out.push(Patch::RemoveAttribute {
                    path: path.clone(),
                    name: name.clone(),
                });
            }
            for (name, value) in &b.attributes {
                if a.attributes.get(name) != Some(value) {
                    out.push(Patch::SetAttribute {
                        path: path.clone(),
                        name: name.clone(),
                        value: value.clone(),
                    });
                }
            }
            for name in a
                .properties
                .keys()
                .chain(b.properties.keys())
                .collect::<BTreeSet<_>>()
            {
                if a.properties.get(name) != b.properties.get(name)
                    || (b.properties.contains_key(name)
                        && a.attributes.get(name) != b.attributes.get(name))
                {
                    out.push(Patch::UpdateProperty {
                        path: path.clone(),
                        name: name.clone(),
                        value: b.properties.get(name).cloned(),
                    });
                }
            }
            for name in a
                .events
                .keys()
                .chain(b.events.keys())
                .collect::<BTreeSet<_>>()
            {
                if a.events.get(name) != b.events.get(name) {
                    out.push(Patch::SetEventHandler {
                        path: path.clone(),
                        name: name.clone(),
                        handler: b.events.get(name).cloned(),
                    });
                }
            }
            children(&a.children, &b.children, path, out);
        }
        (VNode::Fragment { children: a, .. }, VNode::Fragment { children: b, .. }) => {
            children(a, b, path, out)
        }
        (VNode::Component(a), VNode::Component(b)) if a.identity == b.identity => {
            path.push(0);
            compare(&a.rendered, &b.rendered, path, out);
            path.pop();
        }
        _ => out.push(Patch::ReplaceNode {
            path: path.clone(),
            node: new.clone(),
        }),
    }
}
fn children(old: &[VNode], new: &[VNode], path: &mut Path, out: &mut Vec<Patch>) {
    if old.first().and_then(VNode::key).is_some() || new.first().and_then(VNode::key).is_some() {
        keyed_children(old, new, path, out);
        return;
    }
    for (i, (a, b)) in old.iter().zip(new).enumerate() {
        path.push(i);
        compare(a, b, path, out);
        path.pop();
    }
    for i in (new.len()..old.len()).rev() {
        out.push(Patch::RemoveNode {
            parent: path.clone(),
            index: i,
        });
    }
    for (i, node) in new.iter().enumerate().skip(old.len()) {
        out.push(Patch::InsertNode {
            parent: path.clone(),
            index: i,
            node: node.clone(),
        });
    }
}
fn keyed_children(old: &[VNode], new: &[VNode], path: &mut Path, out: &mut Vec<Patch>) {
    // Switching between keyed and unkeyed lists means the previous identities cannot be reused.
    if old.iter().any(|n| n.key().is_none()) || new.iter().any(|n| n.key().is_none()) {
        for i in (0..old.len()).rev() {
            out.push(Patch::RemoveNode {
                parent: path.clone(),
                index: i,
            });
        }
        for (i, node) in new.iter().enumerate() {
            out.push(Patch::InsertNode {
                parent: path.clone(),
                index: i,
                node: node.clone(),
            });
        }
        return;
    }
    let lookup: BTreeMap<_, _> = old
        .iter()
        .enumerate()
        .map(|(i, n)| (n.key().unwrap(), (i, n)))
        .collect();
    let wanted: BTreeSet<_> = new.iter().map(|n| n.key().unwrap()).collect();
    let mut current: Vec<_> = old.iter().map(|n| n.key().unwrap()).collect();
    // Removing obsolete nodes first avoids moving survivors unnecessarily.
    for i in (0..current.len()).rev() {
        if !wanted.contains(current[i]) {
            current.remove(i);
            out.push(Patch::RemoveNode {
                parent: path.clone(),
                index: i,
            });
        }
    }
    let positions: Vec<_> = new
        .iter()
        .map(|n| lookup.get(n.key().unwrap()).map(|(i, _)| *i))
        .collect();
    let stable = longest_increasing_subsequence(&positions);
    let mut anchor: Option<&Key> = None;
    for (i, node) in new.iter().enumerate().rev() {
        let key = node.key().unwrap();
        let target = anchor.map_or(current.len(), |key| {
            current.iter().position(|k| *k == key).unwrap()
        });
        if let Some(from) = current.iter().position(|k| *k == key) {
            if !stable.contains(&i) {
                let to = if from < target { target - 1 } else { target };
                if from != to {
                    let item = current.remove(from);
                    current.insert(to, item);
                    out.push(Patch::MoveNode {
                        parent: path.clone(),
                        from,
                        to,
                    });
                }
            }
        } else {
            current.insert(target, key);
            out.push(Patch::InsertNode {
                parent: path.clone(),
                index: target,
                node: node.clone(),
            });
        }
        anchor = Some(key);
    }
    for (i, node) in new.iter().enumerate() {
        if let Some((_, previous)) = lookup.get(node.key().unwrap()) {
            path.push(i);
            compare(previous, node, path, out);
            path.pop();
        }
    }
}

/// O(n log n) LIS selection. Emitting index-based moves currently uses O(n²) Vec simulation.
fn longest_increasing_subsequence(values: &[Option<usize>]) -> BTreeSet<usize> {
    let mut tails: Vec<usize> = vec![];
    let mut previous = vec![None; values.len()];
    for (i, value) in values.iter().enumerate() {
        let Some(value) = value else {
            continue;
        };
        let position = tails.partition_point(|j| values[*j].unwrap() < *value);
        if position > 0 {
            previous[i] = Some(tails[position - 1]);
        }
        if position == tails.len() {
            tails.push(i);
        } else {
            tails[position] = i;
        }
    }
    let mut stable = BTreeSet::new();
    let mut cursor = tails.last().copied();
    while let Some(i) = cursor {
        stable.insert(i);
        cursor = previous[i];
    }
    stable
}
