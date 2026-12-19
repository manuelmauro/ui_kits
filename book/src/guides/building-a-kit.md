# Building a kit on headless_ui

> **Planned.** This page isn't written yet.

What a third kit has to do to sit on the headless core, from headless_ui's own contract: add `HeadlessUiPlugin`, require `VisualState` and `ContentInk` on its looked widgets, ease its look towards the `VisualState` in `UiPhase::Looks`, paint content through `ContentPainter` whenever it writes a widget's ink, and keep `FocusRing` and `OverscrollGlow` in step with its palette.
