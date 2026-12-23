//! Focus rings: an outline around what keyboard focus is on, shown after
//! keyboard navigation and hidden again by the pointer. The kit sets how it
//! looks ([`FocusRing`]); neon draws it in the pointer's colour.
//!
//! A ring is the widget's [`Outline`], which the kit alone writes on a
//! focus indicator: the ring while it shows, and else the indicator's
//! own outline, its [`Paint<Outline>`](crate::paint::Paint), or none. The
//! ring covers the paint and doesn't touch it, so the paint is the
//! indicator's outline again once the ring goes.

use bevy::{
    input_focus::{InputFocus, InputFocusVisible},
    platform::collections::HashSet,
    prelude::*,
};

use crate::popup::UiTree;
use crate::schedule::UiPhase;

/// Shows a focus ring on this entity while it, or something inside it, has
/// keyboard focus. Put it on the part of a widget the ring should go around.
///
/// The ring is the entity's [`Outline`], which the kit alone writes here:
/// the ring's width, offset and colour while it shows, dimmed under a
/// fade, and otherwise the entity's
/// [`Paint<Outline>`](crate::paint::Paint), or no outline at all. Give
/// the entity an outline of its own as that paint, which the ring covers
/// while it shows and leaves as it was. A raw `Outline` written here is
/// undone, and a debug build warns of it: taken off, while the entity has
/// neither paint nor ring; else its width and offset as the kit next lays
/// the outline out, before layout, and its colour as the kit next draws
/// it, in [`UiPhase::FinalPaint`]. So one written in `Last` after
/// `FinalPaint` shows its colour for that frame. Taking the marker off
/// while the ring shows takes the ring off.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct FocusIndicator;

/// Shows a focus ring on this entity while keyboard focus is anywhere
/// inside it, for groups of controls such as a list. Inside it is what is
/// under it, popups included (see [`PopupOf`](crate::popup::PopupOf)): a
/// group keeps its ring while focus is in the open list of a dropdown in
/// it. Its outline is the kit's, as a [`FocusIndicator`]'s is.
#[derive(Component, Clone, Copy, Default, Reflect)]
#[reflect(Component, Clone, Default)]
pub struct FocusWithinIndicator;

/// How focus rings look. A kit keeps it in step with its palette; insert
/// your own to change it. A ring that shows takes a change in its frame,
/// made before [`UiPhase::FinalPaint`], except a new width or offset made
/// after layout, which is laid out from the next frame. A change that
/// changes nothing draws nothing again. The rings
/// need it: taken away, the next frame panics. To show none, leave
/// widgets unmarked, or give it no width.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Resource, Clone, Default, PartialEq)]
pub struct FocusRing {
    pub width: Val,
    /// How far out from the widget the ring is drawn.
    pub offset: Val,
    pub color: Color,
}

impl Default for FocusRing {
    fn default() -> Self {
        Self {
            width: px(2),
            offset: px(3),
            color: Color::srgb(0.25, 0.55, 1.0),
        }
    }
}

impl FocusRing {
    pub(crate) fn outline(&self) -> Outline {
        Outline {
            width: self.width,
            offset: self.offset,
            color: self.color,
        }
    }
}

/// An indicator whose ring shows: its outline is the ring, which the kit
/// draws over its paint (`used`). It brings a clear outline if the node
/// has none, for the kit to lay out as the ring. The rings' rule puts it
/// on and takes it off ([`update_focus_rings`]), so a copy of a ringed
/// node has none: it is a node spawned as the game set it, which is not
/// focused.
#[derive(Component, Debug, Default)]
#[component(storage = "SparseSet", clone_behavior = Ignore)]
#[require(Outline = Outline::new(Val::ZERO, Val::ZERO, Color::NONE))]
pub(crate) struct Ringed;

/// The systems in [`UiPhase::FocusRings`] that let go of focus that can't
/// stay where it is (under a fade, on a page off the keys), which the
/// rings follow, so no ring is drawn round focus let go in that frame.
/// The one ordering inside a phase between systems of different modules.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LetGoOfFocus;

pub(crate) struct FocusPlugin;

impl Plugin for FocusPlugin {
    fn build(&self, app: &mut App) {
        // The kit draws the rings, laid out before layout.
        app.add_plugins(crate::used::UsedPlugin)
            .init_resource::<FocusRing>()
            .register_type::<FocusRing>()
            .register_type::<FocusIndicator>()
            .register_type::<FocusWithinIndicator>()
            .add_systems(
                PostUpdate,
                update_focus_rings
                    .in_set(UiPhase::FocusRings)
                    .after(LetGoOfFocus),
            );
    }
}

type Indicators<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Has<FocusIndicator>,
        Has<FocusWithinIndicator>,
        Has<Ringed>,
    ),
    Or<(
        With<FocusIndicator>,
        With<FocusWithinIndicator>,
        With<Ringed>,
    )>,
>;

/// Indicators marked since the rings were last worked out.
type Marked<'w, 's> = Query<'w, 's, (), Or<(Added<FocusIndicator>, Added<FocusWithinIndicator>)>>;

/// Rings the indicators around the focused entity while focus is visible,
/// and lets go of the rest: of each that is no longer lit, or is no longer
/// an indicator. Runs only as the focus, its visibility or the indicators
/// change (a marker put on or taken off); the kit lays the rings out, and
/// restyles them, in [`UiPhase::BeforeLayout`].
fn update_focus_rings(
    mut commands: Commands,
    (focus, focus_visible): (Res<InputFocus>, Res<InputFocusVisible>),
    indicators: Indicators,
    children: Query<&Children>,
    tree: UiTree,
    mut lit: Local<HashSet<Entity>>,
    (marked, mut unmarked, mut unmarked_within): (
        Marked,
        RemovedComponents<FocusIndicator>,
        RemovedComponents<FocusWithinIndicator>,
    ),
) {
    // Both read, so that neither is left to be read next time.
    let unmarked = unmarked.read().count() + unmarked_within.read().count() != 0;
    let marked = !marked.is_empty();
    if !focus.is_changed() && !focus_visible.is_changed() && !unmarked && !marked {
        return;
    }
    lit.clear();
    if let Some(focused) = focus.get().filter(|_| focus_visible.0) {
        // The focused entity and its parts (a ring may go on a part, such as
        // a checkbox's box).
        let down = std::iter::once(focused).chain(children.iter_descendants(focused));
        lit.extend(down.filter(|&e| indicators.get(e).is_ok_and(|(_, on_self, ..)| on_self)));
        // The groups around it, round a popup's owner too.
        let up = tree.up(focused);
        lit.extend(up.filter(|&e| indicators.get(e).is_ok_and(|(_, _, within, _)| within)));
    }
    // Only where a ring comes or goes: a ring put on is laid out.
    for (entity, .., ringed) in &indicators {
        let lit = lit.contains(&entity);
        if lit != ringed {
            let mut node = commands.entity(entity);
            if lit {
                node.try_insert(Ringed);
            } else {
                node.try_remove::<Ringed>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::input_focus::FocusCause;

    use super::*;
    use crate::anim::{AfterFade, AnimPlugin, FadeOut};
    use crate::paint::Paint;
    use ui_testkit::{Warnings, alone};

    const GOLD: Color = Color::srgba(0.9, 0.8, 0.1, 0.7);
    const GREEN: Color = Color::srgba(0.1, 0.8, 0.3, 0.9);
    const BLUE: Color = Color::srgba(0.1, 0.3, 0.9, 0.6);

    /// The game's own outline on a widget: 1 px of gold, right on it.
    fn own() -> Outline {
        Outline::new(px(1), Val::ZERO, GOLD)
    }

    /// The game's green outline on `beside`.
    fn green() -> Outline {
        Outline::new(px(4), px(1), GREEN)
    }

    /// Three focus indicators: `ringed`, painted with an outline of the
    /// game's own; `bare`, with none; and `beside`, painted a green one,
    /// never focused.
    struct Widgets {
        ringed: Entity,
        bare: Entity,
        beside: Entity,
    }

    fn app() -> (App, Widgets) {
        let mut app = ui_testkit::layout_app(400, 800, (AnimPlugin, FocusPlugin));
        let world = app.world_mut();
        let ringed = world
            .spawn((Node::default(), FocusIndicator, Paint(own())))
            .id();
        let bare = world.spawn((Node::default(), FocusIndicator)).id();
        let beside = world
            .spawn((Node::default(), FocusIndicator, Paint(green())))
            .id();
        app.world_mut().resource_mut::<InputFocusVisible>().0 = true;
        app.update();
        (
            app,
            Widgets {
                ringed,
                bare,
                beside,
            },
        )
    }

    /// Focuses `entity` as the keyboard would, or nothing, and runs a
    /// frame.
    fn focus(app: &mut App, entity: Option<Entity>) {
        let mut focus = app.world_mut().resource_mut::<InputFocus>();
        match entity {
            Some(entity) => focus.set(entity, FocusCause::Navigated),
            None => focus.clear(),
        }
        app.update();
    }

    fn outline(app: &App, entity: Entity) -> Option<Outline> {
        app.world().get::<Outline>(entity).copied()
    }

    fn ring(app: &App) -> Outline {
        app.world().resource::<FocusRing>().outline()
    }

    /// The width and offset `entity`'s outline was laid out with, in
    /// physical pixels (2 to the px).
    fn laid_out(app: &App, entity: Entity) -> (f32, f32) {
        let node = app.world().get::<ComputedNode>(entity).unwrap();
        (node.outline_width(), node.outline_offset())
    }

    /// A ring covers a widget's own outline, its paint, while it shows,
    /// and the paint is its outline again once the ring goes: the latest
    /// the game painted, meanwhile. A bare widget has the ring, and then
    /// none. A widget never focused keeps its own throughout.
    ///
    /// Wrong answers: a ring that takes the outline off as it goes (ruled
    /// out by the gold one back); one that puts back what it found as it
    /// came, not the latest paint (ruled out by the blue one the game
    /// painted while the ring showed); and rings taken off every indicator
    /// that isn't lit, as bevy_feathers' are (ruled out by `beside`'s
    /// green paint, drawn all along).
    #[test]
    fn a_widgets_own_outline_is_its_own_once_the_ring_goes() {
        let (mut app, w) = app();
        assert_eq!(outline(&app, w.ringed), Some(own()), "its own");
        assert_eq!(outline(&app, w.bare), None, "none");
        focus(&mut app, Some(w.ringed));
        assert_eq!(outline(&app, w.ringed), Some(ring(&app)), "ringed");
        let blue = Outline::new(px(5), px(2), BLUE);
        app.world_mut().entity_mut(w.ringed).insert(Paint(blue));
        app.update();
        assert_eq!(outline(&app, w.ringed), Some(ring(&app)), "covered");
        focus(&mut app, Some(w.bare));
        assert_eq!(outline(&app, w.ringed), Some(blue), "the latest paint");
        assert_eq!(outline(&app, w.bare), Some(ring(&app)));
        focus(&mut app, None);
        assert_eq!(outline(&app, w.bare), None, "none of its own");
        assert_eq!(outline(&app, w.beside), Some(green()), "never focused");
    }

    /// A ring restyled while it shows takes the new style at once, its
    /// colour alone included, and the widget's paint is its outline once
    /// the ring goes; a paint taken away while the ring shows leaves the
    /// widget no outline after; and an outline taken off a ringed widget
    /// is put back as the ring.
    ///
    /// Wrong answers: a ring that shows the style it came with (ruled out
    /// by the green ring while lit, and by a restyle of the colour alone,
    /// which changes nothing layout reads); and the restyled ring left as
    /// the widget's (ruled out by the gold outline after).
    #[test]
    fn a_ring_restyled_while_it_shows_leaves_the_widgets_own_outline() {
        let (mut app, w) = app();
        focus(&mut app, Some(w.ringed));
        let restyled = FocusRing {
            width: px(6),
            offset: px(1),
            color: GREEN,
        };
        app.insert_resource(restyled);
        app.update();
        assert_eq!(
            outline(&app, w.ringed),
            Some(restyled.outline()),
            "restyled"
        );
        let recoloured = FocusRing {
            color: BLUE,
            ..restyled
        };
        app.insert_resource(recoloured);
        app.update();
        assert_eq!(
            outline(&app, w.ringed),
            Some(recoloured.outline()),
            "recoloured"
        );
        focus(&mut app, Some(w.bare));
        assert_eq!(outline(&app, w.ringed), Some(own()), "its own back");
        app.world_mut().entity_mut(w.bare).remove::<Outline>();
        app.update();
        assert_eq!(
            outline(&app, w.bare),
            Some(recoloured.outline()),
            "put back"
        );
        app.world_mut()
            .entity_mut(w.ringed)
            .remove::<Paint<Outline>>();
        focus(&mut app, Some(w.ringed));
        focus(&mut app, None);
        assert_eq!(outline(&app, w.ringed), None, "taken away meanwhile");
    }

    /// What a game system writes to an outline, once, from a [`Write`].
    #[derive(Resource, Default)]
    struct Write(Option<(Entity, Outline)>);

    fn write_once(mut write: ResMut<Write>, mut outlines: Query<&mut Outline>) {
        if let Some((entity, outline)) = write.0.take() {
            *outlines.get_mut(entity).unwrap() = outline;
        }
    }

    /// An outline the game writes on an indicator as its ring goes, after
    /// the rings come and go but before layout, is overwritten in its
    /// frame: the widget's paint is its outline, laid out as it.
    ///
    /// Wrong answer: last writer winning, the write standing over the
    /// paint as the ring lets go (ruled out by the gold paint, laid out
    /// at 1 px, in the frame of the write).
    #[test]
    fn an_outline_written_as_the_ring_goes_is_overwritten_in_its_frame() {
        let (mut app, w) = app();
        app.init_resource::<Write>().add_systems(
            PostUpdate,
            write_once
                .after(UiPhase::FocusRings)
                .before(bevy::ui::UiSystems::Layout),
        );
        focus(&mut app, Some(w.ringed));
        let blue = Outline::new(px(5), px(2), BLUE);
        app.world_mut().resource_mut::<Write>().0 = Some((w.ringed, blue));
        focus(&mut app, Some(w.bare));
        assert_eq!(outline(&app, w.ringed), Some(own()));
        assert_eq!(laid_out(&app, w.ringed), (2.0, 0.0));
    }

    /// A game that writes a ringed widget's outline every frame, late in
    /// `PostUpdate` but before layout, has the ring laid out and drawn all
    /// the same, its width and offset as well as its colour, and a debug
    /// build warns of it once, naming the paint to write instead.
    ///
    /// Wrong answer: the ring written only as it comes, which lays out the
    /// game's width and offset and draws them. Ruled out by: the laid-out
    /// width and offset, the ring's (2 px and 3 px, at 2 pixels to the
    /// px), not the game's 9 px and none.
    #[test]
    fn a_ring_written_each_frame_before_layout_is_laid_out_as_the_ring() {
        alone(|alone| {
            let (mut app, w) = app();
            let ringed = w.ringed;
            app.add_systems(
                PostUpdate,
                (move |mut outlines: Query<&mut Outline>| {
                    *outlines.get_mut(ringed).unwrap() = Outline::new(px(9), Val::ZERO, BLUE);
                })
                .after(UiPhase::FocusRings)
                .before(bevy::ui::UiSystems::Layout),
            );
            let warnings = Warnings::listen(alone);
            app.world_mut()
                .resource_mut::<InputFocus>()
                .set(ringed, FocusCause::Navigated);
            let mut warned = Vec::new();
            for frame in 0..3 {
                warned.extend(warnings.in_a_frame(&mut app));
                assert_eq!(laid_out(&app, ringed), (4.0, 6.0), "frame {frame}");
                assert_eq!(outline(&app, ringed), Some(ring(&app)), "frame {frame}");
            }
            #[cfg(debug_assertions)]
            {
                assert_eq!(warned.len(), 1, "{warned:?}");
                assert!(warned[0].contains("Paint<Outline>"), "{warned:?}");
                assert!(warned[0].contains(&format!("{ringed}")), "{warned:?}");
            }
            #[cfg(not(debug_assertions))]
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// A focused widget made an indicator, or given an indicator part,
    /// shows its ring at once, focus staying where it is.
    ///
    /// Wrong answer: rings that come only as the focus moves, or as an
    /// indicator's marker is taken off. Ruled out by: the ring on each
    /// with the focus unmoved.
    #[test]
    fn a_widget_made_an_indicator_while_focused_shows_its_ring() {
        let (mut app, _) = app();
        let widget = app.world_mut().spawn(Node::default()).id();
        focus(&mut app, Some(widget));
        app.world_mut()
            .entity_mut(widget)
            .insert(FocusWithinIndicator);
        app.update();
        assert_eq!(outline(&app, widget), Some(ring(&app)), "made one");
        let part = app
            .world_mut()
            .spawn((Node::default(), FocusIndicator, ChildOf(widget)))
            .id();
        app.update();
        assert_eq!(outline(&app, part), Some(ring(&app)), "a part given");
    }

    /// A widget that stops being an indicator while its ring shows has its
    /// paint for its outline at once, focus staying where it is; so does a
    /// group that stops being one, around it; and one with no paint has
    /// no outline.
    ///
    /// Wrong answers: rings let go of only as the focus moves, which
    /// leaves the ring on until it does (ruled out by the gold outline
    /// back with the focus unmoved, on the widget and on the group); and
    /// the ring left on a node no longer an indicator, whose outline the
    /// kit no longer draws (ruled out by the bare one with none).
    #[test]
    fn a_widget_no_longer_an_indicator_has_its_own_outline_back() {
        let (mut app, w) = app();
        focus(&mut app, Some(w.ringed));
        app.world_mut()
            .entity_mut(w.ringed)
            .remove::<FocusIndicator>();
        app.update();
        assert_eq!(outline(&app, w.ringed), Some(own()), "a widget");
        focus(&mut app, Some(w.bare));
        app.world_mut()
            .entity_mut(w.bare)
            .remove::<FocusIndicator>();
        app.update();
        assert_eq!(outline(&app, w.bare), None, "a bare widget");

        let (mut app, _) = self::app();
        let world = app.world_mut();
        let group = world
            .spawn((Node::default(), FocusWithinIndicator, Paint(own())))
            .id();
        let inside = world.spawn((Node::default(), ChildOf(group))).id();
        focus(&mut app, Some(inside));
        assert_eq!(outline(&app, group), Some(ring(&app)), "lit");
        app.world_mut()
            .entity_mut(group)
            .remove::<FocusWithinIndicator>();
        app.update();
        assert_eq!(outline(&app, group), Some(own()), "a group");
    }

    /// A ring a fade has cleared, a fade of no time begun late in a frame,
    /// is the ring dimmed, and the widget's paint is its outline once the
    /// ring goes and the fade is taken away: the paint as the game last
    /// wrote it, in `Last` before the fades dim it, too.
    ///
    /// Wrong answers: the ring left undimmed under a fade begun after the
    /// rings were drawn (ruled out by the cleared ring in that frame); and
    /// a paint written under the fade lost, or dimmed for good (ruled out
    /// by the blue outline after, in full).
    #[test]
    fn a_ring_cleared_by_a_fade_is_not_the_widgets_own() {
        for write in [false, true] {
            let (mut app, w) = app();
            focus(&mut app, Some(w.ringed));
            let blue = Outline::new(px(5), px(2), BLUE);
            let ringed = w.ringed;
            app.add_systems(
                Last,
                (move |mut commands: Commands, mut once: Local<bool>| {
                    if !std::mem::replace(&mut *once, true) {
                        let fade = FadeOut::new(0.0, AfterFade::Stay);
                        commands.entity(ringed).insert(fade);
                        if write {
                            commands.entity(ringed).insert(Paint(blue));
                        }
                    }
                })
                .before(UiPhase::FinalPaint),
            );
            app.update();
            let dimmed = outline(&app, w.ringed).unwrap();
            assert_eq!(dimmed.width, ring(&app).width, "{write}: the ring");
            assert_eq!(
                dimmed.color,
                ring(&app).color.with_alpha(0.0),
                "{write}: cleared"
            );
            // The fade lets go of the focus, and the ring goes.
            ui_testkit::frames(&mut app, 2);
            app.world_mut().entity_mut(w.ringed).remove::<FadeOut>();
            app.update();
            let expected = if write { blue } else { own() };
            assert_eq!(outline(&app, w.ringed), Some(expected), "{write}");
        }
    }

    /// A widget focused for good, whose ring is on a part of it painted
    /// with an outline of the game's own, the gold one, and under a fade
    /// of its own that is long, and that doesn't take the focus from the
    /// widget: the ring is drawn under the fade for as long as it runs. A
    /// white node under the part shows the fade's share.
    fn fading_part() -> (App, Entity, Entity) {
        let (mut app, _) = app();
        let world = app.world_mut();
        let widget = world.spawn(Node::default()).id();
        let part = world
            .spawn((
                Node::default(),
                FocusIndicator,
                Paint(own()),
                ChildOf(widget),
            ))
            .id();
        // White, so its alpha is the fade's share.
        let white = (Node::default(), Paint(BackgroundColor(Color::WHITE)));
        app.world_mut().spawn((white, ChildOf(part)));
        focus(&mut app, Some(widget));
        app.world_mut()
            .entity_mut(part)
            .insert(FadeOut::new(100.0, AfterFade::Stay));
        ui_testkit::frames(&mut app, 2);
        (app, widget, part)
    }

    /// Lets the ring go, and the fade, and runs a frame after each.
    fn ring_and_fade_go(app: &mut App, part: Entity) {
        focus(app, None);
        app.world_mut().entity_mut(part).remove::<FadeOut>();
        app.update();
    }

    /// The fade's share of `part`'s alpha, as the white node under it
    /// shows it.
    fn share(app: &App, part: Entity) -> f32 {
        let white = app.world().get::<Children>(part).unwrap()[0];
        app.world().get::<BackgroundColor>(white).unwrap().0.alpha()
    }

    /// The ring under a fade, as it should be: its width and offset, and
    /// its colour by the fade's share of its alpha, as a white node under
    /// `part` shows it.
    fn assert_dimmed_ring(app: &App, part: Entity, what: &str) {
        let left = share(app, part);
        assert!(0.0 < left && left < 1.0, "{what}: fading: {left}");
        let ring = ring(app);
        let found = outline(app, part).unwrap();
        let dimmed = ring.color.with_alpha(ring.color.alpha() * left);
        assert_eq!(
            found,
            Outline {
                color: dimmed,
                ..ring
            },
            "{what}"
        );
    }

    /// One field of a ring written under a fade, as `outline.width =
    /// px(4)` does, is overwritten in its frame: laid out and drawn as the
    /// ring, dimmed, and the part's paint is its outline once the ring
    /// and the fade go.
    ///
    /// Wrong answer: the write standing, laid out at 4 px until the ring
    /// goes, and taken for the part's own after it (ruled out by the
    /// ring's 2 px laid out in the frame of the write, and the gold paint
    /// after).
    #[test]
    fn a_field_of_a_ring_written_under_a_fade_is_overwritten_in_its_frame() {
        let (mut app, _, part) = fading_part();
        app.world_mut().get_mut::<Outline>(part).unwrap().width = px(4);
        app.update();
        assert_eq!(laid_out(&app, part), (4.0, 6.0), "laid out as the ring");
        assert_dimmed_ring(&app, part, "drawn as the ring");
        ring_and_fade_go(&mut app, part);
        assert_eq!(outline(&app, part), Some(own()));
    }

    /// A ring under a fade for as long as it runs: restyled, it is dimmed
    /// in the new style; the fade over while it shows, it is the ring in
    /// full; gone while the fade runs, the part's paint is dimmed in its
    /// place; and with the paint taken away under the fade, it is the ring
    /// still, and the part has no outline once the ring goes. The part's
    /// paint is its outline after each.
    ///
    /// Wrong answers: the ring dimmed once, as the fade found it (ruled out
    /// by the restyled ring dimmed); the fade's dimming taken for the
    /// paint's own (ruled out by the gold outline in full after); and the
    /// fade going on with the ring's colour once the ring goes (ruled out
    /// by the gold, dimmed, in its place).
    #[test]
    fn a_ring_under_a_long_fade_follows_the_ring_and_the_fade() {
        let gold_back = |app: &App, part, what: &str| {
            assert_eq!(outline(app, part), Some(own()), "{what}: the part's own");
        };

        // Restyled under the fade.
        let (mut app, _, part) = fading_part();
        assert_dimmed_ring(&app, part, "under the fade");
        let restyled = FocusRing {
            width: px(6),
            offset: px(1),
            color: GREEN,
        };
        app.insert_resource(restyled);
        app.update();
        assert_dimmed_ring(&app, part, "restyled");
        ring_and_fade_go(&mut app, part);
        gold_back(&app, part, "restyled");

        // The fade over first.
        let (mut app, _, part) = fading_part();
        app.world_mut().entity_mut(part).remove::<FadeOut>();
        app.update();
        assert_eq!(outline(&app, part), Some(ring(&app)), "the fade over");
        focus(&mut app, None);
        gold_back(&app, part, "the fade over");

        // The ring gone first.
        let (mut app, _, part) = fading_part();
        focus(&mut app, None);
        let left = share(&app, part);
        let found = outline(&app, part).unwrap();
        assert_eq!((found.width, found.offset), (own().width, own().offset));
        let alpha = found.color.alpha();
        assert!(
            alpha < GOLD.alpha() && alpha > 0.0,
            "the gold dimmed: {alpha}"
        );
        assert_eq!(alpha, GOLD.alpha() * left, "by the fade's share");
        app.world_mut().entity_mut(part).remove::<FadeOut>();
        app.update();
        gold_back(&app, part, "the ring gone");

        // The paint taken away under the fade.
        let (mut app, _, part) = fading_part();
        app.world_mut().entity_mut(part).remove::<Paint<Outline>>();
        app.update();
        assert_dimmed_ring(&app, part, "unpainted");
        ring_and_fade_go(&mut app, part);
        assert_eq!(outline(&app, part), None, "taken away");
    }

    /// A copy of a ringed widget is, to the ring's rule, a widget spawned
    /// as the game set it, which is not focused: it has the widget's
    /// paint for its outline, and a copy of a bare one none, as a widget
    /// the game spawns beside it, frame by frame, while the widget's ring
    /// shows.
    ///
    /// Nothing is warned of: the outline the copy came with came with its
    /// indicator, as one a spawn gives it.
    ///
    /// Wrong answers: a copy of the ring the widget shows, which no ring
    /// lets go of (ruled out by the gold outline, and none, on the copies,
    /// as on their twins); a copy ringed by a marker copied with it (ruled
    /// out by the same); and the outline the bare widget's copy came with
    /// taken for someone else's write as the kit takes it off (ruled out
    /// by no warning).
    #[test]
    fn a_copy_of_a_ringed_widget_is_as_one_spawned_there() {
        alone(|alone| {
            let (mut app, w) = app();
            let warnings = Warnings::listen(alone);
            let mut warned = Vec::new();
            let mut twins = Vec::new();
            for (widget, own) in [(w.ringed, Some(own())), (w.bare, None)] {
                focus(&mut app, Some(widget));
                assert_eq!(outline(&app, widget), Some(ring(&app)), "ringed");
                let copy = app.world_mut().entity_mut(widget).clone_and_spawn();
                let mut fresh = app.world_mut().spawn((Node::default(), FocusIndicator));
                if let Some(own) = own {
                    fresh.insert(Paint(own));
                }
                twins.push((copy, fresh.id(), own));
            }
            for frame in 0..3 {
                warned.extend(warnings.in_a_frame(&mut app));
                for &(copy, fresh, own) in &twins {
                    assert_eq!(outline(&app, copy), outline(&app, fresh), "frame {frame}");
                    assert_eq!(outline(&app, copy), own, "frame {frame}: the game's");
                }
            }
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// A copy of a ringed widget that leaves its indicator out is no
    /// indicator, and has the outline the clone copied, the ring as it
    /// showed, as an outline of its own (as a clone that leaves a paint
    /// out copies what is drawn): restyling the ring and moving the focus
    /// leave it as it is.
    ///
    /// Wrong answer: the copy ringed by the marker copied with it, which
    /// the rings' rule, gone over only as the focus or the indicators
    /// change, doesn't let go of until the focus moves, so the copy follows
    /// the ring's restyle meanwhile and loses its outline then (ruled out
    /// by the ring's old style on the copy after both).
    #[test]
    fn a_copy_that_leaves_the_indicator_out_keeps_the_ring_as_drawn() {
        let (mut app, w) = app();
        focus(&mut app, Some(w.bare));
        let drawn = ring(&app);
        let copy = app
            .world_mut()
            .entity_mut(w.bare)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<FocusIndicator>();
            });
        app.update();
        app.insert_resource(FocusRing {
            color: GREEN,
            ..default()
        });
        app.update();
        assert_eq!(outline(&app, copy), Some(drawn), "restyled");
        focus(&mut app, Some(w.ringed));
        assert_eq!(outline(&app, copy), Some(drawn), "the focus moved");
    }

    /// Rings coming, going and restyled, over a paint and over none, and
    /// under a fade that begins and ends, warn of nothing: every write to
    /// an indicator's outline is the kit's own, in `BeforeLayout` or in
    /// `FinalPaint`.
    ///
    /// Wrong answer: the outline the kit lays out before layout taken for
    /// someone else's write as the colours are drawn, or the colours'
    /// write taken so as the outline is next laid out (ruled out by no
    /// warning in any frame).
    #[test]
    fn the_kits_own_writes_to_an_outline_warn_of_nothing() {
        alone(|alone| {
            let (mut app, w) = app();
            let warnings = Warnings::listen(alone);
            let mut warned = Vec::new();
            let mut frame = |app: &mut App| warned.extend(warnings.in_a_frame(app));
            for widget in [w.ringed, w.bare, w.ringed] {
                app.world_mut()
                    .resource_mut::<InputFocus>()
                    .set(widget, FocusCause::Navigated);
                frame(&mut app);
            }
            app.insert_resource(FocusRing {
                color: GREEN,
                ..default()
            });
            frame(&mut app);
            let part = app
                .world_mut()
                .spawn((Node::default(), FocusIndicator, ChildOf(w.ringed)))
                .id();
            frame(&mut app);
            app.world_mut()
                .entity_mut(w.ringed)
                .insert(FadeOut::new(0.2, AfterFade::Stay));
            for _ in 0..4 {
                frame(&mut app);
            }
            app.world_mut().entity_mut(w.ringed).remove::<FadeOut>();
            frame(&mut app);
            app.world_mut()
                .entity_mut(part)
                .insert(Paint(Outline::new(px(3), px(3), BLUE)));
            frame(&mut app);
            app.world_mut()
                .entity_mut(w.ringed)
                .remove::<Paint<Outline>>();
            frame(&mut app);
            app.world_mut().resource_mut::<InputFocus>().clear();
            frame(&mut app);
            frame(&mut app);
            assert_eq!(warned, Vec::<String>::new());
        });
    }

    /// The colour a game writes, once, over a node's outline.
    #[derive(Resource, Default)]
    struct Recolour(Option<(Entity, Outline)>);

    fn recolour_once(mut write: ResMut<Recolour>, mut outlines: Query<&mut Outline>) {
        if let Some((entity, outline)) = write.0.take() {
            match outlines.get_mut(entity) {
                Ok(mut found) => *found = outline,
                Err(_) => panic!("no outline to write"),
            }
        }
    }

    /// Where a game writes an indicator's outline raw, and what else
    /// happens in that frame.
    #[derive(Clone, Copy, Debug)]
    enum Moment {
        /// Its colour, in `Update`, as focus comes to it.
        AsFocusComes,
        /// Its colour, in `PostUpdate` before the rings, as focus comes.
        BeforeTheRings,
        /// Its colour, in `Update`, as the ring's colour alone changes.
        AsTheRingIsRecoloured,
        /// A whole outline of the ring's size, put on a bare indicator
        /// just before the frame focus comes to it.
        PutOnAsFocusComes,
    }

    /// A raw write to an indicator's outline is warned of once, naming the
    /// node, in the frames a game is most likely to make one: as focus
    /// comes, and as the ring is recoloured. The ring is drawn all the
    /// same.
    ///
    /// Wrong answers: a write taken for one made before the kit drew the
    /// node because the ring came after it, when the indicator was the
    /// kit's already (ruled out as focus comes, from `Update` or just
    /// before the rings, and on a bare indicator); and a write that
    /// changes no width or offset taken for the kit's own, because the
    /// kit marked the outline in that frame for its colour (ruled out as
    /// the ring is recoloured, and by the bare indicator's outline of the
    /// ring's size).
    #[test]
    fn a_raw_write_as_the_ring_comes_or_is_recoloured_is_warned_of() {
        alone(|alone| {
            for moment in [
                Moment::AsFocusComes,
                Moment::BeforeTheRings,
                Moment::AsTheRingIsRecoloured,
                Moment::PutOnAsFocusComes,
            ] {
                let (mut app, w) = app();
                let warnings = Warnings::listen(alone);
                app.init_resource::<Recolour>();
                match moment {
                    Moment::BeforeTheRings => {
                        app.add_systems(PostUpdate, recolour_once.before(UiPhase::FocusRings))
                    }
                    _ => app.add_systems(Update, recolour_once),
                };
                let node = match moment {
                    Moment::PutOnAsFocusComes => w.bare,
                    _ => w.ringed,
                };
                if let Moment::AsTheRingIsRecoloured = moment {
                    focus(&mut app, Some(node));
                    app.world_mut().resource_mut::<FocusRing>().color = GREEN;
                } else {
                    app.world_mut()
                        .resource_mut::<InputFocus>()
                        .set(node, FocusCause::Navigated);
                }
                // Of the size the node has, or will have: its colour alone.
                let size = match moment {
                    Moment::AsTheRingIsRecoloured | Moment::PutOnAsFocusComes => ring(&app),
                    _ => own(),
                };
                let written = Outline {
                    color: BLUE,
                    ..size
                };
                if let Moment::PutOnAsFocusComes = moment {
                    app.world_mut().entity_mut(node).insert(written);
                } else {
                    app.world_mut().resource_mut::<Recolour>().0 = Some((node, written));
                }
                let warned = warnings.in_a_frame(&mut app);
                assert_eq!(outline(&app, node), Some(ring(&app)), "{moment:?}");
                #[cfg(debug_assertions)]
                {
                    assert_eq!(warned.len(), 1, "{moment:?}: {warned:?}");
                    assert!(warned[0].contains(&format!("{node}")), "{moment:?}");
                }
                #[cfg(not(debug_assertions))]
                assert_eq!(warned, Vec::<String>::new(), "{moment:?}");
            }
        });
    }

    /// An indicator painted an outline of the ring's width and offset, in
    /// another colour, is drawn in the ring's colour as focus comes, and
    /// in its paint's as focus goes: what changes is its colour alone.
    ///
    /// Wrong answer: the colours drawn again only for a change to the
    /// paint or to the width and offset, which leaves the paint's colour
    /// under the ring, and the ring's after it (ruled out by both).
    #[test]
    fn a_ring_of_the_paints_size_changes_its_colour_as_it_comes_and_goes() {
        let (mut app, w) = app();
        let same_size = Outline {
            color: BLUE,
            ..ring(&app)
        };
        app.world_mut()
            .entity_mut(w.ringed)
            .insert(Paint(same_size));
        app.update();
        assert_eq!(outline(&app, w.ringed), Some(same_size), "its paint");
        focus(&mut app, Some(w.ringed));
        assert_eq!(outline(&app, w.ringed), Some(ring(&app)), "the ring");
        focus(&mut app, None);
        assert_eq!(outline(&app, w.ringed), Some(same_size), "its paint again");
    }

    /// A ring restyled after layout, in `Last` before the colours are
    /// drawn, takes its new colour in that frame, and its new width from
    /// the next, which is when layout first sees it.
    ///
    /// Wrong answer: the restyle seen only as the outlines are laid out,
    /// so its colour lags a frame behind it (ruled out by the green in
    /// the frame of the restyle).
    #[test]
    fn a_ring_restyled_after_layout_takes_its_colour_in_that_frame() {
        let (mut app, w) = app();
        focus(&mut app, Some(w.ringed));
        let restyled = FocusRing {
            width: px(6),
            offset: px(1),
            color: GREEN,
        };
        app.add_systems(
            Last,
            (move |mut ring: ResMut<FocusRing>| {
                ring.set_if_neq(restyled);
            })
            .before(UiPhase::FinalPaint),
        );
        app.update();
        let drawn = outline(&app, w.ringed).unwrap();
        assert_eq!(drawn.color, GREEN, "its colour at once");
        assert_eq!(laid_out(&app, w.ringed), (4.0, 6.0), "the old width still");
        app.update();
        assert_eq!(outline(&app, w.ringed), Some(restyled.outline()), "next");
        assert_eq!(laid_out(&app, w.ringed), (12.0, 2.0), "laid out next");
    }

    /// A ring inserted again unchanged writes no outline: nothing is drawn
    /// again for it.
    ///
    /// Wrong answer: every ringed outline marked as changed for any write
    /// to the ring, so drawn again each frame a game sets it (ruled out by
    /// the outline's change tick, as it was).
    #[test]
    fn a_ring_inserted_again_unchanged_writes_no_outline() {
        let (mut app, w) = app();
        focus(&mut app, Some(w.ringed));
        app.update();
        let tick = |app: &App| {
            app.world()
                .entity(w.ringed)
                .get_ref::<Outline>()
                .unwrap()
                .last_changed()
        };
        let before = tick(&app);
        let same = *app.world().resource::<FocusRing>();
        app.insert_resource(same);
        app.update();
        assert_eq!(tick(&app), before);
    }
}
