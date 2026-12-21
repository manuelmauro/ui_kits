# Frame pacing

A game on a phone doesn't need to draw every frame the display shows. A
settled screen looks the same from one frame to the next, and drawing it
again only drains the battery. Bevy lets an app sleep between inputs:
with `WinitSettings` in `UpdateMode::Reactive`, it runs a frame for
input, when its wait is over, and at once after a frame that asked for
the next one by writing Bevy's `RequestRedraw`.

The kits animate on their own, without input: a fade, a fling, the glow
at the end of a list fading out, a carousel springing to its page, a
skin easing to a new look. Each of these asks for the frames it moves
in, so you don't have to work out when the kit is busy.

## What the kits ask for

Every kit animation asks for the next frame in each frame after which it
is still on its way, and in no other frame:

- It asks while a fade is under way, a scroll flings, a glow fades, a
  carousel springs, or a skin eases.
- It doesn't ask in the frame that draws the end of the motion. That
  frame is the last one the motion needs.
- It doesn't ask while a finger holds what moves, such as a list pulled
  past its end or a carousel dragged between pages. The finger moves it,
  and the finger's input wakes the app. Only once a dragging finger
  stops moving does it ask for a few frames more, about 50 ms of them,
  that draw nothing: they tell that the finger stopped, so that lifting
  it after a rest doesn't fling.
- It doesn't ask for a motion that never ends: a `FadeOut` of
  `f32::INFINITY` seconds, which makes a node inert without fading it.

A settled screen asks for nothing. Bevy's runner reads a frame's requests
again after the next frame, so it runs one frame past the last one asked
for; that frame draws nothing, and you can expect it.

The kits' UI moves by the real clock, not your game's. If you pause
`Time<Virtual>` under a pause menu, the menu's buttons, scrolls and fades
still move, and still come to rest.

## Sleeping between inputs

If your game's pacing is only `WinitSettings`, you have nothing more to
do. Every kit animation is drawn to its end, and the app sleeps once the
screen settles:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_pacing.rs:app}}
```

## Choosing a frame rate

Some games pick a frame rate from what the screen is doing. For example,
a game might draw at the display's rate while something moves, and at 30
fps otherwise, or at 30 fps everywhere while it saves power. Such a game
should go by the same requests, and should not guess from the kit's
components or keep the screen busy for a while after input: a frame that
wrote `RequestRedraw` has something moving.

A request runs the next frame at once, whatever your wait, so a reactive
wait of a 30th of a second doesn't hold the game to 30 fps while a kit
animation moves. If your game caps its rate, it enforces the cap: after
reading the frame's requests, it clears them, and keeps a wait of one
capped frame while they come. The kit's animations keep playing, at the
capped rate, to their end:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_pacing.rs:pace}}
```

Order the system `.after(UiPhase::FinalPaint)`, through your kit's
`schedule` module, so that it runs after every kit system has asked; a
system in `Last` that isn't ordered against it may run before some of
them. The kit has no switch for your cap: clearing the requests at the
end of the frame caps every source of them, Bevy's plugins and your own
code included.

Your own animations should ask the same way, through your kit's
`schedule::NextFrame`: it writes the request, and gives each frame's
step by the real clock, no longer than a frame in the frame that sets a
motion off, so a motion doesn't take the time the app slept as its own.

The kit sees a change you make from code (a page turned) in the phase
that picks it up. Make the change before that phase, as
[The frame schedule](frame-schedule.md#where-your-systems-go) says.
Otherwise the animation starts in the next frame, and nothing has asked
for that frame yet. A `FadeOut` is the exception: it asks for the next
frame as you put it on.

## Recap

- Kit animations write `RequestRedraw` while they move on their own, and
  stop in the frame that draws their end.
- A reactive `WinitSettings` is enough to draw them all to the end.
- If your pacing picks a frame rate, read `RequestRedraw` after
  `UiPhase::FinalPaint`.
- If it caps the rate, clear the requests after reading them.

## Next steps

- The decision behind this, and how it is tested:
  [Animations ask for the frames they move in](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/animations-ask-for-their-frames.md).
