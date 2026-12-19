# Controls and their parts

> **Planned.** This page isn't written yet.

How a kit's controls are built and how a game sets them up. Controls are scene components with props (`@NeonTextButton { @label: "PLAY" }`); their state lives on the headless part they come with, which you patch in the same scene (`Stepper { value: 3, min: 1, max: 9 }`, `Pager { pages: 4 }`, `Choice { selected: 1 }`). It will cover controlled widgets (`ValueChange<bool>` for checkboxes, `ValueChange<i64>` for steppers, `ValueChange<usize>` for dropdowns, and the `*_self_update` observers that accept every change), `Activate`, `ChoiceChanged` and `PageChanged`, turning a control off with `InteractionDisabled`, and tap-to-activate against `ActivateOnPress`.
