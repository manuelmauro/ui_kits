# The headless core and skins

Every widget in the kits has two halves: what it does and how it looks.
What it does lives in **headless_ui**, the headless core. How it looks
lives in a **kit**, neon_ui or pastel_ui. This page explains where the
line between them runs and what crosses it. Once you know that, you
know which crate to look in for any behaviour, and why the two kits
never drift apart.

## What the core holds

headless_ui holds everything that doesn't depend on a look:

- **headless widgets** for what Bevy's `bevy_ui_widgets` lacks: `Stepper`,
  `Pager`, `PageSwipe`, `Carousel`, `Choice` and `Dropdown`, in the
  `headless` module;
- **scrolling**: `Scroll`, a column that scrolls by touch drag and wheel,
  flings as Android's lists do, on every platform, and lets the controls
  in it activate on a tap; and
  `overscroll`, the glow at an edge pulled past its end;
- **fades**: `FadeOut`, which fades a node and everything under it,
  whatever its look, from their paints;
- **popups**: `PopupOf`, a layer over the window that is a UI root of its
  own and still belongs under the node it is for;
- **focus rings**, the **safe area**, the **window classes** of
  `layout`, the mobile-first **tokens** and `TextScale`, screen-reader
  names (`a11y`), and WCAG contrast (`color`);
- **interaction states**: the `VisualState` a look follows (more on that
  below);
- **the frame schedule**: the `UiPhase`s every system of every kit runs
  in (see [The frame schedule](frame-schedule.md)).

The core knows no palette, no skin and no face. Some pieces of it have
to draw something anyway: a focus ring, or the overscroll glow. Those
draw with a resource (`FocusRing`, `OverscrollGlow`) that the kit keeps
in step with its palette.

The kits re-export every shared module a game uses under the same
paths: `a11y`, `anim`, `focus`, `grip`, `headless`, `interaction`,
`layout`, `overscroll`, `paint`, `popup`, `redraw`, `safe_area`,
`schedule` and `scroll` (the kit's own `scroll` re-exports the shared
one and adds the kit's scroll, `NeonScroll` or `PastelScroll`). The
tokens and colour helpers come through each kit's `theme`. So `neon_ui::headless::Stepper` and
`pastel_ui::headless::Stepper` are the same type, and a game names only
its kit, never headless_ui.

## What a kit adds

A kit is a look drawn over the core:

- a `Palette` of roles and a `Tint` for each colour it is given (a role,
  such as `Tint::CHROME`, or a fixed colour);
- its faces, in a `Fonts` resource;
- **skins**: a `Skin` is four `Look`s, one each for idle, hover, press
  and disabled, and a skinned widget eases between them;
- **controls**: scene components such as `NeonTextButton`,
  `NeonCheckbox`, `NeonStepper` or `PastelChoice`, which put a look on
  the headless parts;
- containers and extras of its own: neon's charts and displays, pastel's
  patterns and calligraphy.

Both kits use the same role names (chrome, pointer, forward) and the same
control conventions, so code written against one reads naturally against
the other.

## A control, taken apart

Take neon's stepper. Its scene is the headless `Stepper` part with a row
under it: a key on each side and the value between them.

```text
NeonStepper      + Stepper            the part: value, min, max
├── NeonTextButton "-"  + StepperKey::Down
├── text               + StepperValue    shows the value
└── NeonTextButton "+"  + StepperKey::Up
```

The core does the stepping. A tap on a `StepperKey` triggers
`ValueChange<i64>` on the stepper, with the value one step over, and the
core disables a key when the stepper is at that end of its range. The
kit only draws: the keys are `NeonTextButton`s in the `skin::KEY` skin,
and the value is text in neon's display face. pastel's `PastelStepper`
sits over the same `Stepper` and `StepperKey`, so it steps, locks its
keys and reports changes exactly as neon's does.

That is why the [quick start](../getting-started/quick-start.md) sets a
stepper's value by patching `Stepper { value: 3, min: 1, max: 5 }` and not
through a prop: the value belongs to the part, and the part belongs to the
core.

## The seam: `VisualState` and `ContentInk`

Two components cross the line between core and kit.

**`VisualState`** is what a look should show: `Idle`, `Hovered`,
`Pressed` or `Disabled`. The core works it out in every frame, for every
widget that has one, from the mouse, the fingers, the keyboard, and the
drag areas that hold a control off while a finger scrolls. Disabled
comes first, then pressed, then hovered. A control a scroll holds off
still *looks* enabled: the scroll is only borrowing it.

**`ContentInk`** is the colour a widget paints what is inside it with:
its text, its `InkIcon`s and its `InkMark`s (re-exported by the kits
as `skin::SkinIcon`, and `skin::SkinStripe` in neon or `skin::SkinMark`
in pastel). The core's `ContentPainter`
walks down from the widget and colours each one, stopping at nested
widgets (they paint their own content) and at `OwnTextColor`, which
keeps the ink off the node it is on and everything under it: text,
icons and marks alike. Each part is given the ink as an `Inked<C>` of
the colour it is drawn in: a text as its `Inked<TextColor>`, an icon as
its `Inked<ImageTint>` and a mark as its `Inked<BorderColor>`, which the
kit draws
over the part's own paint, and takes back as the part leaves (see
[Values the game writes](values-the-game-writes.md#colours-the-kit-owns-the-used-layer)).

The whole contract between a look and the core has five steps. A kit
adds `HeadlessUiPlugin` once (more than one kit may: it sets up once),
and its skin requires both components, so every skinned widget has
them. Then, in each frame, the kit:

1. reads the widget's `VisualState`, worked out in
   `UiPhase::VisualStates`;
2. eases the widget's look towards that state's `Look`, at the rate
   `SkinEasing` sets, in `UiPhase::Looks`;
3. writes the widget's fill, frame and shadow as its paints
   (`Paint<BackgroundColor>`, `Paint<BorderColor>`, `Paint<BoxShadow>`,
   which the kit draws: see
   [Values the game writes](values-the-game-writes.md#colours-the-kit-owns-the-used-layer)),
   and its `ContentInk`, and paints the content with that ink in the
   same system, as each part's cover (its `Inked<C>`).

And it keeps `FocusRing` and `OverscrollGlow` in step with its palette,
as above. A third kit would follow the same steps. headless_ui's README
lists them, and a guide that walks through them,
[Building a kit on headless_ui](../contributing/planned-pages.md#building-a-kit-on-headless_ui),
is planned.

## Skins follow the palette

A `Look` is made of `Tint`s, so a skin made of roles follows a later
change to the `Palette`. That includes the kit's own skins (`skin::ROW`,
`skin::ROW_ACCENT` and the others in neon; `skin::BUTTON`,
`skin::BUTTON_FORWARD` and the others in pastel). The fields differ from
kit to kit because the looks differ: a neon `Look` has a glow and a
stripe, while a pastel `Look` has a pattern, a shadow, a lift and a
tilt. Your own skins usually start from one of the kit's looks:
`Look { glow_radius: 26.0, ..skin::ROW.hover }`.

Other colours resolve once, as the scene spawns. That covers a game's
own nodes coloured with `theme::themed` or `theme::tinted`, which give
the node a paint of the colour component (`Paint<BackgroundColor>` from
`tinted(Tint::CARD, BackgroundColor)`), and they keep the palette they
spawned with. So set the palette before you spawn.

## Why split it this way

The two kits behave alike because there is only one implementation of
the behaviour. A change to the core and to both kits lands in one pull
request, checked by all of their tests. The decision, and when the core
might move to a repository of its own, is recorded in
[Kits share a headless core](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/shared-headless-core.md).

## Recap

- headless_ui does; neon_ui and pastel_ui draw.
- A control is a headless part with a look on it. Its state is on the
  part.
- The core works out `VisualState`, and the kit eases a `Skin` towards
  it and paints content with a `ContentInk`.
- What the core must draw itself, it draws from resources that the kit
  keeps in its palette.

## Next steps

- [The frame schedule](frame-schedule.md): the phases those steps run in.
- [Values the game writes](values-the-game-writes.md): what happens when
  your code writes what the kit writes.
