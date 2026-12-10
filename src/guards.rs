//! Guards: while a powerup lies on the field, an enemy in a thinking cap guards it (asked for by
//! the user: block the yellow ball's way to it). The yellow ball needs powerups to grow strong
//! enough for the heavy balls, so the enemies make it fight for every one.
//!
//! Each powerup gets one guard: the nearest thinking cap that's free. Powerups lying close
//! together (they gather in the middle) share one. The strongest powerups get theirs first, in
//! case there are fewer thinking caps than powerups. A guard stays on duty until its powerup is
//! picked up (or until it bluffs for a while: see `mindsets.rs`); the other thinking caps go on
//! hunting the yellow ball.
//!
//! How a guard plays it (see `tactics.rs`): it stands between the powerup and the yellow ball, a
//! little way out from the powerup, and slides round to stay in the way as the yellow ball moves.
//! When the yellow ball charges at it, it comes out to meet it head-on, like any thinking cap.
//! When the yellow ball comes close to the powerup, it strikes it, away from the powerup.

use bevy::prelude::*;

use crate::mindsets::Mindset;
use crate::powerups::Powerup;
use crate::smash::Dazed;
use crate::tactics;
use crate::thinking_caps::ThinkingCap;

/// Powerups this close together (pixels, center to center) share a guard: one post covers both.
const SHARED_GUARD_DISTANCE: f32 = 60.0;

pub struct GuardsPlugin;

impl Plugin for GuardsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, post_guards.before(tactics::plan_moves));
    }
}

/// Relieve the guards whose powerup is gone, and post one at each powerup that has none.
fn post_guards(
    powerups: Query<(Entity, &Powerup)>,
    mut thinking_caps: Query<(&Transform, &mut ThinkingCap, Has<Dazed>)>,
) {
    for (_, mut thinking_cap, dazed) in &mut thinking_caps {
        let off_duty = thinking_cap
            .guards
            .is_some_and(|powerup| !powerups.contains(powerup) || !can_guard(&thinking_cap, dazed));
        if off_duty {
            thinking_cap.guards = None;
        }
    }

    let mut strongest_first: Vec<_> = powerups.iter().collect();
    strongest_first.sort_by_key(|(_, powerup)| std::cmp::Reverse(powerup.kind));

    for (powerup, &Powerup { resting_place, .. }) in strongest_first {
        let guarded = thinking_caps
            .iter()
            .filter_map(|(_, thinking_cap, _)| powerups.get(thinking_cap.guards?).ok())
            .any(|(_, guarded)| {
                guarded.resting_place.distance(resting_place) <= SHARED_GUARD_DISTANCE
            });
        if guarded {
            continue;
        }

        let distance_to_powerup =
            |transform: &Transform| transform.translation.truncate().distance(resting_place);
        let nearest_free = thinking_caps
            .iter_mut()
            .filter(|(_, thinking_cap, dazed)| {
                thinking_cap.guards.is_none() && can_guard(thinking_cap, *dazed)
            })
            .min_by(|(a, ..), (b, ..)| distance_to_powerup(a).total_cmp(&distance_to_powerup(b)));
        if let Some((_, mut thinking_cap, _)) = nearest_free {
            thinking_cap.guards = Some(powerup);
        }
    }
}

/// A dazed thinking cap can't steer (see `smash.rs`), and a bluffing one doesn't plan anything
/// (see `mindsets.rs`): neither can guard.
fn can_guard(thinking_cap: &ThinkingCap, dazed: bool) -> bool {
    !dazed && thinking_cap.mind.mindset != Mindset::Bluffing
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::powerups::PowerupKind;

    /// A thinking cap at `position`, planning (not bluffing).
    fn thinking_cap_at(world: &mut World, position: Vec2) -> Entity {
        let mut thinking_cap = ThinkingCap::default();
        thinking_cap.mind.mindset = Mindset::Planning;
        let transform = Transform::from_translation(position.extend(0.0));
        world.spawn((thinking_cap, transform)).id()
    }

    fn powerup_at(world: &mut World, position: Vec2, kind: PowerupKind) -> Entity {
        world.spawn(Powerup::floating_at(position, kind)).id()
    }

    /// The powerup this thinking cap guards.
    fn guarded_by(world: &World, thinking_cap: Entity) -> Option<Entity> {
        world.get::<ThinkingCap>(thinking_cap).unwrap().guards
    }

    fn post_guards_in(world: &mut World) {
        world.run_system_once(post_guards).unwrap();
    }

    #[test]
    fn the_nearest_thinking_cap_guards_a_powerup_until_it_is_picked_up() {
        let mut world = World::new();
        let near = thinking_cap_at(&mut world, Vec2::new(100.0, 0.0));
        let far = thinking_cap_at(&mut world, Vec2::new(500.0, 0.0));
        let powerup = powerup_at(&mut world, Vec2::ZERO, PowerupKind::Heavier);

        post_guards_in(&mut world);
        assert_eq!(guarded_by(&world, near), Some(powerup));
        assert_eq!(guarded_by(&world, far), None);

        world.despawn(powerup);
        post_guards_in(&mut world);
        assert_eq!(guarded_by(&world, near), None);
    }

    #[test]
    fn a_dazed_or_bluffing_guard_goes_off_duty_and_another_takes_over() {
        let mut world = World::new();
        let guard = thinking_cap_at(&mut world, Vec2::ZERO);
        let next = thinking_cap_at(&mut world, Vec2::new(400.0, 0.0));
        let last = thinking_cap_at(&mut world, Vec2::new(800.0, 0.0));
        let powerup = powerup_at(&mut world, Vec2::ZERO, PowerupKind::Heavier);
        post_guards_in(&mut world);
        assert_eq!(guarded_by(&world, guard), Some(powerup));

        // Smashed: it flies off, and can't steer.
        world.entity_mut(guard).insert(Dazed::default());
        post_guards_in(&mut world);
        assert_eq!(guarded_by(&world, guard), None);
        assert_eq!(guarded_by(&world, next), Some(powerup));

        let mut thinking_cap = world.get_mut::<ThinkingCap>(next).unwrap();
        thinking_cap.mind.mindset = Mindset::Bluffing;
        post_guards_in(&mut world);
        assert_eq!(guarded_by(&world, next), None);
        assert_eq!(guarded_by(&world, last), Some(powerup));
    }

    #[test]
    fn powerups_close_together_share_a_guard() {
        let mut world = World::new();
        let first = thinking_cap_at(&mut world, Vec2::ZERO);
        let second = thinking_cap_at(&mut world, Vec2::new(100.0, 0.0));
        powerup_at(&mut world, Vec2::ZERO, PowerupKind::Heavier);
        powerup_at(&mut world, Vec2::new(30.0, 0.0), PowerupKind::MuchHeavier);

        post_guards_in(&mut world);
        let guards = [first, second].map(|thinking_cap| guarded_by(&world, thinking_cap));
        assert_eq!(guards.iter().flatten().count(), 1, "{guards:?}");
    }

    #[test]
    fn the_strongest_powerup_is_guarded_first() {
        let mut world = World::new();
        let only = thinking_cap_at(&mut world, Vec2::ZERO);
        powerup_at(&mut world, Vec2::new(100.0, 0.0), PowerupKind::Heavier);
        let huge = powerup_at(&mut world, Vec2::new(600.0, 0.0), PowerupKind::Huge);

        post_guards_in(&mut world);
        assert_eq!(guarded_by(&world, only), Some(huge));
    }
}
