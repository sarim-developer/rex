# Milestone 8 performance measurements

Measured on 2026-12-06, Apple M4, macOS arm64, Rust 1.92.0. These are short runs on a shared development machine. They provide a reproducible baseline, not deployment capacity certification or a claim that REX outperforms other frameworks.

## Native operations

Command: `cargo bench -p rex --bench production --offline`. Workspace release profile: opt-level s, LTO enabled, one codegen unit. Each operation gets 100 warmup calls followed by 25 samples of 1,000 operations (10,000 for route matching). Inputs are constructed before timing and results pass through `black_box`. Timings include validation, reconciliation and output allocations for each operation; they exclude browser DOM application.

| Operation | Median per operation | p95 per sample |
| --- | ---: | ---: |
| Diff 100 unchanged keyed rows | 12.48 µs | 17.38 µs |
| Diff 100 keyed rows, rotate by one | 55.13 µs | 55.88 µs |
| Diff 100 keyed rows, reverse | 40.22 µs | 40.80 µs |
| Serialize 100 rows to HTML | 4.81 µs | 4.87 µs |
| Serialize 100 rows with hydration markers | 5.61 µs | 5.81 µs |
| Match dynamic path against 100 routes | 0.70 µs | 0.70 µs |

[Raw native results](benchmarks/milestone-8-native.json) include exact values, build settings and Cargo.lock digest. A sample is a batch average; its p95 is not individual-call tail latency. The reversal/rotation cost reflects this particular algorithm/data structure and should not be generalized to other trees. Keyed reconciliation still simulates moves with vectors and is not guaranteed linear-time.

## HTTP SSR

A native release multipage server rendered `/dashboard?initial=7`. The benchmark used Python HTTP/1 connections to loopback, reading the complete server-rendered response, with no TLS, database or browser. Each client warmed its persistent connection with five requests, then clients collectively measured 500 requests. Run:

```sh
python3 tests/production/http_benchmark.py \
  --url 'http://127.0.0.1:3000/dashboard?initial=7' \
  --output /tmp/rex-http.json
```

| Clients | Measured requests | Median | p95 | Observed requests/sec including warmup |
| --- | ---: | ---: | ---: | ---: |
| 1 | 500 | 0.114 ms | 0.131 ms | 8,512 |
| 8 | 500 | 0.479 ms | 0.797 ms | 15,486 |

[Raw HTTP results](benchmarks/milestone-8-http.json) contain environment and methodology. This extremely short run measures both the local load generator and server. Startup, cold caches, long-running saturation, memory profiling, hostile clients, large documents, public networks and real application I/O are unmeasured. Browser hydration time and Web Vitals remain unbenchmarked. Measure your actual workload before choosing limits or scaling.
