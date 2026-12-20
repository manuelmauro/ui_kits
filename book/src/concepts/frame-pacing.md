# Frame pacing

A game on a phone doesn't need to draw every frame the display shows. A
settled screen looks the same from one frame to the next, and drawing it
again only drains the battery. Bevy lets an app sleep between inputs:
with `WinitSettings` in `UpdateMode::Reactive`, it runs a frame for
input, when its wait is over, and when the frame before asked for the
next one by writing Bevy's `RequestRedraw`.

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
  and the finger's input wakes the app.

A settled screen asks for nothing.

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
fps otherwise. Such a game should go by the same requests, and should
not guess from the kit's components. A frame that wrote `RequestRedraw`
has something moving:

```rust,ignore
{{#include ../../../crates/showcase/examples/book_pacing.rs:pace}}
```

Put the system in `Last`, so that it runs after the kits have asked.
Your own animations should ask the same way: write `RequestRedraw` while
they move, and they keep the app awake just as the kit's do.

The kit sees a change you make from code (a page turned, a fade begun)
in the phase that picks it up. Make the change before that phase, as
[The frame schedule](frame-schedule.md#where-your-systems-go) says.
Otherwise the animation starts in the next frame, and nothing has asked
for that frame yet.

## Recap

- Kit animations write `RequestRedraw` while they move on their own, and
  stop in the frame that draws their end.
- A reactive `WinitSettings` is enough to draw them all to the end.
- If your pacing picks a frame rate, read `RequestRedraw` in `Last`.

## Next steps

- The decision behind this, and how it is tested:
  [Animations ask for the frames they move in](https://github.com/manuelmauro/ui_kits/blob/main/docs/adr/animations-ask-for-their-frames.md).
