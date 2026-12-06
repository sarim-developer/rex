//! Repeatable native microbenchmarks; excludes browser, network and cold startup.
use rex::{prelude::*, router::RouteSet};
use std::{hint::black_box, time::Instant};
fn tree(order: impl IntoIterator<Item = usize>) -> Element {
    let mut root = VElement::new("ul");
    for item in order {
        root = root.child(
            VElement::new("li")
                .child(format!("row {item}"))
                .build()
                .with_key(item),
        );
    }
    root.build()
}
fn measure(name: &str, iterations: usize, mut operation: impl FnMut()) {
    for _ in 0..100 {
        operation();
    }
    let mut samples = Vec::with_capacity(25);
    for _ in 0..25 {
        let start = Instant::now();
        for _ in 0..iterations {
            operation();
        }
        samples.push(start.elapsed().as_nanos() as f64 / iterations as f64);
    }
    samples.sort_by(f64::total_cmp);
    println!("{{\"name\":\"{name}\",\"iterations_per_sample\":{iterations},\"samples\":25,\"median_ns\":{:.1},\"p95_ns\":{:.1}}}",samples[12],samples[23]);
}
fn main() {
    let original = tree(0..100);
    let rotated = tree((1..100).chain([0]));
    let reversed = tree((0..100).rev());
    measure("diff_100_unchanged", 1000, || {
        black_box(rex::vdom::diff(black_box(&original), black_box(&original)).unwrap());
    });
    measure("diff_100_rotate", 1000, || {
        black_box(rex::vdom::diff(black_box(&original), black_box(&rotated)).unwrap());
    });
    measure("diff_100_reverse", 1000, || {
        black_box(rex::vdom::diff(black_box(&original), black_box(&reversed)).unwrap());
    });
    measure("html_100_rows", 1000, || {
        black_box(rex::render_to_string(black_box(&original)).unwrap());
    });
    measure("hydration_html_100_rows", 1000, || {
        black_box(rex::render_hydratable(black_box(&original)).unwrap());
    });
    let patterns = (0..100)
        .map(|n| format!("/section{n}/:id"))
        .collect::<Vec<_>>();
    let routes = RouteSet::new(&patterns).unwrap();
    measure("resolve_100_routes", 10000, || {
        black_box(routes.resolve(black_box("/section99/rust%20web")).unwrap());
    });
}
