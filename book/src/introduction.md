# Introduction

ui_kits is a set of UI kits for [Bevy] 0.20 games. The kits are built for
phones first. There are two of them, and they share one headless core:

- **neon_ui** draws neon over deep space. It has square corners, hairline
  frames with a thick stripe, a condensed face, and glows instead of drop
  shadows.
- **pastel_ui** draws pastel paper. It has cream pages and soft cards,
  washes of lavender, mint and rose printed with patterns, calligraphy,
  and paper that lifts and tilts under the finger.

Both are drawn over **headless_ui**, which holds everything that doesn't
depend on a look. That covers the widgets Bevy's `bevy_ui_widgets` lacks
(steppers, pagers, page swipes, carousels, choices, dropdowns),
scrolling with drags and flings, fades, focus rings, the safe area,
responsive layout, screen-reader names, and the mobile-first tokens.
Because the behaviour lives in the core, the two kits act the same way
under a finger, a mouse, a keyboard or a screen reader. Only the look
differs.

## Who it is for

The kits are for Bevy games that run on phones and want a finished UI
without building one from Bevy's primitives. Some things are already
decided for you:

- Sizes are real units. Every size is in dp (Bevy's logical pixels), and
  the UI isn't scaled to fit the window, except for a bounded fallback on
  windows narrower than 360 dp. A 48 dp button is 48 dp on every screen
  at least that wide.
- Controls are touch targets of at least 48 dp in both directions, and
  they activate on a tap, as on Android and iOS: the control activates
  when the finger lifts on it, and sliding off cancels.
- Text follows the player's text size. Palettes meet WCAG contrast, and
  the kits' tests hold them to it.

If you want only the behaviour and plan to draw your own look,
headless_ui works on its own. Its README lists what a look has to do,
and a [guide to building a kit](contributing/planned-pages.md#building-a-kit-on-headless_ui)
is planned.

The kits aren't on crates.io yet. Games depend on them by git revision
until their API settles, so expect breaking changes between revisions.

## The workspace

| Crate | What it is |
| --- | --- |
| `headless_ui` | Behaviour without a look, shared by both kits |
| `neon_ui` | The neon kit |
| `pastel_ui` | The pastel kit |
| `screens` | Development only: whole screens in each kit, which the showcase shows, the tests pin and the benchmarks time |
| `ui_testkit` | Development only: windowless apps and a scripted finger for the kits' tests and benchmarks |
| `benches` | Development only: what the kits cost in time and memory, with nothing drawn |
| `showcase` | The screens in a window: `just showcase pastel`, `just showcase neon`, `just showcase gallery` |

## How this book is organised

- **[Getting started](getting-started/quick-start.md)** gets a screen on
  the window and shows how to add a kit to a game.
- **Concepts** explains the ideas the rest of the book relies on. Read
  these three first:
  - [The headless core and skins](concepts/headless-core-and-skins.md)
    covers where behaviour ends and the look begins.
  - [The frame schedule](concepts/frame-schedule.md) covers the
    `UiPhase`s and where your own systems go.
  - [Values the game writes](concepts/values-the-game-writes.md) covers
    what happens when your game and the kit write the same component.
- **Guides** are task-sized: a settings screen, a palette, a skin, a
  carousel, the safe area.
- **Reference** lists plugins, phases, tokens and modules. The API docs
  (`cargo doc --open`) remain the full reference.
- **[Decisions](decisions/index.md)** points to the architecture decision
  records that explain why things are the way they are.

The book is being written. Pages that aren't written yet are greyed out
in the sidebar, and [Planned pages](contributing/planned-pages.md) says
what each will cover.

[Bevy]: https://bevy.org
