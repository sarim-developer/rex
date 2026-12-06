use rex_vdom::{diff, DiffError, Patch, PropertyValue, VComponent, VElement, VNode};

fn at<'a>(tree: &'a mut VNode, path: &[usize]) -> &'a mut VNode {
    if path.is_empty() {
        return tree;
    }
    let child = match tree {
        VNode::Element(e) => &mut e.children[path[0]],
        VNode::Fragment { children, .. } => &mut children[path[0]],
        VNode::Component(c) => {
            assert_eq!(path[0], 0);
            &mut c.rendered
        }
        VNode::Text(_) => panic!("text node has no children"),
    };
    at(child, &path[1..])
}
fn children(tree: &mut VNode) -> &mut Vec<VNode> {
    match tree {
        VNode::Element(e) => &mut e.children,
        VNode::Fragment { children, .. } => children,
        _ => panic!("not a child container"),
    }
}
// Independent reference interpreter: exercise the public patch contract, not browser code.
fn apply(mut tree: VNode, patches: &[Patch]) -> VNode {
    for patch in patches {
        match patch {
            Patch::SetText { path, text } => {
                let VNode::Text(value) = at(&mut tree, path) else {
                    panic!("not text")
                };
                *value = text.clone();
            }
            Patch::SetAttribute { path, name, value } => {
                let VNode::Element(e) = at(&mut tree, path) else {
                    panic!("not element")
                };
                e.attributes.insert(name.clone(), value.clone());
            }
            Patch::RemoveAttribute { path, name } => {
                let VNode::Element(e) = at(&mut tree, path) else {
                    panic!("not element")
                };
                assert!(e.attributes.remove(name).is_some());
            }
            Patch::UpdateProperty { path, name, value } => {
                let VNode::Element(e) = at(&mut tree, path) else {
                    panic!("not element")
                };
                match value {
                    Some(value) => {
                        e.properties.insert(name.clone(), value.clone());
                    }
                    None => {
                        assert!(e.properties.remove(name).is_some());
                    }
                }
            }
            Patch::SetEventHandler {
                path,
                name,
                handler,
            } => {
                let VNode::Element(e) = at(&mut tree, path) else {
                    panic!("not element")
                };
                if let Some(handler) = handler {
                    e.events.insert(name.clone(), handler.clone());
                } else {
                    e.events.remove(name);
                }
            }
            Patch::ReplaceNode { path, node } => *at(&mut tree, path) = node.clone(),
            Patch::InsertNode {
                parent,
                index,
                node,
            } => children(at(&mut tree, parent)).insert(*index, node.clone()),
            Patch::RemoveNode { parent, index } => {
                children(at(&mut tree, parent)).remove(*index);
            }
            Patch::MoveNode { parent, from, to } => {
                let list = children(at(&mut tree, parent));
                let node = list.remove(*from);
                list.insert(*to, node);
            }
        }
    }
    tree
}
fn check(old: VNode, new: VNode) -> Vec<Patch> {
    let patches = diff(&old, &new).unwrap();
    assert_eq!(apply(old, &patches), new, "patches: {patches:#?}");
    patches
}
fn list(keys: &[u8], changed: bool) -> VNode {
    let mut ul = VElement::new("ul");
    for key in keys {
        ul = ul.child(
            VElement::new("li")
                .child(format!("{key}-{}", if changed { "new" } else { "old" }))
                .build()
                .with_key(*key),
        );
    }
    ul.build()
}
#[test]
fn constructs_nodes_attributes_properties_fragments_and_keys() {
    let node = VElement::new("input")
        .attribute("disabled", false)
        .attribute("required", true)
        .attribute("title", None::<String>)
        .property("value", "value".into())
        .build()
        .with_key(7);
    let VNode::Element(e) = &node else { panic!() };
    assert_eq!(e.key.as_ref().unwrap().0, "7");
    assert!(!e.attributes.contains_key("disabled"));
    assert!(e.attributes.contains_key("required"));
    assert!(!e.attributes.contains_key("title"));
    assert_eq!(e.properties["value"], PropertyValue::Text("value".into()));
    assert_eq!(VNode::fragment([node]).children().len(), 1);
}
#[test]
fn no_op_and_text_changes_are_minimal() {
    assert!(diff(&list(&[1, 2], false), &list(&[1, 2], false))
        .unwrap()
        .is_empty());
    assert_eq!(
        check(VNode::text("a"), VNode::text("b")),
        vec![Patch::SetText {
            path: vec![],
            text: "b".into()
        }]
    );
    let old = VElement::new("p").child("a").build();
    let new = VElement::new("p").child("b").build();
    assert_eq!(
        check(old, new),
        vec![Patch::SetText {
            path: vec![0],
            text: "b".into()
        }]
    );
}
#[test]
fn compares_attributes_and_properties_without_replacing_elements() {
    let old = VElement::new("input")
        .attr("class", "old")
        .attr("title", "remove")
        .property("value", "old".into())
        .property("disabled", true.into())
        .build();
    let new = VElement::new("input")
        .attr("class", "new")
        .attr("id", "add")
        .property("value", "new".into())
        .build();
    let patches = check(old, new);
    assert_eq!(patches.len(), 5);
    assert!(patches.iter().all(|p| matches!(
        p,
        Patch::SetAttribute { .. } | Patch::RemoveAttribute { .. } | Patch::UpdateProperty { .. }
    )));
}
#[test]
fn inserts_and_removes_unkeyed_children() {
    let node = |values: &[&str]| VNode::fragment(values.iter().map(VNode::text));
    check(node(&["a"]), node(&["a", "b", "c"]));
    assert_eq!(
        check(node(&["a", "b", "c"]), node(&["a"])),
        vec![
            Patch::RemoveNode {
                parent: vec![],
                index: 2
            },
            Patch::RemoveNode {
                parent: vec![],
                index: 1
            }
        ]
    );
}
#[test]
fn replaces_different_tags_keys_and_component_types() {
    for (old, new) in [
        (VElement::new("p").build(), VElement::new("div").build()),
        (
            VElement::new("p").build().with_key("a"),
            VElement::new("p").build().with_key("b"),
        ),
        (VNode::text("text"), VNode::fragment([])),
    ] {
        assert!(matches!(
            check(old, new).as_slice(),
            [Patch::ReplaceNode { .. }]
        ));
    }
    let component = |identity, text| {
        VNode::Component(VComponent {
            identity,
            key: None,
            rendered: Box::new(VNode::text(text)),
        })
    };
    assert!(matches!(
        check(component("A", "a"), component("B", "b")).as_slice(),
        [Patch::ReplaceNode { .. }]
    ));
    assert_eq!(
        check(component("A", "a"), component("A", "b")),
        vec![Patch::SetText {
            path: vec![0],
            text: "b".into()
        }]
    );
}
#[test]
fn rotations_use_one_move_and_removal_does_not_move_survivors() {
    let moves = |patches: &[Patch]| {
        patches
            .iter()
            .filter(|p| matches!(p, Patch::MoveNode { .. }))
            .count()
    };
    assert_eq!(
        moves(&check(list(&[1, 2, 3], false), list(&[2, 3, 1], false))),
        1
    );
    assert_eq!(
        moves(&check(list(&[1, 2, 3], false), list(&[3, 1, 2], false))),
        1
    );
    assert_eq!(
        moves(&check(list(&[1, 2, 3], false), list(&[2, 3], false))),
        0
    );
}
#[test]
fn rejects_duplicate_keys_in_either_snapshot_before_diffing() {
    for (old, new) in [
        (list(&[1, 1], false), list(&[1], false)),
        (list(&[1], false), list(&[1, 1], false)),
    ] {
        assert!(matches!(
            diff(&old, &new),
            Err(DiffError::DuplicateKey { .. })
        ));
    }
    let invalid = VNode::fragment([
        VElement::new("p").build().with_key(1),
        VNode::text("unkeyed"),
    ]);
    assert!(matches!(
        diff(&invalid, &invalid),
        Err(DiffError::MixedKeys { .. })
    ));
}
#[test]
fn keyed_and_unkeyed_modes_can_transition_explicitly() {
    check(
        VNode::fragment([VNode::text("a")]),
        VNode::fragment([VElement::new("p").build().with_key(1)]),
    );
    check(
        VNode::fragment([VElement::new("p").build().with_key(1)]),
        VNode::fragment([VNode::text("a")]),
    );
}
fn sequences(prefix: Vec<u8>, remaining: Vec<u8>, out: &mut Vec<Vec<u8>>) {
    out.push(prefix.clone());
    for (i, value) in remaining.iter().enumerate() {
        let mut next = prefix.clone();
        next.push(*value);
        let mut rest = remaining.clone();
        rest.remove(i);
        sequences(next, rest, out);
    }
}
fn lcs(a: &[u8], b: &[u8]) -> usize {
    let mut lengths = vec![vec![0; b.len() + 1]; a.len() + 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            lengths[i + 1][j + 1] = if x == y {
                lengths[i][j] + 1
            } else {
                lengths[i][j + 1].max(lengths[i + 1][j])
            };
        }
    }
    lengths[a.len()][b.len()]
}
#[test]
fn exhaustively_reconciles_keyed_subsets_and_permutations_with_minimum_moves() {
    let mut all = vec![];
    sequences(vec![], vec![1, 2, 3, 4], &mut all);
    assert_eq!(all.len(), 65);
    for old in &all {
        for new in &all {
            let patches = check(list(old, false), list(new, true));
            let common = old.iter().filter(|key| new.contains(key)).count();
            let moves = patches
                .iter()
                .filter(|p| matches!(p, Patch::MoveNode { .. }))
                .count();
            assert_eq!(moves, common - lcs(old, new), "{old:?} -> {new:?}");
            assert!(
                !patches
                    .iter()
                    .any(|p| matches!(p, Patch::ReplaceNode { .. })),
                "replaced a reusable keyed node"
            );
        }
    }
}

#[test]
fn nested_keyed_lists_and_components_use_current_paths_after_parent_moves() {
    let card = |key: &str, identity, items: &[u8]| {
        VNode::Component(VComponent {
            identity,
            key: None,
            rendered: Box::new(list(items, false)),
        })
        .with_key(key)
    };
    let old = VNode::fragment([card("A", "Card", &[1, 2]), card("B", "Card", &[1, 2])]);
    let new = VNode::fragment([card("B", "Card", &[2, 1, 3]), card("A", "OtherCard", &[1])]);
    let patches = check(old, new);
    assert!(patches
        .iter()
        .any(|p| matches!(p, Patch::MoveNode {parent, ..} if parent.is_empty())));
    assert!(patches
        .iter()
        .any(|p| matches!(p, Patch::MoveNode {parent, ..} if parent == &[0, 0])));
    assert!(patches
        .iter()
        .any(|p| matches!(p, Patch::ReplaceNode {path, ..} if path == &[1])));
}

#[test]
fn callback_identity_diff_emits_only_handler_updates() {
    use rex_vdom::EventHandler;
    let callback = EventHandler::new(|_| {});
    let old = VElement::new("button")
        .event("click", callback.clone())
        .build();
    let same = VElement::new("button").event("click", callback).build();
    assert!(check(old.clone(), same).is_empty());
    let changed = VElement::new("button").on("click", |_| {}).build();
    assert!(matches!(
        check(old.clone(), changed).as_slice(),
        [Patch::SetEventHandler {
            handler: Some(_),
            ..
        }]
    ));
    assert!(matches!(
        check(old, VElement::new("button").build()).as_slice(),
        [Patch::SetEventHandler { handler: None, .. }]
    ));
}
#[test]
fn changed_attributes_reapply_authoritative_bound_properties() {
    let old = VElement::new("input")
        .attr("disabled", "")
        .property("disabled", true.into())
        .build();
    let new = VElement::new("input")
        .property("disabled", true.into())
        .build();
    assert_eq!(
        check(old, new),
        vec![
            Patch::RemoveAttribute {
                path: vec![],
                name: "disabled".into()
            },
            Patch::UpdateProperty {
                path: vec![],
                name: "disabled".into(),
                value: Some(true.into())
            }
        ]
    );
}
