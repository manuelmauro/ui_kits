# Using the kits beside bevy_feathers

> **Planned.** This page isn't written yet.

Adding a kit to a game that also uses Bevy's own `bevy_feathers`: disabling the `TabNavigationPlugin` and `CursorIconPlugin` the kit's plugin group adds, which `FeathersPlugins` adds too, and where the two models of colour differ (feathers' `Propagate<TextColor>` and the kit's content painting would fight over a node that has both).
