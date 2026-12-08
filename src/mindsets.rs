//! Mindsets: what an enemy in a thinking cap (see `thinking_caps.rs`) has in mind for a while.
//! Every `MINDSET_SECONDS` each one makes up its mind again, at random (asked for by the user):
//! - Mostly it plans its best strike, as `tactics.rs` describes.
//! - One time in ten it counters: it reads the yellow ball by the curve it's making right now (how
//!   fast its heading turns, see `PlayerHabits::turn_rate`) instead of by its habits. It expects
//!   the yellow ball to keep curving that way, and plans its strike on that curve: it meets the
//!   yellow ball head-on where its curve takes it, a counter-trajectory.
//! - One time in twenty it bluffs: it makes fake moves, darting to a random spot near the yellow
//!   ball and stopping there, then on to the next, and never strikes. It looks just as threatening
//!   as the others, but it doesn't come: that throws the player off.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::adversary::{self, RedBall};
use crate::arena::Arena;
use crate::physics::{Body, Thruster};
use crate::player::Player;
use crate::spikes::{GravityWell, Spikes};
use crate::tactics;
use crate::thinking_caps::ThinkingCap;

/// A thinking cap keeps its mindset this many seconds, then makes up its mind again.
const MINDSET_SECONDS: f32 = 10.0;
/// The chance (0 to 1) that it bluffs for the next while,
const BLUFF_CHANCE: f32 = 0.05;
/// and that it counters.
const COUNTER_CHANCE: f32 = 0.1;

/// Bluffing, it darts to a new spot after a random wait between these two (seconds): about as long
/// as it takes to get there and stop.
const MIN_DART_SECONDS: f32 = 0.6;
const MAX_DART_SECONDS: f32 = 1.5;
/// Each spot is a random distance between these two from the yellow ball (pixels): close enough to
/// look like a threat,
const MIN_DART_DISTANCE: f32 = 120.0;
const MAX_DART_DISTANCE: f32 = 400.0;
/// and at least this many pixels clear of the walls: a ball darting to a spot right at a wall
/// would hit it.
const DART_WALL_CLEARANCE: f32 = 80.0;
/// How many random spots it tries for one clear of all spikes, before it stays where it is.
const DART_TRIES: usize = 20;

pub struct MindsetsPlugin;

impl Plugin for MindsetsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (change_minds, dart_about)
                .chain()
                .before(tactics::plan_moves),
        );
    }
}

/// What a thinking cap is up to for now (see the top of this file).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mindset {
    /// Plan its best strike (see `tactics.rs`).
    Planning,
    /// Plan its strike on the curve the yellow ball is making.
    Countering,
    /// Dart about near the yellow ball at random, never striking.
    Bluffing,
}

impl Mindset {
    /// A mindset picked at random, with the odds the user asked for.
    fn at_random() -> Self {
        let roll = fastrand::f32();
        if roll < BLUFF_CHANCE {
            Mindset::Bluffing
        } else if roll < BLUFF_CHANCE + COUNTER_CHANCE {
            Mindset::Countering
        } else {
            Mindset::Planning
        }
    }
}

/// What a thinking cap has in mind, and when it changes its mind.
pub struct Mind {
    pub mindset: Mindset,
    /// Counts down to its next change of mind.
    change_of_mind: Timer,
    /// While bluffing: counts down to its next dart.
    next_dart: Timer,
}

impl Default for Mind {
    /// A mind just made up, at random.
    fn default() -> Self {
        Mind {
            mindset: Mindset::at_random(),
            change_of_mind: Timer::from_seconds(MINDSET_SECONDS, TimerMode::Repeating),
            next_dart: dart_right_away(),
        }
    }
}

/// A dart timer that is due at once: a bluff starts with a dart.
fn dart_right_away() -> Timer {
    Timer::default()
}

/// Every `MINDSET_SECONDS`, each thinking cap makes up its mind again.
fn change_minds(time: Res<Time>, mut thinking_caps: Query<&mut ThinkingCap>) {
    for mut thinking_cap in &mut thinking_caps {
        let mind = &mut thinking_cap.mind;
        if mind.change_of_mind.tick(time.delta()).just_finished() {
            mind.mindset = Mindset::at_random();
            mind.next_dart = dart_right_away();
        }
    }
}

/// What darting reads about a thinking cap: where it is, and its body, thruster and color (they
/// tell how close it dares to come to spikes).
type Bluffer = (
    &'static Transform,
    &'static Body,
    &'static Thruster,
    Has<RedBall>,
    &'static mut ThinkingCap,
);

/// Bluffing thinking caps dart from one random spot near the yellow ball to the next, and stop at
/// each, as if lying in wait there. Their plan (see `tactics.rs`) leaves them alone meanwhile.
fn dart_about(
    time: Res<Time>,
    arena: Res<Arena>,
    player: Option<Single<&Transform, With<Player>>>,
    spikes: Query<(&Transform, Option<&GravityWell>), With<Spikes>>,
    mut thinking_caps: Query<Bluffer>,
) {
    // No one to bluff: `chase_player` keeps everyone where they are.
    let Some(player) = player else {
        return;
    };
    let yellow = player.translation.truncate();

    for (transform, body, thruster, is_red, mut thinking_cap) in &mut thinking_caps {
        let mind = &mut thinking_cap.mind;
        if mind.mindset != Mindset::Bluffing || !mind.next_dart.tick(time.delta()).is_finished() {
            continue;
        }
        let seconds_to_next_dart = MIN_DART_SECONDS.lerp(MAX_DART_SECONDS, fastrand::f32());
        mind.next_dart = Timer::from_seconds(seconds_to_next_dart, TimerMode::Once);

        // Bluffing is no reason to get hurt: clear of the spikes, as far as it would go anyway.
        let clear_of_spikes = |spot: Vec2| {
            spikes.iter().all(|(spikes_transform, gravity_well)| {
                let danger_distance =
                    adversary::spikes_danger_distance(gravity_well, body, thruster, is_red);
                spot.distance(spikes_transform.translation.truncate()) >= danger_distance
            })
        };
        let spot = dart_spot(yellow, body.radius, &arena, clear_of_spikes)
            .unwrap_or(transform.translation.truncate());
        thinking_cap.target = Some(spot);
        thinking_cap.waits = true;
    }
}

/// A random spot `MIN_DART_DISTANCE` to `MAX_DART_DISTANCE` from the yellow ball (at `yellow`), and
/// `DART_WALL_CLEARANCE` clear of the walls for a ball of this `radius`, that `is_clear` accepts.
/// `None` if none of `DART_TRIES` random spots is.
fn dart_spot(
    yellow: Vec2,
    radius: f32,
    arena: &Arena,
    is_clear: impl Fn(Vec2) -> bool,
) -> Option<Vec2> {
    let inside = (arena.half_size - Vec2::splat(radius + DART_WALL_CLEARANCE)).max(Vec2::ZERO);
    (0..DART_TRIES)
        .map(|_| {
            let direction = Vec2::from_angle(fastrand::f32() * TAU);
            let distance = MIN_DART_DISTANCE.lerp(MAX_DART_DISTANCE, fastrand::f32());
            (yellow + direction * distance).clamp(-inside, inside)
        })
        .find(|&spot| is_clear(spot))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mindsets_come_with_the_odds_asked_for() {
        let rolls = 20_000;
        let mut bluffs = 0;
        let mut counters = 0;
        for _ in 0..rolls {
            match Mindset::at_random() {
                Mindset::Bluffing => bluffs += 1,
                Mindset::Countering => counters += 1,
                Mindset::Planning => {}
            }
        }
        let share = |count: i32| count as f32 / rolls as f32;
        assert!((share(bluffs) - 0.05).abs() < 0.01, "bluffs {bluffs}");
        assert!((share(counters) - 0.1).abs() < 0.015, "counters {counters}");
    }

    #[test]
    fn bluffing_darts_stay_near_the_yellow_ball_clear_of_walls_and_spikes() {
        let arena = Arena {
            half_size: Vec2::new(800.0, 450.0),
        };
        let spikes = Vec2::new(0.0, 220.0);
        let clear_of_spikes = |spot: Vec2| spot.distance(spikes) >= 200.0;
        let yellow = Vec2::new(-100.0, 100.0);
        let inside = arena.half_size - Vec2::splat(12.0 + DART_WALL_CLEARANCE);

        for _ in 0..200 {
            let spot = dart_spot(yellow, 12.0, &arena, clear_of_spikes).unwrap();
            assert!(spot.abs().cmple(inside).all(), "spot {spot}");
            assert!(clear_of_spikes(spot), "spot {spot}");
            let distance = spot.distance(yellow);
            assert!(distance <= MAX_DART_DISTANCE + 0.01, "spot {spot}");
        }
        // Nowhere clear: no dart.
        assert_eq!(dart_spot(yellow, 12.0, &arena, |_| false), None);
    }
}
