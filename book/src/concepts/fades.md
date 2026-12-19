# Fades and inert subtrees

> **Planned.** This page isn't written yet.

`FadeOut`: what it fades (every colour Bevy's UI draws, on the node and everything under it, popups included), what it makes inert from its first frame (off the pointer, out of the tab order and directional navigation, focus let go, hidden from screen readers, as HTML's `inert`), how fades inside fades multiply, what removing one puts back, and `AfterFade::Stay` against `AfterFade::Despawn`. It will mark which parts change when the [used-layer slices](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/the-kit-owns-the-used-layer.md) land, when a node coloured only with raw components stops fading.
