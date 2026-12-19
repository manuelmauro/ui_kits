# Writing a skin

> **Planned.** This page isn't written yet.

Making a game's own `Skin`: four `Look`s (idle, hover, press, disabled) built from the kit's looks with struct update syntax, `Skin::still` for something that doesn't react to the pointer, `skin::skinned` to draw any node with a skin, and `SkinEasing` for how fast looks ease. Each kit's `Look` has its own fields: glows and a stripe in neon, patterns, shadows, lift and tilt in pastel.
