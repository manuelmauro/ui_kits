# Taps, drags and drag areas

> **Planned.** This page isn't written yet.

How scrolls, page swipes and carousels share the finger with the controls inside them. A control activates on a tap (when the finger lifts on it; sliding off cancels), a drag past `DRAG_SLOP` scrolls without pressing what it started on, and an area follows one finger at a time, handing its drag to a finger left on it. It will explain which controls an area holds off, why they still look enabled, what `ActivateOnPress` does inside and outside an area, and how nested areas pick who takes a gesture, from the [one-finger ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/follow-one-finger-per-drag-area.md).
