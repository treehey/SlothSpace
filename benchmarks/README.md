# Benchmarks

SlothSpace benchmarks use deterministic, process-owned synthetic fixtures. Every result must record enough of the
fixture, hardware, operating system, source revision, build profile, cache condition, warm-up count and sample count
to interpret it. Never commit a personal filesystem inventory.

## Available results

- [M1 Windows scan coverage run](./results/m1/README.md): small (100 entries), medium (10,000), large (100,000) and
  pathological (10,000) fixtures, including first result, total scan time, sampled working set, cancellation response
  and bounded-queue high-water marks.
- [M2 Space Map closing measurements](./results/m2/README.md): 10k unaggregated stress, 100k product degradation,
  native WebView2 frame/keyboard samples, DPR 2 coverage and a process-tree memory snapshot. Each record distinguishes
  logical fixture count, visible regions and measured surface.

The M1 data is deliberately labelled **coverage**, not a release performance baseline: it used `rustc 1.97.0` in the
debug profile, one measured sample per fixture, no warm-up and an uncontrolled Windows file cache. Exact Rust 1.88 is
validated separately as the repository MSRV. The values must not be advertised as “fast”, “million-node smooth” or
compared with other products.

## Planned measurements

- file-tree aggregation throughput and peak memory;
- treemap layout latency beyond the M2 100k product-policy baseline;
- snapshot diff throughput;
- incremental scan-to-first-layout and resize input responsiveness;
- search latency, snapshot persistence/comparison time and SQLite database size.

M0 synthetic layout numbers and M1 debug coverage numbers are not release claims. A comparable performance baseline
needs a release build, repeat samples, recorded cache conditions and the same fixture/schema version.
