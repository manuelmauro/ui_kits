# Architecture decisions

The reasons behind the kits' design are kept as architecture decision
records (ADRs) in
[`docs/adr`](https://github.com/manuelmauro/ui_kits/tree/main/docs/adr).
The ADRs are the source of truth. This page doesn't restate them. It
says what each one decides, in a sentence, and which pages of the book
it shapes, so you know which one to open. A page not written yet links
to its plan.

Each record states its own status (proposed, accepted or superseded)
at its top, and that status changes as decisions settle and slices land,
so this page doesn't repeat it: open the record for the current one. The
index the records keep themselves is
[`docs/adr/index.md`](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/index.md).

| Decision | In a sentence | Shapes |
| --- | --- | --- |
| [Mobile-first UI in real dp with responsive layout](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/mobile-first-dp-layout.md) | Every size is in dp at `UiScale` 1, layouts adapt to window size classes, the UI scales down only as a bounded fallback, and type follows the OS text size. | [Mobile-first dp layout](../contributing/planned-pages.md#mobile-first-dp-layout), [Window classes](../contributing/planned-pages.md#window-classes-and-narrow-windows), [Tokens](../contributing/planned-pages.md#tokens) |
| [The kit owns the used layer](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md) | Games colour nodes through components the kit defines (a widget's `Skin`, a node's `Paint<C>`), and only the kit writes Bevy's colour components and `Outline`. The hold model keeps only what must reach nodes the kit doesn't paint, and a fade dims only what the kit paints. All its slices have landed. | [Values the game writes](../concepts/values-the-game-writes.md), [The frame schedule](../concepts/frame-schedule.md) |
| [Kits share a headless core](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/shared-headless-core.md) | The repository is a workspace: headless_ui holds all behaviour that doesn't depend on a look, and neon_ui and pastel_ui are looks drawn over it. | [The headless core and skins](../concepts/headless-core-and-skins.md), [Building a kit](../contributing/planned-pages.md#building-a-kit-on-headless_ui) |
| [Order the kits' systems by phases](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/order-the-kits-systems-by-phases.md) | One public `UiPhase` set enum, configured once, files every kit system into one phase of the frame, and the kits order phases, not pairs of systems. | [The frame schedule](../concepts/frame-schedule.md), [UiPhase](../contributing/planned-pages.md#uiphase) |
| [Hold back what others write](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/hold-back-what-others-write.md) | What the kit overrides on a node the game writes too is held back: one record per node per thing held, counting its holders exactly, with the latest write put back once the last holder lets go. Its colour and outline parts are superseded by *The kit owns the used layer*. | [Values the game writes](../concepts/values-the-game-writes.md) |
| [Follow one finger per drag area](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/follow-one-finger-per-drag-area.md) | A scroll, swipe or carousel follows one finger at a time and hands its drag to a finger left on it. Once an area has the gesture, the controls under every finger on it are held off. | [Taps, drags and drag areas](../contributing/planned-pages.md#taps-drags-and-drag-areas) |
| [Popups are roots under their owner](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/popups-are-roots-under-their-owner.md) | A popup stays a UI root of its own, tied to its owner by `PopupOf`, and what applies to everything under a node (a fade, a focus-within ring) follows `PopupOf` as it follows `ChildOf`. | [Popups](../contributing/planned-pages.md#popups) |
| [Animations ask for the frames they move in](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/animations-ask-for-their-frames.md) | Every kit animation that moves on its own writes Bevy's `RequestRedraw` in each frame after which it is still on its way, and in no other, and moves by the real clock, so a reactive app draws it to its end and a game's pacing needs no guess at the kit's state. A game that caps its frame rate clears the requests after reading them. | [Frame pacing](../concepts/frame-pacing.md) |
| [Fling as Android flings](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/fling-as-android-flings.md) | A game gets one fling on every platform, Android's: its velocity tracker's least-squares fit, clamped to 8000 dp/s an axis, and `OverScroller`'s spline, which stops crisply where the old exponential glide crept; one release estimator for scrolls, page swipes and carousels, whose stop takes a whole idle frame as well as 40 ms. A fling per platform was considered and rejected. | [Scrolling content](../contributing/planned-pages.md#scrolling-content), [Carousels and page swipes](../contributing/planned-pages.md#carousels-and-page-swipes) |
| [Measure performance in three layers](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/measure-performance-in-three-layers.md) | Per-frame work is pinned with counts in the tests, frames are timed and weighed headless in `benches`, and real rendering is measured in a scripted showcase run. Only the counts can fail a check. | [Measuring performance](../contributing/planned-pages.md#measuring-performance) |
