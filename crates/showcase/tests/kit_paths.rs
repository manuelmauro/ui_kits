//! A game names only its kit (ADR `shared-headless-core`): every shared
//! module a game uses is reachable through each kit, under the same path,
//! as the same items.
//!
//! The imports below fail to compile if a kit stops re-exporting one. The
//! test fails if a kit's path names a different item from headless_ui's,
//! as a second copy of headless_ui would: a game's systems ordered against
//! that copy's `UiPhase` would order against nothing.

#[allow(unused_imports)]
mod neon {
    pub use neon_ui::{
        a11y, anim, focus, grip, headless, interaction, layout, overscroll, paint, popup, redraw,
        safe_area, schedule, scroll,
        theme::{TextScale, composite, contrast, rgb, rgba, tracking},
    };
}

#[allow(unused_imports)]
mod pastel {
    pub use pastel_ui::{
        a11y, anim, focus, grip, headless, interaction, layout, overscroll, paint, popup, redraw,
        safe_area, schedule, scroll,
        theme::{TextScale, composite, contrast, rgb, rgba, tracking},
    };
}

/// Compiles only if both arguments have one type.
fn same_type<T>(_: T, _: T) {}

// Wrong-answer: a kit that defines its own `schedule` module with a
// look-alike `UiPhase` (or re-exports one from another headless_ui).
// Ruled-out-by: the kits' and headless_ui's variants must have one type,
// and a game's set must equal the one the kits configure.
#[test]
fn both_kits_name_headless_uis_own_phases() {
    same_type(
        neon::schedule::UiPhase::Parts,
        headless_ui::schedule::UiPhase::Parts,
    );
    same_type(
        pastel::schedule::UiPhase::Parts,
        headless_ui::schedule::UiPhase::Parts,
    );
    assert_eq!(
        neon::schedule::UiPhase::Parts,
        pastel::schedule::UiPhase::Parts
    );
    assert_ne!(
        neon::schedule::UiPhase::Parts,
        pastel::schedule::UiPhase::Looks
    );
}
