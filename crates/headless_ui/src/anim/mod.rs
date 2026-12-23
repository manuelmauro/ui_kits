//! Animations a widget plays once: a fade out.

mod inert;

use bevy::{ecs::relationship::Relationship, picking::Pickable, prelude::*, window::RequestRedraw};

use crate::a11y::HiddenFlag;
use crate::hold::{self, HeldAs, Holdable, Keys, hold_back};
use crate::popup::{PopupOf, UiTree};
use crate::schedule::{NextFrame, UiPhase};

/// What becomes of a node once it has faded out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
pub enum AfterFade {
    /// It stays, transparent.
    #[default]
    Stay,
    /// It is despawned, with everything under it, in the frame the fade
    /// ends and before the UI is laid out, so what lies beside it closes
    /// up in that frame.
    Despawn,
}

/// Fades a node and everything under it to transparent over `seconds`,
/// eased in and out (smoothstep): every colour the kit draws them in from
/// a [`Paint`](crate::paint::Paint), each by its own alpha. That is each
/// colour of the paints, of
///
/// - [`BackgroundColor`], [`OuterColor`], each side of a [`BorderColor`],
///   the [`Outline`], each stop of a [`BackgroundGradient`] and of a
///   [`BorderGradient`], each shadow of a [`BoxShadow`], and the tint of an
///   [`ImageNode`] ([`ImageTint`](crate::paint::ImageTint), written without
///   laying the screen out);
/// - [`TextColor`] (of text and its spans), [`TextShadow`],
///   [`TextBackgroundColor`], [`StrikethroughColor`], [`UnderlineColor`],
///   the colours of a [`TextCursorStyle`](bevy::text::TextCursorStyle)
///   ([`TextCursor`](crate::paint::TextCursor)), and the tint of an
///   [`InlineImage`] ([`InlineImageTint`](crate::paint::InlineImageTint));
///
/// and what the kit draws over a paint, or with none: a widget's ink on
/// the text, icons and marks in it ([`Inked`](crate::paint::Inked)), and a
/// focus indicator's outline, from its ring or its paint (see
/// [`FocusIndicator`](crate::focus::FocusIndicator)). Nothing is kept of
/// the node: the paint is the colour, and the fade's share of it is what
/// is drawn, so a paint written meanwhile, as a skin easing to another
/// look, fades from there, and the paint is drawn in full once the fade is
/// taken away.
///
/// - A colour component a node has without its paint, raw, is the
///   game's, and is not faded: write a `Paint` of it instead. A debug build
///   warns once of each node under a fade that has one in a colour that
///   shows, naming the paints to give it. A raw colour that is clear, as
///   Bevy's `Node` brings its background and border, is left alone.
/// - Not faded is what Bevy draws in colours no component holds: a
///   [`ViewportNode`]'s camera image, which it draws untinted, and a
///   `UiMaterial`'s own uniforms, which only the material knows.
/// - Under the node is what is under it in the tree and the popups of all
///   that, and theirs (see [`PopupOf`]): an open dropdown's list fades and
///   is inert with the screen the dropdown is on, though it is a UI root
///   of its own, drawn over the window. A popup given a parent is under
///   that parent instead.
/// - What is spawned or moved under the node while it fades, or after it
///   has faded and stayed, a popup opened there included, fades with it,
///   and is inert as it comes there; what is moved out from under it is
///   drawn in full and put back, as if the fade were taken away.
/// - A fade inside a fade multiplies: the inner node is as faint as both
///   make it.
/// - The node and everything under it are inert from the moment the fade
///   begins, as HTML's `inert` makes them, so nothing hovers, presses,
///   focuses or reads out a node on its way out, nor one left faded with
///   [`AfterFade::Stay`]:
///   - they take no pointer: the fade holds each at [`Pickable::IGNORE`].
///     A `Pickable` anyone else puts on such a node, writes or takes away
///     meanwhile, even `IGNORE` itself, is recorded, and the node is held
///     off the pointer again in that frame's [`UiPhase::FinalPaint`] (written
///     after the frame's picking, as in `Update`, it is never picked):
///     what was written comes back when the fade is taken away;
///   - they leave the tab order and directional navigation: the fade
///     holds their [`TabIndex`](bevy::input_focus::tab_navigation::TabIndex) and [`AutoDirectionalNavigation`](bevy::ui::auto_directional_navigation::AutoDirectionalNavigation) off
///     them, so they can't be focused at all. One put on such a node
///     meanwhile is recorded and taken off again as it is put there, and
///     the latest comes back when the fade is taken away. One taken off
///     meanwhile can't be seen, as the node has none, so the one from
///     before comes back;
///   - [`InputFocus`](bevy::input_focus::InputFocus) on one, or on a node
///     around it, is let go, so no key reaches them: in `PostUpdate`,
///     after a menu puts focus on what it opens, before Bevy sends the
///     frame's focus events and before the focus rings are drawn; and in
///     `PreUpdate`, before keys are sent to what has focus. Focus put on
///     one before the rings are drawn is let go in that frame (Bevy
///     sends the focus it gained, then lost). A key sent in the same frame as the one
///     that began the fade, as a second Enter, still reaches it. Nothing
///     is focused after, as in HTML when what has focus can no longer
///     take it;
///   - screen readers don't see them: the fade holds each one's
///     `AccessibilityNode` hidden, whenever it is put there, and a node
///     shown by anyone else meanwhile is hidden again before Bevy builds
///     the accessibility tree, and shown when the fade is taken away. A
///     node hidden in place by anyone else meanwhile looks as the fade
///     holds it, so comes back as it was before: to keep one hidden,
///     mark it [`HiddenFromScreenReaders`](crate::a11y::HiddenFromScreenReaders),
///     which holds it hidden as the fade does, as does a
///     [`CarouselPage`](crate::headless::CarouselPage) off the keys; it is
///     shown only once none does.
/// - Inserting it again on a node already fading keeps the time it has
///   faded for, not how far it got: the new `seconds` and `then` apply to
///   that time, so the fade never starts over, but a longer `seconds`
///   lightens the node (a second's fade half way, lengthened to two, is a
///   quarter of the way), a shorter one darkens it, and one lengthened
///   past its end, even after it ended, picks up from there. An endless
///   fade keeps no time: one shortened from it picks up where it was made
///   endless.
/// - Removing it puts the node back, in that frame's [`UiPhase::FinalPaint`]: its
///   paints drawn in full, and on the pointer, in the tab order, on the arrows
///   and before screen readers as it was, or as last written while it
///   faded. A write made before then, as one made along with the removal,
///   stands. Focus is let go no more from the removal on, but is not
///   given back.
///
/// Once a fade that stays is over, it writes nothing more unless something
/// else repaints the node or writes what it holds back.
///
/// The fades' share of a node is worked out once a frame, before the kit
/// draws its colours, for every colour of it to be drawn with: the product
/// of the shares of every fade it is under, its own included.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component, Clone)]
pub struct FadeOut {
    /// How long the fade takes. None, less or NaN is over at once;
    /// [`f32::INFINITY`] never gets anywhere, though the node is off the
    /// pointer all the same, and asks for no frame.
    pub seconds: f32,
    pub then: AfterFade,
}

impl FadeOut {
    pub const fn new(seconds: f32, then: AfterFade) -> FadeOut {
        FadeOut { seconds, then }
    }

    /// How far a fade has gone after `elapsed` seconds, from 0 to 1, before
    /// easing.
    fn progress(&self, elapsed: f32) -> f32 {
        // NaN seconds are taken as none, rather than as no colour at all.
        if self.seconds.is_nan() || self.seconds <= 0.0 {
            1.0
        } else {
            (elapsed / self.seconds).clamp(0.0, 1.0)
        }
    }

    /// How much of a node's alpha is left after `elapsed` seconds.
    fn left(&self, elapsed: f32) -> f32 {
        let t = self.progress(elapsed);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

/// How long a fading node has been fading. Kept apart from [`FadeOut`] so
/// that inserting the fade again doesn't start it over.
#[derive(Component, Clone, Copy, Debug, Default)]
struct Fading {
    elapsed: f32,
}

/// A node under a fade: the fade holds back how it takes the pointer
/// ([`Pickable`], at [`Pickable::IGNORE`]), its [`Keys`], off it, and its
/// hidden flag ([`HiddenFlag`]), set, by the rule of [`crate::hold`]. It
/// carries the fades' share of the node's colours in this frame, which
/// the derivation of each colour reads ([`crate::used`]).
#[derive(Debug)]
pub(crate) struct Faded {
    /// How much of its alpha the fades around the node leave each of its
    /// colours in this frame: the product of their shares, worked out as
    /// it is marked ([`mark_faded`]) and again in each frame by
    /// [`share_fades`]; none with no fade around it any more.
    left: Option<f32>,
}

impl Faded {
    /// How much of its alpha the fades around the node leave each of its
    /// colours in this frame, or none with no fade around it any more.
    pub(crate) fn left(&self) -> Option<f32> {
        self.left
    }
}

hold::holder!(Faded, (Pickable, Keys, HiddenFlag), kit);

/// How a node takes the pointer: off it, held by a fade.
impl Holdable for Pickable {
    const HELD: HeldAs<Self> = HeldAs::at(Pickable::IGNORE);
}

/// The animations alone, for a test that wants no more of the kit. Part of
/// [`HeadlessUiPlugin`](crate::HeadlessUiPlugin), and safe to add with it, before
/// or after: added more than once, it sets the fades up once.
pub struct AnimPlugin;

impl Plugin for AnimPlugin {
    fn build(&self, app: &mut App) {
        // While a plugin builds it isn't counted as added yet, so this
        // finds only an earlier one.
        if app.is_plugin_added::<AnimPlugin>() {
            return;
        }
        crate::schedule::add_phases(app);
        // Watching what a fade holds watches the mark's hidden flag too, so
        // this plugin is enough for the mark.
        hold::watch::<Faded>(app);
        // The derivation draws the colours, with the fades' share.
        app.add_plugins((crate::popup::PopupPlugin, crate::used::UsedPlugin))
            .register_type::<FadeOut>()
            .add_observer(start_fade)
            .add_observer(ask_for_a_fade)
            .add_observer(stop_fade)
            .add_observer(adopt_newcomer::<ChildOf>)
            .add_observer(adopt_newcomer::<PopupOf>)
            .add_observer(adopt_orphaned_popup)
            // Before the next key, for focus put on or moved under a fade
            // after the rings were drawn; and once a menu has put focus on
            // what it opens, for a fade begun or focus put there earlier.
            .add_systems(
                PreUpdate,
                inert::let_go_of_faded_focus.in_set(UiPhase::Ready),
            )
            .add_systems(Update, tick_fades.in_set(UiPhase::Behaviour))
            .add_systems(
                PostUpdate,
                inert::let_go_of_faded_focus
                    .in_set(UiPhase::FocusRings)
                    .in_set(crate::focus::LetGoOfFocus),
            )
            // Each faded node's share is worked out before the colours are
            // drawn with it. A `Pickable` written by someone else is held
            // back before a node no fade covers any more is let go, so a
            // write made along with the removal stands; and the node is
            // drawn in full before it too, as it is still marked as faded.
            .add_systems(
                Last,
                (
                    share_fades.before(crate::used::Derive),
                    (
                        hold_back::<Pickable>,
                        let_go_of_the_unfaded.after(crate::used::Derive),
                    )
                        .chain(),
                )
                    .in_set(UiPhase::FinalPaint),
            );
    }

    fn is_unique(&self) -> bool {
        false
    }
}

/// Marks `entity` and everything under it as fading, and holds back what
/// a fade holds: they are inert from then on. A node already
/// under another fade keeps what it had. Each is marked with the fades'
/// share of it as it is marked, so one marked after [`share_fades`] in a
/// frame, by a game's system in `Last`, is drawn and kept in that frame
/// as the fades around it have it.
fn mark_faded(
    entity: Entity,
    tree: &UiTree,
    unfaded: &Query<(), Without<Faded>>,
    commands: &mut Commands,
) {
    for entity in tree.down(entity) {
        if unfaded.contains(entity) {
            commands.queue(move |world: &mut World| {
                let left = share_in(world, entity);
                // Taken over already by a fade begun with this one, it
                // keeps what it had.
                if let Ok(mut node) = world.get_entity_mut(entity) {
                    hold::hold_with(&mut node, Faded { left });
                }
            });
        }
    }
}

/// The fades' share of `entity`, read from `world` as it is now: the
/// product of the shares of every fade it is under, its own included, or
/// none if it is under none. A fade whose clock isn't on yet has gone
/// nowhere.
fn share_in(world: &World, entity: Entity) -> Option<f32> {
    crate::popup::up_in(world, entity)
        .filter_map(|e| {
            let fade = world.get::<FadeOut>(e)?;
            Some(fade.left(world.get::<Fading>(e).map_or(0.0, |f| f.elapsed)))
        })
        .reduce(|left, share| left * share)
}

fn start_fade(
    add: On<Add<FadeOut>>,
    tree: UiTree,
    unfaded: Query<(), Without<Faded>>,
    mut commands: Commands,
) {
    commands.entity(add.entity).try_insert(Fading::default());
    mark_faded(add.entity, &tree, &unfaded, &mut commands);
}

/// Asks for the next frame for a fade put on or changed that is on its
/// way, as [`tick_fades`] does for one it moves: put on after the frame's
/// tick (a game's system in `PostUpdate` or `Last`), the fade starts in
/// the next frame, which nothing else would ask for.
fn ask_for_a_fade(
    insert: On<Insert<FadeOut>>,
    fades: Query<(&FadeOut, Option<&Fading>)>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let Ok((fade, fading)) = fades.get(insert.entity) else {
        return;
    };
    let elapsed = fading.map_or(0.0, |fading| fading.elapsed);
    if fade.seconds.is_finite() && fade.progress(elapsed) < 1.0 {
        redraw.write(RequestRedraw);
    }
}

fn stop_fade(remove: On<Remove<FadeOut>>, mut commands: Commands) {
    commands.entity(remove.entity).try_remove::<Fading>();
}

/// Marks what is put under a fading node as fading too, as it is put
/// there, whether spawned there or moved there from elsewhere, as a child
/// (`R` is [`ChildOf`]) or a popup ([`PopupOf`]), so it is inert before
/// anything reads it. What is moved out from under a fade is put back by
/// [`let_go_of_the_unfaded`], as [`share_fades`] finds no fade around it.
fn adopt_newcomer<R: Relationship>(
    insert: On<Insert<R>>,
    tree: UiTree,
    fades: Query<(), With<FadeOut>>,
    unfaded: Query<(), Without<Faded>>,
    mut commands: Commands,
) {
    let entity = insert.entity;
    if unfaded.contains(entity) && tree.up(entity).skip(1).any(|e| fades.contains(e)) {
        mark_faded(entity, &tree, &unfaded, &mut commands);
    }
}

/// Marks a popup that loses its parent as fading if a fade is around its
/// owner, which it is under from then on (see [`PopupOf`]), so it is inert
/// before anything reads it, as [`adopt_newcomer`] does what is put under
/// a fade.
fn adopt_orphaned_popup(
    remove: On<Remove<ChildOf>>,
    owners: Query<&PopupOf>,
    tree: UiTree,
    fades: Query<(), With<FadeOut>>,
    unfaded: Query<(), Without<Faded>>,
    mut commands: Commands,
) {
    let entity = remove.entity;
    if unfaded.contains(entity)
        && let Ok(&PopupOf(owner)) = owners.get(entity)
        && tree.up(owner).any(|e| fades.contains(e))
    {
        mark_faded(entity, &tree, &unfaded, &mut commands);
    }
}

/// Moves the fades' clocks on, and despawns the nodes whose fade is over
/// and asked for it. In `Update`, before the UI is laid out, so what lies
/// beside such a node closes up in the frame its fade ends, which is the
/// frame it would have been drawn clear. Asks for the next frame while a
/// fade that can end is not over.
fn tick_fades(
    mut roots: Query<(Entity, &FadeOut, &mut Fading)>,
    mut next: NextFrame,
    mut commands: Commands,
) {
    let mut moving = false;
    for (root, fade, mut fading) in &mut roots {
        // A fade that is over leaves its clock alone, and so does an
        // endless one, which never gets anywhere.
        if fade.progress(fading.elapsed) < 1.0 && fade.seconds.is_finite() {
            fading.elapsed += next.step();
        }
        let over = fade.progress(fading.elapsed) >= 1.0;
        // An endless fade never gets anywhere, so it is on no way.
        moving |= !over && fade.seconds.is_finite();
        if over && fade.then == AfterFade::Despawn {
            commands.entity(root).try_despawn();
        }
    }
    next.ask_if(moving);
}

/// Works out each faded node's share of the fades around it, once a frame,
/// for every derivation of its colours to read ([`Faded::left`]): from
/// each fade down through what is under it, so a node under two fades
/// takes both shares, one moved since takes those it is under now, and
/// one no fade covers any more none. Written past change detection, so a
/// settled screen writes nothing: nothing reads `Faded`'s change tick.
fn share_fades(
    roots: Query<(Entity, &FadeOut, &Fading)>,
    tree: UiTree,
    mut faded: Query<&mut Faded>,
) {
    for mut node in &mut faded {
        node.bypass_change_detection().left = None;
    }
    for (root, fade, fading) in &roots {
        let share = fade.left(fading.elapsed);
        for entity in tree.down(root) {
            if let Ok(mut node) = faded.get_mut(entity) {
                let node = node.bypass_change_detection();
                node.left = Some(node.left.map_or(share, |left| left * share));
            }
        }
    }
}

/// Lets go of each node no fade covers any more, which puts back what the
/// fade held back. Its colours were drawn in full before, in that frame.
fn let_go_of_the_unfaded(nodes: Query<(Entity, &Faded)>, mut commands: Commands) {
    for (entity, faded) in &nodes {
        if faded.left.is_none() {
            commands.queue(move |world: &mut World| {
                if let Ok(mut node) = world.get_entity_mut(entity) {
                    hold::let_go::<Faded>(&mut node);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::Paint;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AnimPlugin)
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                100,
            )));
        app
    }

    /// A fade takes the node and what is under it to transparent, then
    /// despawns them if asked.
    #[test]
    fn a_fade_clears_a_tree_and_then_takes_it_away() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        let text = app
            .world_mut()
            .spawn((
                Text::new("x"),
                Paint(TextColor(Color::WHITE)),
                ChildOf(root),
            ))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.45, AfterFade::Despawn));
        app.update();
        app.update();
        let alpha = app.world().get::<TextColor>(text).unwrap().0.alpha();
        assert!(alpha > 0.0 && alpha < 1.0, "halfway: {alpha}");
        for _ in 0..6 {
            app.update();
        }
        assert!(app.world().get_entity(root).is_err(), "gone once faded");
    }

    /// A fade that stays leaves the node in place, clear.
    #[test]
    fn a_fade_can_leave_the_node_clear() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let background = app.world().get::<BackgroundColor>(root).unwrap();
        assert_eq!(background.0.alpha(), 0.0);
    }

    fn alpha(app: &App, entity: Entity) -> f32 {
        app.world()
            .get::<BackgroundColor>(entity)
            .unwrap()
            .0
            .alpha()
    }

    /// Inserting a fade again on a node already fading keeps the fade
    /// running instead of snapping the node back to opaque.
    #[test]
    fn a_fade_inserted_again_keeps_running() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..8 {
            app.update();
        }
        let before = alpha(&app, root);
        assert!(before < 0.5, "well on its way: {before}");
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.update();
        let after = alpha(&app, root);
        assert!(after <= before, "kept fading: {before} then {after}");
    }

    /// A fade of no time clears the node at once, and despawns it at once
    /// if asked.
    #[test]
    fn a_fade_of_no_time_is_over_at_once() {
        let mut app = app();
        let stays = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        let goes = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .entity_mut(stays)
            .insert(FadeOut::new(0.0, AfterFade::Stay));
        app.world_mut()
            .entity_mut(goes)
            .insert(FadeOut::new(0.0, AfterFade::Despawn));
        app.update();
        assert_eq!(alpha(&app, stays), 0.0);
        assert!(app.world().get_entity(goes).is_err());
    }

    /// What is spawned under a fading node fades with it.
    #[test]
    fn what_comes_under_a_fade_fades_too() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        app.update();
        app.update();
        let late = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(root),
            ))
            .id();
        app.update();
        let at_once = alpha(&app, late);
        assert!(at_once < 1.0, "faded as it arrives: {at_once}");
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(alpha(&app, late), 0.0);
        assert_eq!(app.world().get::<Pickable>(late), Some(&Pickable::IGNORE));
    }

    /// A fade inside a fade: the inner node is as faint as both make it, and
    /// clear once either is over.
    #[test]
    fn fades_inside_fades_add_up() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        let inner = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(root),
            ))
            .id();
        app.world_mut()
            .entity_mut(inner)
            .insert(FadeOut::new(10.0, AfterFade::Stay));
        app.update();
        app.update();
        let alone = alpha(&app, inner);
        assert!(alone < 1.0 && alone > 0.9, "slowly: {alone}");
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.update();
        app.update();
        let both = alpha(&app, inner);
        assert!(both < alpha(&app, root), "fainter than either: {both}");
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(alpha(&app, root), 0.0);
        assert_eq!(alpha(&app, inner), 0.0);
    }

    /// Once a fade that stays is over, it writes nothing more.
    #[test]
    fn a_finished_fade_leaves_the_node_alone() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        let changed = |app: &App| {
            app.world()
                .entity(root)
                .get_ref::<BackgroundColor>()
                .unwrap()
                .last_changed()
        };
        let then = changed(&app);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(changed(&app), then);
    }

    /// Taking the fade away puts the node back as it was, and on the
    /// pointer again.
    #[test]
    fn taking_a_fade_away_brings_the_node_back() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..5 {
            app.update();
        }
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(alpha(&app, root), 1.0);
        assert_eq!(app.world().get::<Pickable>(root), None);
    }

    /// Taking the fade away puts back how the node took the pointer when
    /// the fade found it, not just the default.
    #[test]
    fn taking_a_fade_away_puts_back_how_the_node_took_the_pointer() {
        let mut app = app();
        let see_through = Pickable {
            should_block_lower: false,
            is_hoverable: true,
        };
        let root = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                see_through,
            ))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        app.update();
        assert_eq!(app.world().get::<Pickable>(root), Some(&Pickable::IGNORE));
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(app.world().get::<Pickable>(root), Some(&see_through));
    }

    /// Lets through what is under it, but hovers.
    const SEE_THROUGH: Pickable = Pickable {
        should_block_lower: false,
        is_hoverable: true,
    };

    /// A white node, `pickable` or not, 0.1 s into a fade of 1 s.
    fn fading(app: &mut App, pickable: Option<Pickable>) -> Entity {
        let mut node = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))));
        if let Some(pickable) = pickable {
            node.insert(pickable);
        }
        let node = node.id();
        app.update();
        app.world_mut()
            .entity_mut(node)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        app.update();
        app.update();
        node
    }

    fn pickable(app: &App, node: Entity) -> Option<Pickable> {
        app.world().get::<Pickable>(node).copied()
    }

    /// Takes the fade away from `node` and runs the frame.
    fn unfade(app: &mut App, node: Entity) {
        app.world_mut().entity_mut(node).remove::<FadeOut>();
        app.update();
    }

    /// Someone else's `Pickable` put on a node under a fade is held back:
    /// the node is off the pointer again by the end of that frame, and the
    /// write is what comes back once the fade is taken away.
    ///
    /// Wrong answers: a fade that takes the node off the pointer only as
    /// it begins, ruled out by the first check; one that puts back what
    /// the node had before the fade (nothing), by the second.
    #[test]
    fn a_pickable_written_under_a_fade_is_held_back_then_put_back() {
        let mut app = app();
        let node = fading(&mut app, None);
        app.world_mut().entity_mut(node).insert(SEE_THROUGH);
        app.update();
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE), "held back");
        unfade(&mut app, node);
        assert_eq!(
            pickable(&app, node),
            Some(SEE_THROUGH),
            "the write put back"
        );
    }

    /// A `Pickable` someone else takes away under a fade: the node stays
    /// off the pointer, and has none once the fade is taken away.
    ///
    /// Wrong answers: a fade that doesn't look again once it has begun,
    /// leaving the node on the pointer (Bevy's default) while it fades;
    /// one that puts back the `Pickable` from before the fade.
    #[test]
    fn a_pickable_taken_away_under_a_fade_stays_away() {
        let mut app = app();
        let node = fading(&mut app, Some(SEE_THROUGH));
        app.world_mut().entity_mut(node).remove::<Pickable>();
        app.update();
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE), "held back");
        unfade(&mut app, node);
        assert_eq!(pickable(&app, node), None);
    }

    /// A [`Pickable::IGNORE`] someone else writes under a fade is theirs,
    /// though it is just what the fade holds the node at: it is what
    /// comes back.
    ///
    /// Wrong answer: a write known by its value alone, so one equal to
    /// the fade's is taken for the fade's and the node comes back on the
    /// pointer.
    #[test]
    fn an_ignore_written_under_a_fade_is_the_writers() {
        let mut app = app();
        let node = fading(&mut app, None);
        app.world_mut().entity_mut(node).insert(Pickable::IGNORE);
        app.update();
        unfade(&mut app, node);
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE));
    }

    /// A `Pickable` written as the fade is taken away, in the same frame,
    /// is what the node keeps.
    ///
    /// Wrong answer: the fade putting back what it last saw, over the
    /// write, since it puts the node back only in `Last`.
    #[test]
    fn a_pickable_written_as_the_fade_goes_is_kept() {
        let mut app = app();
        let node = fading(&mut app, Some(SEE_THROUGH));
        app.world_mut()
            .entity_mut(node)
            .remove::<FadeOut>()
            .insert(Pickable::IGNORE);
        app.update();
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE));
    }

    /// A `Pickable` written just after the fade takes the node off the
    /// pointer, with nothing run between, is the writer's.
    ///
    /// Wrong answer: the fade's own write known by its change tick alone,
    /// which a write straight after it shares.
    #[test]
    fn a_pickable_written_just_after_the_fade_begins_is_the_writers() {
        let mut app = app();
        let node = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(node)
            .insert(FadeOut::new(1.0, AfterFade::Stay))
            .insert(Pickable::IGNORE);
        app.update();
        unfade(&mut app, node);
        assert_eq!(pickable(&app, node), Some(Pickable::IGNORE));
    }

    /// A node and one under it, both brought under a fade in one frame,
    /// moved out again: each is put back as it was before the fade.
    ///
    /// Wrong answer: the node under the other taken over twice, once with
    /// each, the second time finding it off the pointer as the first left
    /// it and keeping that.
    #[test]
    fn a_tree_brought_under_a_fade_and_out_comes_back_as_it_was() {
        let mut app = app();
        let root = fading(&mut app, None);
        let elsewhere = app.world_mut().spawn(Node::default()).id();
        let inner = app.world_mut().spawn(Node::default()).id();
        let outer = app
            .world_mut()
            .spawn((Node::default(), SEE_THROUGH, ChildOf(root)))
            .add_child(inner)
            .id();
        app.update();
        assert_eq!(pickable(&app, inner), Some(Pickable::IGNORE));
        app.world_mut().entity_mut(outer).insert(ChildOf(elsewhere));
        app.update();
        assert_eq!(pickable(&app, inner), None);
        assert_eq!(pickable(&app, outer), Some(SEE_THROUGH));
    }

    /// A finished fade inserted again with longer to go picks up from
    /// where it ended, not from how long ago that was: the node comes back
    /// most of the way and fades from there.
    #[test]
    fn a_finished_fade_lengthened_picks_up_where_it_ended() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..10 {
            app.update();
        }
        assert_eq!(alpha(&app, root), 0.0);
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(2.0, AfterFade::Stay));
        app.update();
        let alpha = alpha(&app, root);
        assert!(alpha > 0.85, "picked up near the start: {alpha}");
    }

    /// A node moved under a fading node fades with it and leaves the
    /// pointer; moved out again, it comes back.
    #[test]
    fn a_node_moved_under_a_fade_fades_and_moved_out_comes_back() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        let other = app.world_mut().spawn(Node::default()).id();
        let moved = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(other),
            ))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(0.2, AfterFade::Stay));
        for _ in 0..3 {
            app.update();
        }
        app.world_mut().entity_mut(moved).insert(ChildOf(root));
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(alpha(&app, moved), 0.0);
        assert_eq!(app.world().get::<Pickable>(moved), Some(&Pickable::IGNORE));
        app.world_mut().entity_mut(moved).insert(ChildOf(other));
        app.update();
        app.update();
        assert_eq!(alpha(&app, moved), 1.0);
        assert_eq!(app.world().get::<Pickable>(moved), None);
    }

    /// A white node 0.3 s into a fade of 1 s: a test app's first frame
    /// moves the clock on by nothing, each after by 0.1 s. The frame `app`
    /// runs next takes it to 0.4 s, where its alpha is 0.648.
    fn fading_white_node(app: &mut App) -> Entity {
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        root
    }

    /// What is spawned under a fading node late in a frame, in
    /// `PostUpdate`, after `Update`, is as faint as the node in that very
    /// frame, and takes no pointer.
    ///
    /// Wrong answer: adopting newcomers at a point in the frame before the
    /// last system that spawns them, which draws them unfaded for a frame.
    /// Ruled out by: the newcomer's alpha checked in the frame it arrives,
    /// against the fading node's, not merely below one.
    #[test]
    fn what_comes_under_a_fade_late_in_a_frame_fades_in_that_frame() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        app.add_systems(
            PostUpdate,
            move |mut commands: Commands, mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    commands.spawn((
                        Node::default(),
                        Paint(BackgroundColor(Color::WHITE)),
                        ChildOf(root),
                        Late,
                    ));
                }
            },
        );
        app.update();
        let late = single::<Late>(&mut app);
        let faint = alpha(&app, root);
        assert!(faint > 0.0 && faint < 1.0, "fading: {faint}");
        assert_eq!(alpha(&app, late), faint, "as faint as its fade");
        assert_eq!(app.world().get::<Pickable>(late), Some(&Pickable::IGNORE));
    }

    /// A node moved under a fading node late in a frame, in `PostUpdate`,
    /// is as faint as the node in that frame, and takes no pointer.
    ///
    /// Wrong answer: looking for nodes moved under a fade before the last
    /// system that moves them. Ruled out by: the move made after `Update`.
    #[test]
    fn a_node_moved_under_a_fade_late_in_a_frame_fades_in_that_frame() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        let moved = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.add_systems(
            PostUpdate,
            move |mut commands: Commands, mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    commands.entity(moved).insert(ChildOf(root));
                }
            },
        );
        app.update();
        let faint = alpha(&app, root);
        assert!(faint < 1.0, "fading: {faint}");
        assert_eq!(alpha(&app, moved), faint);
        assert_eq!(app.world().get::<Pickable>(moved), Some(&Pickable::IGNORE));
    }

    /// Runs `once` in the next frame from a game's system in `Last`,
    /// ordered against none of the kit's, so its commands may land after
    /// the fades' shares are worked out in that frame.
    fn in_last_once(app: &mut App, once: impl FnOnce(&mut Commands) + Send + Sync + 'static) {
        let mut once = Some(once);
        app.add_systems(Last, move |mut commands: Commands| {
            if let Some(once) = once.take() {
                once(&mut commands);
            }
        });
    }

    /// Whether `entity` is as faint as `root`, fading, and off the pointer.
    fn faded_with(app: &App, entity: Entity, root: Entity, what: &str) {
        let faint = alpha(app, root);
        assert!(faint > 0.0 && faint < 1.0, "{what}: fading: {faint}");
        assert_eq!(alpha(app, entity), faint, "{what}: as faint as its fade");
        assert_eq!(
            app.world().get::<Pickable>(entity),
            Some(&Pickable::IGNORE),
            "{what}: off the pointer"
        );
    }

    /// A fade a game puts on from `Last`, ordered against none of the
    /// kit's systems, fades the node and what is under it, which are inert
    /// from then on: frame after frame.
    ///
    /// Wrong answer: a node no fade had covered when the shares were worked
    /// out taken for one no fade covers, and let go in the frame it is
    /// marked, never to be marked again (ruled out by the child, and the
    /// root, still faded frames later).
    #[test]
    fn a_fade_put_on_in_last_fades() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        let child = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(root),
            ))
            .id();
        app.update();
        in_last_once(&mut app, move |commands| {
            commands
                .entity(root)
                .insert(FadeOut::new(1.0, AfterFade::Stay));
        });
        for frame in 1..=4 {
            app.update();
            assert!(app.world().get::<Faded>(root).is_some(), "{frame}: root");
            if frame > 1 {
                faded_with(&app, child, root, &format!("frame {frame}"));
            }
        }
    }

    /// What a game spawns under a fading node from `Last`, ordered against
    /// none of the kit's systems, fades with it and is inert, frame after
    /// frame.
    ///
    /// Wrong answer: the newcomer, marked after the shares were worked
    /// out, let go in that frame (ruled out by it faded in the frames
    /// after).
    #[test]
    fn what_is_spawned_under_a_fade_in_last_fades() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        in_last_once(&mut app, move |commands| {
            commands.spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(root),
                Late,
            ));
        });
        app.update();
        let late = single::<Late>(&mut app);
        for frame in 1..=2 {
            app.update();
            faded_with(&app, late, root, &format!("frame {frame}"));
        }
    }

    /// What a game spawns under two fading nodes in `Last` after the
    /// fades' shares are worked out, but before the colours are drawn, is
    /// drawn as faint as the inner node in that very frame: it is marked
    /// with the product of both fades' shares.
    ///
    /// Wrong answers: a newcomer marked with no share, drawn in full in
    /// that frame (ruled out by its alpha, the inner node's); one marked
    /// with the nearest fade's share alone, or the shares summed (ruled
    /// out by the same, both fades under way, of unlike lengths).
    #[test]
    fn what_is_spawned_between_the_shares_and_the_draw_fades_in_that_frame() {
        let mut app = app();
        let outer = fading_white_node(&mut app);
        let inner = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(outer),
                FadeOut::new(2.0, AfterFade::Stay),
            ))
            .id();
        app.update();
        app.update();
        let (both, alone) = (alpha(&app, inner), alpha(&app, outer));
        assert!(0.0 < both && both < alone && alone < 1.0, "{both} {alone}");
        let mut once = true;
        app.add_systems(
            Last,
            (move |mut commands: Commands| {
                if std::mem::take(&mut once) {
                    commands.spawn((
                        Node::default(),
                        Paint(BackgroundColor(Color::WHITE)),
                        ChildOf(inner),
                        Late,
                    ));
                }
            })
            .after(share_fades)
            .before(crate::used::Derive),
        );
        app.update();
        let late = single::<Late>(&mut app);
        faded_with(&app, late, inner, "in its frame");
    }

    /// A paint written under a fade late in a frame, as a kit's look or a
    /// glow may write one after `Update`, is drawn as faint as the fade
    /// makes it, in that frame.
    ///
    /// Wrong answer: drawing before the last system that paints a node,
    /// which leaves that paint drawn at full strength. Ruled out by: the
    /// paint written in `PostUpdate`, every frame, and checked each time.
    #[test]
    fn a_colour_written_under_a_fade_late_in_a_frame_is_faded() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        let child = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(root),
            ))
            .id();
        app.update();
        app.add_systems(
            PostUpdate,
            move |mut paints: Query<&mut Paint<BackgroundColor>>| {
                paints.get_mut(child).unwrap().0 = BackgroundColor(Color::WHITE);
            },
        );
        for _ in 0..2 {
            app.update();
            let faint = alpha(&app, root);
            assert!(faint < 1.0, "still fading: {faint}");
            assert_eq!(alpha(&app, child), faint);
        }
    }

    /// What lies beside a node despawned by its fade closes up in the frame
    /// the fade ends, as if the node had been despawned in `Update`.
    ///
    /// Wrong answer: despawning where the fade dims, in `Last`, after the
    /// UI is laid out, which leaves the gap for a frame more. Ruled out by:
    /// the node below it checked in that very frame, at the top.
    #[test]
    fn what_a_faded_node_leaves_closes_up_in_the_frame_it_ends() {
        let mut app = ui_testkit::layout_app(400, 800, AnimPlugin);
        let column = Node {
            flex_direction: FlexDirection::Column,
            ..default()
        };
        let tall = Node {
            height: Val::Px(100.0),
            ..default()
        };
        let column = app.world_mut().spawn(column).id();
        let going = app
            .world_mut()
            .spawn((
                tall.clone(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(column),
            ))
            .id();
        let below = app.world_mut().spawn((tall, ChildOf(column))).id();
        ui_testkit::frames(&mut app, 2);
        assert_eq!(ui_testkit::rect(&app, below).min.y, 100.0);
        app.world_mut()
            .entity_mut(going)
            .insert(FadeOut::new(0.0, AfterFade::Despawn));
        app.update();
        assert!(app.world().get_entity(going).is_err(), "gone");
        assert_eq!(ui_testkit::rect(&app, below).min.y, 0.0, "closed up");
    }

    #[derive(Component)]
    struct Late;

    fn single<C: Component>(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<C>>()
            .single(app.world())
            .unwrap()
    }

    /// A fade of no number of seconds is over at once, like one of none,
    /// rather than painting the node with no colour at all.
    #[test]
    fn a_fade_of_nan_seconds_is_over_at_once() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(f32::NAN, AfterFade::Stay));
        app.update();
        assert_eq!(alpha(&app, root), 0.0);
    }

    /// A fade of endless seconds never gets anywhere: the node stays as it
    /// was, though off the pointer.
    #[test]
    fn a_fade_of_endless_seconds_never_fades() {
        let mut app = app();
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(f32::INFINITY, AfterFade::Despawn));
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(alpha(&app, root), 1.0);
        assert!(app.world().get_entity(root).is_ok());
    }

    /// An endless fade keeps no time, so one shortened from it starts
    /// where it was made endless.
    ///
    /// Wrong answer: an endless fade's clock running on with the frames
    /// that happen to come, which an idle app doesn't run: shortened, it
    /// would be further along the more frames came. Ruled out by: a fade
    /// made endless part way, shortened back after four frames, as far as
    /// one shortened back after one.
    #[test]
    fn a_fade_made_endless_keeps_no_time() {
        // Frames of 0.1 s, the fade a second long: `paused` frames made
        // endless after `before`, then `after` back at a second.
        let run = |before: usize, paused: usize, after: usize| {
            let mut app = app();
            let root = app
                .world_mut()
                .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
                .id();
            app.update();
            let fade = |seconds| FadeOut::new(seconds, AfterFade::Stay);
            app.world_mut().entity_mut(root).insert(fade(1.0));
            for _ in 0..before {
                app.update();
            }
            app.world_mut().entity_mut(root).insert(fade(f32::INFINITY));
            for _ in 0..paused {
                app.update();
            }
            app.world_mut().entity_mut(root).insert(fade(1.0));
            for _ in 0..after {
                app.update();
            }
            alpha(&app, root)
        };
        let briefly = run(3, 1, 2);
        assert!(briefly > 0.0 && briefly < 1.0, "part way: {briefly}");
        assert_eq!(run(3, 4, 2), briefly);
    }

    /// A colour to fade, unlike white in hue and alpha, so that one faded
    /// by another's share shows.
    const RED: Color = Color::srgba(0.9, 0.1, 0.2, 0.8);

    /// `colour` as far faded as a node whose white background a fade has
    /// taken to `left`.
    fn faded(colour: Color, left: f32) -> Color {
        colour.with_alpha(colour.alpha() * left)
    }

    /// An outline's paint put on a node under a fade, late in a frame, is
    /// as faint as the node in that frame, and is drawn in full once the
    /// fade is taken away.
    ///
    /// Wrong answer: a node's share worked out before the last system that
    /// paints it, or only for the paints it had as the fade found it.
    /// Ruled out by: the paint inserted in `PostUpdate`, after the fade
    /// began.
    #[test]
    fn an_outline_put_on_under_a_fade_is_as_faint_as_its_node() {
        let mut app = app();
        let root = fading_white_node(&mut app);
        app.add_systems(
            PostUpdate,
            move |mut commands: Commands, mut once: Local<bool>| {
                if !std::mem::replace(&mut *once, true) {
                    let ring = Outline::new(Val::Px(2.0), Val::ZERO, RED);
                    commands.entity(root).insert(Paint(ring));
                }
            },
        );
        app.update();
        let left = alpha(&app, root);
        assert!(left > 0.0 && left < 1.0, "fading: {left}");
        let ring = |app: &App| app.world().get::<Outline>(root).unwrap().color;
        assert_eq!(ring(&app), faded(RED, left));
        app.world_mut().entity_mut(root).remove::<FadeOut>();
        app.update();
        assert_eq!(ring(&app), RED);
    }

    /// When, in a fade over two nodes, a game's observer despawns one.
    #[derive(Clone, Copy, Debug)]
    enum Despawned {
        /// As its keys are taken off.
        KeysTakenOff,
        /// At the first change to it at all: an observer of any insert.
        AnyInsert,
        /// As its keys are put back, once the fade is taken away.
        KeysPutBack,
    }

    /// A node a game despawns from its observer of what the fade does to
    /// it, as the fade takes it over or lets it go, is left gone, and the
    /// fade goes on: the node beside it fades, and comes back as it was
    /// once the fade is taken away, on the keys and the pointer again.
    ///
    /// Wrong answer: a hold or a let go that goes on with the node gone,
    /// which panics the app, or one that stops at it and leaves the rest
    /// of the fade undone. Ruled out by: the frames run, and the node
    /// beside off the pointer and the keys while faded, then back.
    #[test]
    fn a_node_despawned_by_the_game_as_a_fade_holds_it_leaves_the_fade_going() {
        use bevy::input_focus::tab_navigation::TabIndex;
        fn despawn(entity: Entity, node: Entity, commands: &mut Commands) {
            if entity == node {
                commands.entity(node).try_despawn();
            }
        }
        for when in [
            Despawned::KeysTakenOff,
            Despawned::AnyInsert,
            Despawned::KeysPutBack,
        ] {
            let mut app = app();
            let world = app.world_mut();
            let root = world.spawn(Node::default()).id();
            let keys = || {
                (
                    TabIndex(1),
                    Paint(BackgroundColor(Color::WHITE)),
                    ChildOf(root),
                )
            };
            let gone = world.spawn(keys()).id();
            let kept = world.spawn(keys()).id();
            let observe = |world: &mut World| match when {
                Despawned::KeysTakenOff => {
                    world.add_observer(move |e: On<Remove<TabIndex>>, mut c: Commands| {
                        despawn(e.entity, gone, &mut c);
                    });
                }
                Despawned::AnyInsert => {
                    world.add_observer(move |e: On<Insert<()>>, mut c: Commands| {
                        despawn(e.entity, gone, &mut c);
                    });
                }
                Despawned::KeysPutBack => {
                    world.add_observer(move |e: On<Insert<TabIndex>>, mut c: Commands| {
                        despawn(e.entity, gone, &mut c);
                    });
                }
            };
            if !matches!(when, Despawned::KeysPutBack) {
                observe(world);
            }
            app.update();
            app.world_mut()
                .entity_mut(root)
                .insert(FadeOut::new(0.2, AfterFade::Stay));
            app.update();
            if matches!(when, Despawned::KeysPutBack) {
                observe(app.world_mut());
            }
            app.update();
            let node = app.world().entity(kept);
            assert_eq!(node.get::<TabIndex>(), None, "{when:?}: off the keys");
            assert_eq!(node.get::<Pickable>(), Some(&Pickable::IGNORE), "{when:?}");
            assert!(alpha(&app, kept) < 1.0, "{when:?}: fading");
            unfade(&mut app, root);
            assert!(app.world().get_entity(gone).is_err(), "{when:?}: despawned");
            let node = app.world().entity(kept);
            assert_eq!(node.get::<TabIndex>(), Some(&TabIndex(1)), "{when:?}: keys");
            assert_eq!(node.get::<Pickable>(), None, "{when:?}: on the pointer");
            assert_eq!(alpha(&app, kept), 1.0, "{when:?}: back");
        }
    }

    /// Spawns a node painted white under a white root, and has the root
    /// fade out for a while: the node is half dimmed. Gives the root and
    /// the node.
    fn half_faded(app: &mut App) -> (Entity, Entity) {
        let root = app
            .world_mut()
            .spawn((Node::default(), Paint(BackgroundColor(Color::WHITE))))
            .id();
        let node = app
            .world_mut()
            .spawn((
                Node::default(),
                Paint(BackgroundColor(Color::WHITE)),
                ChildOf(root),
            ))
            .id();
        app.update();
        app.world_mut()
            .entity_mut(root)
            .insert(FadeOut::new(1.0, AfterFade::Stay));
        for _ in 0..4 {
            app.update();
        }
        let left = alpha(app, node);
        assert!(0.0 < left && left < 1.0, "half dimmed: {left}");
        (root, node)
    }

    /// A copy of a node under a fade is the node as the game set it, to
    /// the fade as to every other holder: one under no fade is drawn in
    /// its paint, and takes the pointer as the game had it; one under the
    /// same fade is dimmed as the node is, and drawn in full with it; a
    /// copy of the faded root fades anew, and is drawn in full once its
    /// fade is taken away.
    ///
    /// Wrong answers: the copy taken for faded, as the clone found the
    /// node, though it is under no fade (ruled out by its paint drawn in
    /// full, and no `Faded`); and a copy under the fade dimmed again from
    /// there (ruled out by the copy's alpha the node's).
    #[test]
    fn a_copy_of_a_faded_node_is_the_node_as_the_game_set_it() {
        let mut app = app();
        let (root, node) = half_faded(&mut app);
        let alone = app
            .world_mut()
            .entity_mut(node)
            .clone_and_spawn_with_opt_out(|builder| {
                builder.deny::<ChildOf>();
            });
        let beside = app.world_mut().entity_mut(node).clone_and_spawn();
        let root_copy = app.world_mut().entity_mut(root).clone_and_spawn();
        app.update();
        assert_eq!(alpha(&app, alone), 1.0, "alone: its own colour");
        assert_eq!(
            app.world().get::<Pickable>(alone),
            None,
            "alone: the game's"
        );
        assert!(!app.world().entity(alone).contains::<Faded>());
        assert_eq!(
            alpha(&app, beside),
            alpha(&app, node),
            "beside: as the node"
        );
        for fading in [root, root_copy] {
            app.world_mut().entity_mut(fading).remove::<FadeOut>();
        }
        app.update();
        for (entity, at) in [
            (node, "node"),
            (beside, "beside"),
            (root_copy, "root's copy"),
        ] {
            assert_eq!(alpha(&app, entity), 1.0, "{at}: back");
        }
    }
}
