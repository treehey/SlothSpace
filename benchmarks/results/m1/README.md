# M1 Windows scan benchmark — coverage run v1 (2026-07-13)

This directory records a low-disk coverage run of the M1 real-filesystem scanner.
It is not a release performance claim: the executable used the Rust `debug`
profile, each fixture has one measured scan and no warm-up, and the Windows file
cache was not flushed. The JSONL records label these conditions explicitly.

## Source and environment

- Base revision: `589e821248ebca60acf0fb077f339a28fb2e2b00` with uncommitted M1 work.
- Product version: `0.1.0`; JSONL schema version: `1`.
- This coverage executable was built with `rustc 1.97.0`. That is not the
  repository MSRV gate: final validation must run separately with exact Rust
  `1.88`, as declared by the workspace.
- Windows/x86_64, 32 logical processors.
- Processor: `AMD64 Family 25 Model 97 Stepping 2, AuthenticAMD`.
- Fixture volume: NTFS with hard-link support.
- Scan limits: 4 workers, work/result/event queue capacities 8/8/64,
  entry chunk size 256.
- Memory was sampled every 1 ms from the current benchmark process.
- OS version is intentionally unrecorded because this run did not add an
  external system probe. No username, absolute path, or stable machine identity
  is present in the artifacts.

The four original schema-v1 JSONL files predate compiler-field capture, so they
do not contain `rustCompiler` or `declaredRustVersion` and have not been edited
after the run. The benchmark source now records both fields for subsequent runs;
the checksums below continue to cover the original artifacts exactly.

The fixture generator creates a unique direct child of the process temporary
directory and writes `.slothspace-benchmark-owned-v1`. Before scanning and
cleanup it revalidates the marker, the process-specific directory name, object
types, and canonical parent. After every profile, the JSONL cleanup record says
the marker was verified and the fixture was removed; a separate wildcard check
also found zero remaining `slothspace-m1-benchmark-*` directories.

## Coverage results

| Profile      | Entries | Generate (ms) | First node (ms) | Total scan (ms) | Sampled peak WS (MiB) | Cancel response (ms) |
| ------------ | ------: | ------------: | --------------: | --------------: | --------------------: | -------------------: |
| small        |     100 |        57.922 |           1.184 |           9.924 |                 6.023 |                2.949 |
| medium       |  10,000 |     7,010.791 |           2.116 |         144.918 |                16.402 |                2.704 |
| large        | 100,000 |    73,807.689 |           5.807 |       1,186.637 |                91.602 |                4.367 |
| pathological |  10,000 |     6,391.439 |           4.490 |         345.406 |                16.676 |                2.090 |

Every measured scan ended `completed` with zero issues, zero lingering workers,
one terminal event, and no events after terminal. Every independent cancellation
sample ended `cancelled` with the same terminal/event/issue invariants.

Measured-scan runtime peaks are listed as
`queued directories / outstanding directories / buffered chunks / buffered
outcomes / event queue depth`:

- small: `8 / 10 / 3 / 27 / 10`
- medium: `8 / 12 / 3 / 297 / 60`
- large: `8 / 12 / 4 / 553 / 28`
- pathological: `8 / 12 / 3 / 256 / 33`

The pathological fixture included 448 wide directories, 64 nested directories,
long and Unicode names, zero-length files, and 36 hard links. The large fixture
wrote about 2.89 MiB of payload; its temporary disk use was dominated by NTFS
metadata. Before running, temporary peak use was conservatively estimated at
about 0.15–0.5 GiB. Each profile was removed before the next began.

## Commands used

The existing debug executable was reused to avoid creating a separate release
target while disk space was constrained:

```powershell
target\debug\examples\m1_scan_benchmark.exe --profile small --samples 1 --warmups 0
target\debug\examples\m1_scan_benchmark.exe --profile medium --samples 1 --warmups 0
target\debug\examples\m1_scan_benchmark.exe --profile large --samples 1 --warmups 0
target\debug\examples\m1_scan_benchmark.exe --profile pathological --samples 1 --warmups 0
```

For a future comparable performance baseline, use a release build and retain at
least three measured samples after one warm-up. This was not run here:

```powershell
cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile small --samples 3 --warmups 1
cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile medium --samples 3 --warmups 1
cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile large --samples 3 --warmups 1
cargo run -p slothspace-desktop --example m1_scan_benchmark --release -- --profile pathological --samples 3 --warmups 1
```

## Artifact checksums

| File                                           | SHA-256                                                            |
| ---------------------------------------------- | ------------------------------------------------------------------ |
| `windows-debug-small-v1-20260713.jsonl`        | `8f72dd83937bf0b4b48d300d674399e131af1bd0c6cf188c8b5443d754b41083` |
| `windows-debug-medium-v1-20260713.jsonl`       | `4ff7c8186fd65e354bed96d744a64a09f2be54d568fdaa86e876cb23525db7b5` |
| `windows-debug-large-v1-20260713.jsonl`        | `82c045756cfeef39bdfa9f3e212a3e12e6150fa0dc2b999e0de8b3f44f9f139c` |
| `windows-debug-pathological-v1-20260713.jsonl` | `798470aa961750dbd24fb741a5ebf024de480fecfddebb3e1c86540c35497e9a` |
