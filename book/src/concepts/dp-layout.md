# Mobile-first dp layout

> **Planned.** This page isn't written yet.

The units and minimums both kits keep: every size in dp (Bevy's logical pixels) at `UiScale` 1, touch targets of at least `TARGET_MIN` (48 dp) both ways, no text under 12 sp, the type tokens in rem scaled by the player's `TextScale` (1.0 to 2.0), the `WindowClass` size classes (compact, medium, expanded, as in Material 3), and the bounded fallback scale under `MIN_LAYOUT_WIDTH` (360 dp), never below ×0.85. It summarises the accepted [mobile-first ADR](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/mobile-first-dp-layout.md) for someone laying out a screen.
