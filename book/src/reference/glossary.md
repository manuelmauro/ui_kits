# Glossary

The words the code, the tests and this book use, in the sense they use
them.

**Activate on a tap.** How controls fire by default, as on Android and
iOS: when the finger lifts on the control, with sliding off cancelling.
`ActivateOnPress` makes a control fire as the finger lands instead.

**Controlled widget.** A widget that doesn't change its own value. It
triggers a `ValueChange`, and the game applies it, or a `*_self_update`
observer applies every change. Checkboxes and steppers are controlled
(and headless_ui's `Dropdown`). A kit's choices and dropdowns choose
themselves and trigger `ChoiceChanged`, which an observer may refuse by
setting the choice back.

**Control.** A kit's interactive widget, such as `NeonTextButton`,
`PastelCheckbox` or `NeonStepper`: a scene component with props, drawn
over a headless part.

**Drag area.** A scroll, a page swipe or a carousel: something a finger
drags. A drag area follows one finger at a time and holds off the
controls on the drag's path, so the release doesn't activate them.

**dp.** Density-independent pixels: Bevy's logical pixels, Android's dp,
and iOS's and the web's pt. Every size in the kits is in dp at
`UiScale` 1.

**Fade.** A `FadeOut` on a node: it dims the node and everything under
it to transparent and makes them inert. It dims what the kit draws from
a `Paint<C>` (or a widget's ink, or a focus ring): a raw colour
component without its paint is the game's, and stays as it is.

**Fling.** A scroll moving on by itself after a finger lifts while it
moves, slowing along Android's `OverScroller` spline until it stops or
meets an end, on every platform.

**Headless.** Behaviour without a look. `headless_ui` is the headless
core. Its `headless` module holds the headless widgets.

**Holder.** A component the kit puts on a node to hold something there
its own way for a while, such as `grip::HeldByDragArea`. See
[Values the game writes](../concepts/values-the-game-writes.md).

**Hold back.** What the kit does with others' writes to something it
holds: it records them, and once the last holder lets go, the latest one
is the node's.

**Inert.** Off the pointer, out of the tab order and directional
navigation, with no focus, and hidden from screen readers, as HTML's
`inert`. Everything under a fade is inert.

**Ink.** The colours a widget paints its content with: `text`, for text
and `InkIcon`s, and `mark`, for `InkMark`s. The kits re-export these as
`skin::SkinIcon`, and `skin::SkinStripe` in neon or `skin::SkinMark` in
pastel. A widget's current ink is its `ContentInk`, and each part in it
is given it as a cover over its own paint, an `Inked<C>` of the colour it
is drawn in: `Inked<TextColor>` on text, `Inked<ImageTint>` on an icon,
`Inked<BorderColor>` on a mark.

**Look.** One of a skin's four appearances (idle, hover, press,
disabled), made of tints and numbers.

**Palette.** A kit's resource of colours by role. `Palette::NEON` and
`Palette::PASTEL` are the defaults.

**Part.** A headless component a control comes with and holds its state
on, such as `Stepper`, `Pager` or `Choice`. You patch it in the scene
that spawns the control. Also used for the pieces under a part, such as
a `StepperKey`.

**Phase.** One of the `UiPhase` system sets a frame's kit systems run
in. See [The frame schedule](../concepts/frame-schedule.md).

**Popup.** A UI root of its own, drawn over the window, tied to the node
it is for by `PopupOf`, such as a dropdown's list.

**Record.** What the kit keeps for each thing held on a node: the count
of its holders, and what the node would have without them.

**Role.** A colour's job in a palette: chrome, pointer, forward,
surfaces, frames, text. Both kits use the same role names.

**Safe area.** The part of a phone's screen clear of notches, cutouts,
rounded corners and the home indicator. Every `SafeAreaRoot` is laid out
inside it.

**Screen root.** `screen_root()`: the root of a full-screen UI, a column
with its own tab order, inside the safe area, and never larger than its
parent.

**Skin.** A `Skin` is a widget's four looks. A skinned widget eases
between them as its `VisualState` changes.

**sp, rem.** The type tokens are in rem, scaled by the player's
`TextScale`. At a text scale of 1 they are sp, and no text token is
under 12 sp.

**Tint.** A colour given to a kit: a role of its palette, or a fixed
colour, optionally with a new alpha (`Tint::TEXT_MUTED.with_alpha(0.5)`).

**Used layer.** The colours Bevy draws, which the kit alone derives
from each node's `Paint<C>`, the focus ring and the fade (see
[Values the game writes](../concepts/values-the-game-writes.md#colours-the-kit-owns-the-used-layer)).

**Visual state.** `VisualState`: idle, hovered, pressed or disabled, as
the core works it out in every frame for each widget that has one.

**Window class.** `WindowClass`: compact (under 600 dp wide), medium (up
to 840 dp) or expanded (from 840 dp), as in Material 3.
