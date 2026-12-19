# Measuring performance

> **Planned.** This page isn't written yet.

The three layers in which the kits' cost is measured, from the [performance ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/measure-performance-in-three-layers.md): counts of per-frame work pinned in the tests (the only layer that can fail a check), frame times and memory headless in `benches` (`just bench`, `just bench-memory`), and real rendering in a scripted showcase run (`just bench-render`), with how to compare a change against a baseline.
