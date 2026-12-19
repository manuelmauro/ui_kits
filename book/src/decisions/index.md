# Architecture decisions

The reasons behind the kits' design are kept as architecture decision
records (ADRs) in
[`docs/adr`](https://github.com/manuelmauro/ui_kits/tree/main/docs/adr).
The ADRs are the source of truth. This page doesn't restate them. It
says what each one decides, in a sentence, and which pages of the book
it shapes, so you know which one to open.

Each record has a status: *proposed* while it is still open to change,
*accepted* once it is settled. The statuses below are the ones the
records give themselves.

## Accepted

| Decision | In a sentence | Shapes |
| --- | --- | --- |
| [Mobile-first UI in real dp with responsive layout](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/mobile-first-dp-layout.md) | Every size is in dp at `UiScale` 1, layouts adapt to window size classes, the UI scales down only as a bounded fallback, and type follows the OS text size. | [Mobile-first dp layout](../concepts/dp-layout.md), [Window classes](../guides/window-classes.md), [Tokens](../reference/tokens.md) |
| [The kit owns the used layer](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md) | Games colour nodes through components the kit defines (a widget's `Skin`, a node's `Paint<C>`), and only the kit writes Bevy's colour components and `Outline`. The hold model keeps only what must reach nodes the kit doesn't paint. **Accepted, landing in slices; none has landed yet.** | [Values the game writes](../concepts/values-the-game-writes.md), [The frame schedule](../concepts/frame-schedule.md) |

## Proposed

| Decision | In a sentence | Shapes |
| --- | --- | --- |
| [Kits share a headless core](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/shared-headless-core.md) | The repository is a workspace: headless_ui holds all behaviour that doesn't depend on a look, and neon_ui and pastel_ui are looks drawn over it. | [The headless core and skins](../concepts/headless-core-and-skins.md), [Building a kit](../guides/building-a-kit.md) |
| [Order the kits' systems by phases](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/order-the-kits-systems-by-phases.md) | One public `UiPhase` set enum, configured once, files every kit system into one phase of the frame, and the kits order phases, not pairs of systems. | [The frame schedule](../concepts/frame-schedule.md), [UiPhase](../reference/ui-phase.md) |
| [Hold back what others write](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/hold-back-what-others-write.md) | What the kit overrides on a node the game writes too is held back: one record per node per thing held, counting its holders exactly, with the latest write put back once the last holder lets go. Its colour and outline parts are superseded by *The kit owns the used layer* once that lands. | [Values the game writes](../concepts/values-the-game-writes.md) |
| [Follow one finger per drag area](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/follow-one-finger-per-drag-area.md) | A scroll, swipe or carousel follows one finger at a time and hands its drag to a finger left on it. Once an area has the gesture, the controls under every finger on it are held off. | [Taps, drags and drag areas](../concepts/drag-areas.md) |
| [Popups are roots under their owner](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/popups-are-roots-under-their-owner.md) | A popup stays a UI root of its own, tied to its owner by `PopupOf`, and what applies to everything under a node (a fade, a focus-within ring) follows `PopupOf` as it follows `ChildOf`. | [Popups](../concepts/popups.md) |
| [Measure performance in three layers](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/measure-performance-in-three-layers.md) | Per-frame work is pinned with counts in the tests, frames are timed and weighed headless in `benches`, and real rendering is measured in a scripted showcase run. Only the counts can fail a check. | [Measuring performance](../contributing/performance.md) |

## Reading them locally

The records are managed with [arkouda](https://github.com/manuelmauro/arkouda).
From a checkout:

```sh
arkouda list -l                                  # every record, its type and status
arkouda section the-kit-owns-the-used-layer      # one record's decision
```

The index the records keep themselves is
[`docs/adr/index.md`](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/index.md).
[Recording a decision](../contributing/recording-a-decision.md) will
cover how to add one.
