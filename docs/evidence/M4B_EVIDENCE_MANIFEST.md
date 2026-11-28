# M4B Evidence Manifest Template

> Template only. Do not prefill PASS, measurements, screenshots, or native outcomes before the relevant work
> package has produced and reviewed them.

## Identity

| Field                 | Value |
| --------------------- | ----- |
| Work package          |       |
| Baseline commit       |       |
| Implementation commit |       |
| Date                  |       |
| Environment           |       |
| Windows build         |       |
| Filesystem            |       |
| Build profile         |       |
| Feature flags         |       |

## Change and authority inventory

| Field             | Value |
| ----------------- | ----- |
| Changed files     |       |
| Public interface  |       |
| Dependencies      |       |
| Command inventory |       |
| Write boundary    |       |

## Verification record

| Field                   | Value |
| ----------------------- | ----- |
| Automated tests         |       |
| Native validation       |       |
| Benchmark               |       |
| Fixtures                |       |
| Screenshots / artifacts |       |
| Privacy review          |       |
| Safety review           |       |
| Known failures          |       |
| Untested combinations   |       |
| Stop conditions         |       |
| Residual risks          |       |
| Reviewer                |       |
| Acceptance result       |       |

## Evidence rules

Each work package cites its own baseline and implementation checkpoint. Benchmark entries state data scale,
cold/hot condition, sample count, and raw-result path. Native artifacts must be redacted. Do not include a
private application list, registry dump, full filesystem path, or raw command. This manifest records milestone
work only; it is not M6 release evidence.
