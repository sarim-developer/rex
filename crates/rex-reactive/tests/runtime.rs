use rex_reactive::*;
use rex_vdom::{VElement, VNode};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
#[test]
fn dynamic_dependencies_batching_memo_equality_and_cleanup() {
    let runtime = Runtime::new();
    let owner = runtime.owner();
    let scope = owner.scope();
    let choose = scope.signal("choose", || true).unwrap();
    let a = scope.signal("a", || 1).unwrap();
    let b = scope.signal("b", || 2).unwrap();
    let runs = Rc::new(Cell::new(0));
    let cleaned = Rc::new(Cell::new(0));
    let output = Rc::new(Cell::new(0));
    {
        let (choose, a, b, runs, cleaned, output) = (
            choose.clone(),
            a.clone(),
            b.clone(),
            runs.clone(),
            cleaned.clone(),
            output.clone(),
        );
        scope
            .effect(move || {
                runs.set(runs.get() + 1);
                output.set(if choose.get() { a.get() } else { b.get() });
                let cleaned = cleaned.clone();
                Some(Box::new(move || cleaned.set(cleaned.get() + 1)))
            })
            .unwrap();
    }
    runtime.flush().unwrap();
    assert_eq!(runs.get(), 1);
    b.set(8).unwrap();
    runtime.flush().unwrap();
    assert_eq!(runs.get(), 1);
    a.set(3).unwrap();
    a.set(4).unwrap();
    runtime.flush().unwrap();
    assert_eq!(runs.get(), 2);
    assert_eq!(output.get(), 4);
    assert_eq!(cleaned.get(), 1);
    choose.set(false).unwrap();
    runtime.flush().unwrap();
    assert_eq!(output.get(), 8);
    a.set(5).unwrap();
    runtime.flush().unwrap();
    assert_eq!(runs.get(), 3);
    let parity = scope
        .memo("parity", {
            let b = b.clone();
            move || b.get() % 2
        })
        .unwrap();
    let memo_runs = Rc::new(Cell::new(0));
    {
        let memo_runs = memo_runs.clone();
        scope
            .effect(move || {
                parity.get();
                memo_runs.set(memo_runs.get() + 1);
                None
            })
            .unwrap();
    }
    runtime.flush().unwrap();
    assert_eq!(memo_runs.get(), 1);
    b.set(10).unwrap();
    runtime.flush().unwrap();
    assert_eq!(memo_runs.get(), 1);
    b.set(11).unwrap();
    runtime.flush().unwrap();
    assert_eq!(memo_runs.get(), 2);
    drop(owner);
    assert_eq!(cleaned.get(), runs.get());
    assert_eq!(a.set(6), Err(ReactiveError::Disposed));
    assert_eq!(a.try_get(), Err(ReactiveError::Disposed));
}
#[test]
fn isolated_runtime_cycles_and_untracked_reads() {
    let runtime = Runtime::new();
    let owner = runtime.owner();
    let signal = owner.scope().signal("n", || 0).unwrap();
    let runs = Rc::new(Cell::new(0));
    {
        let (signal, runs) = (signal.clone(), runs.clone());
        owner
            .scope()
            .effect(move || {
                untrack(|| signal.get());
                runs.set(runs.get() + 1);
                None
            })
            .unwrap();
    }
    runtime.flush().unwrap();
    signal.set(1).unwrap();
    runtime.flush().unwrap();
    assert_eq!(runs.get(), 1);
    {
        let signal = signal.clone();
        owner
            .scope()
            .effect(move || {
                let n = signal.get();
                signal.set(n + 1).unwrap();
                None
            })
            .unwrap();
    }
    assert_eq!(runtime.flush(), Err(ReactiveError::Cycle));
    assert_eq!(runtime.take_errors(), vec![ReactiveError::Cycle]);
    let other = Runtime::new();
    let owner = other.owner();
    assert_eq!(owner.scope().signal("n", || 7).unwrap().get(), 7);
}
#[test]
fn components_render_independently_and_dispose_removed_scopes() {
    let count = Rc::new(RefCell::new(None::<Signal<u32>>));
    let toggle = Rc::new(RefCell::new(None::<Signal<bool>>));
    let a = Rc::new(Cell::new(0));
    let b = Rc::new(Cell::new(0));
    let cleaned = Rc::new(Cell::new(0));
    let tree = ViewTree::new({
        let (count, toggle, a, b, cleaned) = (
            count.clone(),
            toggle.clone(),
            a.clone(),
            b.clone(),
            cleaned.clone(),
        );
        move |cx| {
            let visible = cx.signal("visible", || true)?;
            *toggle.borrow_mut() = Some(visible.clone());
            let mut root = VElement::new("main");
            if visible.get() {
                let (count, a, cleaned) = (count.clone(), a.clone(), cleaned.clone());
                root = root.child(cx.component("a", move |cx| {
                    a.set(a.get() + 1);
                    let value = cx.signal("count", || 0)?;
                    *count.borrow_mut() = Some(value.clone());
                    cx.effect("cleanup", {
                        let cleaned = cleaned.clone();
                        move || {
                            let cleaned = cleaned.clone();
                            Some(Box::new(move || cleaned.set(cleaned.get() + 1)))
                        }
                    })?;
                    Ok(VElement::new("p").child(value.get().to_string()).build())
                }));
            }
            let b = b.clone();
            root = root.child(cx.component("b", move |_| {
                b.set(b.get() + 1);
                Ok(VElement::new("aside").child("stable").build())
            }));
            Ok(root.build())
        }
    });
    tree.flush().unwrap();
    assert_eq!((a.get(), b.get(), tree.renders()), (1, 1, 1));
    count.borrow().as_ref().unwrap().set(1).unwrap();
    count.borrow().as_ref().unwrap().set(2).unwrap();
    tree.flush().unwrap();
    assert_eq!((a.get(), b.get(), tree.renders()), (2, 1, 1));
    toggle.borrow().as_ref().unwrap().set(false).unwrap();
    tree.flush().unwrap();
    assert_eq!(cleaned.get(), 1);
    assert_eq!(
        count.borrow().as_ref().unwrap().set(3),
        Err(ReactiveError::Disposed)
    );
}
#[test]
fn resource_latest_wins_cancel_disposal_and_keyed_epoch() {
    let runtime = Runtime::new();
    let owner = runtime.owner();
    let scope = owner.scope();
    let resource = Resource::<u32>::new(&scope, "data").unwrap();
    let old = resource.begin().unwrap();
    let same = Resource::<u32>::new(&scope, "data").unwrap();
    let new = same.begin().unwrap();
    assert!(!old.resolve(Ok(1)).unwrap());
    assert!(new.resolve(Err("retry".into())).unwrap());
    assert_eq!(resource.get(), ResourceState::Error("retry".into()));
    let request = resource.begin().unwrap();
    resource.cancel().unwrap();
    assert!(!request.resolve(Ok(3)).unwrap());
    assert_eq!(resource.get(), ResourceState::Idle);
    let request = resource.begin().unwrap();
    drop(owner);
    assert_eq!(request.resolve(Ok(4)), Err(ReactiveError::Disposed));
}
#[test]
fn typed_boundaries_retry_and_signal_recovery() {
    let trigger = Rc::new(RefCell::new(None::<Signal<bool>>));
    let retry = Rc::new(RefCell::new(None::<Retry>));
    let tree = ViewTree::new({
        let (trigger, retry) = (trigger.clone(), retry.clone());
        move |cx| {
            let trigger = trigger.clone();
            let retry = retry.clone();
            Ok(cx.boundary(
                "boundary",
                move |error, handle| {
                    assert_eq!(error.message, "failed");
                    *retry.borrow_mut() = Some(handle);
                    VElement::new("p").child("retry").build()
                },
                move |cx| {
                    let fail = cx.signal("fail", || true)?;
                    *trigger.borrow_mut() = Some(fail.clone());
                    if fail.get() {
                        Err(ErrorInfo::new("failed"))
                    } else {
                        Ok(VElement::new("p").child("recovered").build())
                    }
                },
            ))
        }
    });
    tree.flush().unwrap();
    trigger.borrow().as_ref().unwrap().set(false).unwrap();
    tree.flush().unwrap();
    retry.borrow().as_ref().unwrap().retry().unwrap();
    tree.flush().unwrap();
    fn text(node: &VNode) -> String {
        match node {
            VNode::Text(t) => t.clone(),
            VNode::Element(e) => e.children.iter().map(text).collect(),
            VNode::Fragment { children, .. } => children.iter().map(text).collect(),
            VNode::Component(c) => text(&c.rendered),
        }
    }
    assert_eq!(text(&tree.snapshot()), "recovered");
    let handle = retry.borrow().as_ref().unwrap().clone();
    drop(tree);
    assert_eq!(handle.retry(), Err(ReactiveError::Disposed));
}

#[test]
fn phased_effects_observe_commits_and_feedback_is_bounded() {
    let runtime = Runtime::new();
    let owner = runtime.owner();
    let signal = owner.scope().signal("x", || 0).unwrap();
    let ran = Rc::new(Cell::new(false));
    {
        let ran = ran.clone();
        owner
            .scope()
            .effect(move || {
                ran.set(true);
                None
            })
            .unwrap();
    }
    runtime.flush_computations().unwrap();
    assert!(!ran.get());
    runtime.flush_effects().unwrap();
    assert!(ran.get());
    {
        let signal = signal.clone();
        owner
            .scope()
            .effect(move || {
                signal.set(signal.get() + 1).unwrap();
                None
            })
            .unwrap();
    }
    let mut detected = false;
    for _ in 0..150 {
        if runtime.flush_computations().is_err() || runtime.flush_effects().is_err() {
            detected = true;
            break;
        }
    }
    assert!(detected);
}
#[test]
fn memo_recreated_with_new_props_and_fallible_effect_diagnostics() {
    let runtime = Runtime::new();
    let owner = runtime.owner();
    let scope = owner.scope();
    assert_eq!(scope.memo("prop", || 1).unwrap().get(), 1);
    assert_eq!(scope.memo("prop", || 2).unwrap().get(), 2);
    scope
        .try_effect(|| Err("recoverable effect failure".into()))
        .unwrap();
    runtime.flush().unwrap();
    assert_eq!(
        runtime.take_errors(),
        vec![ReactiveError::Effect("recoverable effect failure".into())]
    );
    let signal = scope.signal("pure", || 0).unwrap();
    let memo = scope
        .memo("no-write", move || {
            assert_eq!(signal.set(1), Err(ReactiveError::MutationDuringComputation));
            signal.get()
        })
        .unwrap();
    assert_eq!(memo.get(), 0);
}

#[test]
fn removed_scopes_survive_until_commit_and_can_be_restored_after_rejected_update() {
    let toggle = Rc::new(RefCell::new(None::<Signal<bool>>));
    let child = Rc::new(RefCell::new(None::<Signal<u32>>));
    let tree = ViewTree::new({
        let (toggle, child) = (toggle.clone(), child.clone());
        move |cx| {
            let visible = cx.signal("visible", || true)?;
            *toggle.borrow_mut() = Some(visible.clone());
            if visible.get() {
                let child = child.clone();
                Ok(cx.component("child", move |cx| {
                    let value = cx.signal("value", || 4)?;
                    *child.borrow_mut() = Some(value.clone());
                    Ok(VElement::new("p").child(value.get().to_string()).build())
                }))
            } else {
                Ok(VElement::new("p").child("gone").build())
            }
        }
    });
    tree.flush().unwrap();
    let handle = child.borrow().as_ref().unwrap().clone();
    toggle.borrow().as_ref().unwrap().set(false).unwrap();
    tree.flush_views().unwrap();
    assert_eq!(handle.get(), 4); // caller has not committed the candidate tree
    toggle.borrow().as_ref().unwrap().set(true).unwrap();
    tree.flush_views().unwrap();
    tree.commit();
    handle.set(9).unwrap();
    assert_eq!(child.borrow().as_ref().unwrap().get(), 9);
    toggle.borrow().as_ref().unwrap().set(false).unwrap();
    tree.flush_views().unwrap();
    tree.commit();
    assert_eq!(handle.set(10), Err(ReactiveError::Disposed));
}

#[test]
fn shared_signals_can_notify_consumers_from_separate_runtimes() {
    let a = Runtime::new();
    let b = Runtime::new();
    let owner_a = a.owner();
    let owner_b = b.owner();
    let signal = owner_a.scope().signal("shared", || 0).unwrap();
    let runs = Rc::new(Cell::new(0));
    for scope in [owner_a.scope(), owner_b.scope()] {
        let (signal, runs) = (signal.clone(), runs.clone());
        scope
            .effect(move || {
                signal.get();
                runs.set(runs.get() + 1);
                None
            })
            .unwrap();
    }
    a.flush().unwrap();
    b.flush().unwrap();
    assert_eq!(runs.get(), 2);
    signal.set(1).unwrap();
    a.flush().unwrap();
    b.flush().unwrap();
    assert_eq!(runs.get(), 4);
}

#[test]
fn descendant_failures_reach_nearest_boundary_and_retry_keeps_other_components() {
    let flag = Rc::new(RefCell::new(None::<Signal<bool>>));
    let retry = Rc::new(RefCell::new(None::<Retry>));
    let siblings = Rc::new(Cell::new(0));
    let tree = ViewTree::new({
        let (flag, retry, siblings) = (flag.clone(), retry.clone(), siblings.clone());
        move |cx| {
            let fail = cx.signal("fail", || true)?;
            *flag.borrow_mut() = Some(fail.clone());
            let retry = retry.clone();
            let boundary = cx.boundary(
                "boundary",
                move |_, handle| {
                    *retry.borrow_mut() = Some(handle);
                    VNode::text("fallback")
                },
                move |cx| {
                    let fail = fail.clone();
                    Ok(cx.component("descendant", move |_| {
                        if fail.get() {
                            Err(ErrorInfo::new("nested failure"))
                        } else {
                            Ok(VNode::text("healthy"))
                        }
                    }))
                },
            );
            let siblings = siblings.clone();
            let sibling = cx.component("sibling", move |_| {
                siblings.set(siblings.get() + 1);
                Ok(VNode::text("stable"))
            });
            Ok(VElement::new("main").child(boundary).child(sibling).build())
        }
    });
    tree.flush().unwrap();
    assert_eq!(siblings.get(), 1);
    flag.borrow().as_ref().unwrap().set(false).unwrap();
    retry.borrow().as_ref().unwrap().retry().unwrap();
    tree.flush().unwrap();
    assert_eq!(siblings.get(), 1);
}
