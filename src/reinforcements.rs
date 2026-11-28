//! Reinforcements: when only heavy balls (green, turquoise) are left, new red balls materialize.
//!
//! The heavy balls are hard to beat with a fresh yellow ball, and powerups only come from
//! knocked-out enemies. So once the red balls are all gone and only heavy ones remain, after a short pause
//! new red balls grow into the arena: at least one, at most `CAP_AT_START_MASS` (3) for a fresh
//! yellow ball, and the cap grows in step with the yellow ball's mass (50% heavier, 50% more), so a
//! powered-up player faces bigger waves. Each one grows in under a ring that closes in on it.
//! They fight like any red ball, and like any red ball they may drop a powerup: a chance to bulk up
//! before taking on the heavy balls. They count as enemies too, so to win, knock them out as well.
//! Clear them out while a heavy ball still stands, and more will come.

use bevy::prelude::*;

use crate::adversary::{self, Adversary, red_ball, red_ball_look};
use crate::arena::Arena;
use crate::game::GameState;
use crate::heavy_balls::HeavyBall;
use crate::physics::{Body, PhysicsStep};
use crate::player::{self, Player};
use crate::spikes::Spikes;

/// How long the heavy balls are left alone before red balls start to materialize, in seconds.
const DELAY_SECONDS: f32 = 1.5;
/// How many red balls materialize at a time: at least this many,
const MIN_COUNT: usize = 1;
/// and at most this many for a yellow ball at its starting mass. The cap grows in step with
/// the yellow ball's mass: see `wave_cap`.
const CAP_AT_START_MASS: f32 = 3.0;
/// How long a red ball takes to materialize, in seconds. It can't be hit, and can't hit, until then.
const MATERIALIZE_SECONDS: f32 = 0.8;

/// New red balls appear at least this many pixels from the walls,
const WALL_CLEARANCE: f32 = 150.0;
/// and, if there's room, at least this far from the player, the heavy balls, the spikes and each other.
const BALL_CLEARANCE: f32 = 250.0;
/// How many random spots to try before settling for one that's too close.
const SPOT_TRIES: usize = 30;

/// The ring around a materializing ball starts this many times the ball's radius away,
/// and closes in on it as it grows.
const RING_START_DISTANCE: f32 = 5.0;
const RING_COLOR: Color = Color::srgb(1.0, 0.45, 0.35);

pub struct ReinforcementsPlugin;

impl Plugin for ReinforcementsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Countdown(Timer::from_seconds(
            DELAY_SECONDS,
            TimerMode::Once,
        )))
        .add_systems(
            Update,
            (
                count_down_while_only_heavy_balls_are_left,
                call_in_reinforcements.run_if(countdown_just_finished),
                materialize,
                draw_materializing_rings,
            )
                .chain()
                .after(PhysicsStep)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

/// A red ball still growing into the arena. When the timer runs out, it becomes a real red ball.
#[derive(Component)]
struct Materializing(Timer);

/// Counts down from `DELAY_SECONDS` while the only enemies left are heavy balls.
#[derive(Resource)]
struct Countdown(Timer);

/// Enemies already in the arena, and red balls on their way in.
type EnemyOrArriving = Or<(With<Adversary>, With<Materializing>)>;

fn count_down_while_only_heavy_balls_are_left(
    time: Res<Time>,
    mut countdown: ResMut<Countdown>,
    enemies: Query<Has<HeavyBall>, EnemyOrArriving>,
) {
    let only_heavy_left = !enemies.is_empty() && enemies.iter().all(|is_heavy| is_heavy);

    if only_heavy_left {
        countdown.0.tick(time.delta());
    } else {
        // Start over: the next wait for reinforcements is a full one.
        countdown.0.reset();
    }
}

fn countdown_just_finished(countdown: Res<Countdown>) -> bool {
    countdown.0.just_finished()
}

type BallOrSpikes = Or<(With<Body>, With<Spikes>)>;

/// Some red balls start to materialize, in free spots around the arena.
fn call_in_reinforcements(
    arena: Res<Arena>,
    player: Option<Single<&Body, With<Player>>>,
    balls_and_spikes: Query<&Transform, BallOrSpikes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    // Spots to keep clear of: every ball already in the arena, the spikes, and each new red ball
    // as it's placed.
    let mut taken: Vec<Vec2> = balls_and_spikes
        .iter()
        .map(|transform| transform.translation.truncate())
        .collect();

    let player_mass = player.map_or(player::MASS, |body| body.mass);

    for _ in 0..fastrand::usize(MIN_COUNT..=wave_cap(player_mass)) {
        let spot = pick_free_spot(&arena, &taken);
        taken.push(spot);

        commands.spawn((
            Materializing(Timer::from_seconds(MATERIALIZE_SECONDS, TimerMode::Once)),
            red_ball_look(&mut meshes, &mut materials),
            // Starts at zero size and grows.
            Transform::from_translation(spot.extend(0.0)).with_scale(Vec3::new(0.0, 0.0, 1.0)),
            // If the round ends first, it never arrives.
            DespawnOnExit(GameState::Playing),
        ));
    }
}

/// The most red balls one wave can bring: `CAP_AT_START_MASS` for a fresh yellow ball, growing in
/// proportion to its mass, rounded to the nearest whole ball. Never below `MIN_COUNT`.
fn wave_cap(player_mass: f32) -> usize {
    let cap = CAP_AT_START_MASS * player_mass / player::MASS;
    (cap.round() as usize).max(MIN_COUNT)
}

/// A random spot well inside the arena, away from all `taken` spots if one can be found.
fn pick_free_spot(arena: &Arena, taken: &[Vec2]) -> Vec2 {
    let limit = (arena.half_size - Vec2::splat(WALL_CLEARANCE)).max(Vec2::ZERO);
    let random_spot = || {
        Vec2::new(
            (-limit.x).lerp(limit.x, fastrand::f32()),
            (-limit.y).lerp(limit.y, fastrand::f32()),
        )
    };
    let is_free = |spot: &Vec2| {
        taken
            .iter()
            .all(|other| other.distance(*spot) >= BALL_CLEARANCE)
    };

    (0..SPOT_TRIES)
        .map(|_| random_spot())
        .find(is_free)
        .unwrap_or_else(random_spot)
}

fn materialize(
    time: Res<Time>,
    mut balls: Query<(Entity, &mut Materializing, &mut Transform)>,
    mut commands: Commands,
) {
    for (entity, mut materializing, mut transform) in &mut balls {
        if materializing.0.tick(time.delta()).is_finished() {
            // Now it's a real red ball, at full size. It stays when the round ends, like the others.
            commands
                .entity(entity)
                .remove::<(Materializing, DespawnOnExit<GameState>)>()
                .insert(red_ball(transform.translation.truncate()));
            continue;
        }

        // Ease out: grows fast at first, then settles gently into full size.
        let progress = materializing.0.fraction();
        let size = 1.0 - (1.0 - progress).powi(3);
        transform.scale = Vec3::new(size, size, 1.0);
    }
}

fn draw_materializing_rings(balls: Query<(&Materializing, &Transform)>, mut gizmos: Gizmos) {
    for (materializing, transform) in &balls {
        let progress = materializing.0.fraction();
        let ring_distance = RING_START_DISTANCE.lerp(1.0, progress) * adversary::RADIUS;

        gizmos.circle_2d(
            transform.translation.truncate(),
            ring_distance,
            RING_COLOR.with_alpha(progress),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_cap_grows_in_step_with_the_players_mass() {
        assert_eq!(wave_cap(player::MASS), 3);
        // One small powerup (×1.2): 3.6 rounds to 4.
        assert_eq!(wave_cap(player::MASS * 1.2), 4);
        // One big powerup (×1.5): 4.5 rounds to 5.
        assert_eq!(wave_cap(player::MASS * 1.5), 5);
        // Twice as heavy, twice as many.
        assert_eq!(wave_cap(player::MASS * 2.0), 6);
    }
}
