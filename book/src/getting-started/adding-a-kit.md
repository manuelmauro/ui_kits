# Adding a kit to a game

> **Planned.** This page isn't written yet.

How a game depends on a kit before the crates are published: by git revision, with `neon_ui` or `pastel_ui` (and `headless_ui`, if it orders systems against the phases) pinned to one `rev`, and the Bevy features the game must turn on itself, since the kits enable only what they use and leave rendering and a window backend to the game. It will cover the plugin groups (`NeonUiPlugins`, `PastelUiPlugins`), what they add that `DefaultPlugins` leaves out, how to disable `ResponsivePlugin` in a game that sets `UiScale` itself, and loading the fonts before the first screen.
