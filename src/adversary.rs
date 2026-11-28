//! The adversaries: enemy balls that try to knock the player into a wall.
//! This file has the brain they all share, and the small red balls (how many: see `levels.rs`).
//! The big green and turquoise balls are in `heavy_balls.rs`.
//!
//! Each red ball survives one wall hit, but the second one finishes it.
//!
//! How an adversary thinks, every frame:
//! 1. Get between the player and the middle of the arena, then charge.
//!    A hit from that side pushes the player toward a wall.
//! 2. Look a little into the future, and steer away from any wall it is about to hit.
//! 3. Likewise, steer away from and around any spikes on its path (see `spikes.rs`), and keep
//!    out of a gravity well's pull where it's stronger than its own thrust.
//! 4. Before all that, spend just enough thrust to cancel the gravity wells' pull, and use what's
//!    left for the rest. So a ball in control isn't dragged off course, only slowed down near a
//!    well. A dazed ball doesn't steer at all, though: smash one into the spikes, or the well.
//!
//! Red balls can't stand each other: when two of them collide, they pop violently apart,
//! often straight into a wall.

use bevy::prelude::*;

use crate::arena::Arena;
use crate::face::Eyes;
use crate::game::{GameState, Lives};
use crate::levels::Level;
use crate::physics::{Body, BodyHit, PhysicsStep, SpeedLimit, Steering, Thruster, Velocity};
use crate::player::Player;
use crate::powerups::{DropsPowerup, PowerupKind};
use crate::smash::Dazed;
use crate::spikes::{self, GravityWell, Spikes, closest_point_on_segment};

/// When two red balls collide, each is shoved away from the other at this extra speed (pixels per second).
const POP_SPEED: f32 = 1500.0;

// Smaller, lighter and slower than the player (see `player.rs`), but bouncier.
// Top speed: ACCELERATION / DRAG = 800 pixels per second.
pub const RADIUS: f32 = 12.0;
const MASS: f32 = 0.83;
const ACCELERATION: f32 = 2000.0;
const DRAG: f32 = 2.5;
const BOUNCINESS: f32 = 0.9;
const LIVES: u32 = 2;
/// However hard it's hit, smashed or popped, a red ball never goes faster than this (pixels per
/// second). Without it, a red ball caught between the yellow and a heavy ball bounces back and
/// forth faster and faster: every hit kicks it harder than the last.
const SPEED_LIMIT: f32 = 2500.0;
/// Chance (0 to 1) that a knocked-out red ball drops a powerup.
const POWERUP_CHANCE: f32 = 0.3;

/// Red balls start on the right, facing the player on the left: a level with N red balls uses
/// the first N spots. Two in front, two further back and out. None sits on the player's line
/// (y = 0), so charging straight right doesn't trap one against a heavy ball behind it.
/// More may materialize later (see `reinforcements.rs`).
const START_POSITIONS: [Vec2; 4] = [
    Vec2::new(300.0, 80.0),
    Vec2::new(300.0, -80.0),
    Vec2::new(420.0, 200.0),
    Vec2::new(420.0, -200.0),
];

const BALL_COLOR: Color = Color::srgb(0.85, 0.12, 0.10);

/// When on the wrong side of the player, aim for a spot this far (in pixels) on the middle side of it.
const LINE_UP_DISTANCE: f32 = 120.0;
/// How far ahead (in seconds) to predict its own path when watching out for walls.
const LOOK_AHEAD_SECONDS: f32 = 0.35;
/// Try to keep at least this many pixels between itself and the walls.
const WALL_SAFETY_MARGIN: f32 = 60.0;
/// Try to keep at least this many pixels outside the reach of any spikes (and outside a gravity
/// well's point of no return).
const SPIKE_SAFETY_MARGIN: f32 = 70.0;
/// Near a gravity well, keep out of where the pull would take more than this share of its thrust.
/// Not 1 (where the pull beats its thrust outright): the rest is headroom to recover from a shove
/// toward the well. With 1, heavy balls bumping into each other kept knocking one another in.
const WELL_THRUST_SHARE: f32 = 0.5;
/// How hard it swerves from spikes, compared to wanting its target. Above 1, so that close to
/// spikes, staying alive beats chasing the player.
const SPIKE_AVOIDANCE: f32 = 1.5;

pub struct AdversaryPlugin;

impl Plugin for AdversaryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Playing), spawn_adversaries)
            .add_systems(Update, chase_player.before(PhysicsStep))
            .add_systems(Update, pop_apart_when_red_balls_collide.after(PhysicsStep));
    }
}

/// Any enemy ball: it chases the player, and all of them must be knocked out to win.
#[derive(Component)]
pub struct Adversary;

/// One of the small red adversaries. Only red balls pop apart and get smashed.
#[derive(Component)]
pub struct RedBall;

fn spawn_adversaries(
    level: Res<Level>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let red_ball_count = level.setup().red_balls;

    for &start_position in START_POSITIONS.iter().take(red_ball_count) {
        commands.spawn((
            red_ball(start_position),
            red_ball_look(&mut meshes, &mut materials),
        ));
    }
}

/// What makes a red ball a red ball at `position`: everything except its looks
/// (see `red_ball_look`). The face is built when `Eyes` is added, sized from the `Body`.
pub fn red_ball(position: Vec2) -> impl Bundle {
    (
        Adversary,
        RedBall,
        Body {
            radius: RADIUS,
            mass: MASS,
            drag: DRAG,
            bounciness: BOUNCINESS,
        },
        Thruster {
            max_acceleration: ACCELERATION,
        },
        SpeedLimit(SPEED_LIMIT),
        Lives(LIVES),
        DropsPowerup {
            chance: POWERUP_CHANCE,
            kind: PowerupKind::Heavier,
        },
        Eyes::Beady,
        Transform::from_translation(position.extend(0.0)),
    )
}

/// A red circle. Each red ball gets its own material, so a hit can darken just that one.
pub fn red_ball_look(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
) -> impl Bundle {
    (
        Mesh2d(meshes.add(Circle::new(RADIUS).mesh().resolution(48))),
        MeshMaterial2d(materials.add(BALL_COLOR)),
    )
}

/// Adversaries that can steer. Dazed ones (see `smash.rs`) can't until they recover.
type SteerableAdversary = (With<Adversary>, Without<Dazed>);

fn chase_player(
    arena: Res<Arena>,
    player: Option<Single<&Transform, With<Player>>>,
    spikes: Query<(&Transform, Option<&GravityWell>), With<Spikes>>,
    mut adversaries: Query<
        (&Transform, &Velocity, &Body, &Thruster, &mut Steering),
        SteerableAdversary,
    >,
) {
    for (transform, velocity, body, thruster, mut steering) in &mut adversaries {
        let position = transform.translation.truncate();

        // With no player left, just stay put (and away from walls).
        let target = match &player {
            Some(player) => attack_point(position, player.translation.truncate()),
            None => position,
        };

        let toward_target = (target - position).normalize_or_zero();
        let away_from_walls = avoid_walls(position, velocity.0, body.radius, &arena);
        let around_spikes: Vec2 = spikes
            .iter()
            .map(|(spikes_transform, gravity_well)| {
                let spikes_position = spikes_transform.translation.truncate();
                // Stay clear of the spikes' reach, and of a well's pull where it gets strong
                // enough that a shove could send it past the point of no return.
                let touching_distance = spikes::KILL_REACH + body.radius;
                let keep_out_distance = match gravity_well {
                    Some(well) => {
                        let thrust_to_spare = thruster.max_acceleration * WELL_THRUST_SHARE;
                        touching_distance.max(well.point_of_no_return(thrust_to_spare))
                    }
                    None => touching_distance,
                };
                avoid_spikes(
                    position,
                    velocity.0,
                    toward_target,
                    spikes_position,
                    keep_out_distance,
                )
            })
            .sum();

        let wanted = (toward_target + away_from_walls + around_spikes).clamp_length_max(1.0);

        // Holding against the wells comes first: whatever thrust that takes is spoken for, and
        // the rest goes where the ball wants to go.
        let hold_against_wells: Vec2 = spikes
            .iter()
            .filter_map(|(well_transform, well)| Some((well_transform, well?)))
            .map(|(well_transform, well)| {
                let away_from_well = position - well_transform.translation.truncate();
                let pull = well.pull_at(away_from_well.length());
                // The share of its full thrust that exactly cancels the pull.
                away_from_well.normalize_or_zero() * pull / thruster.max_acceleration
            })
            .sum::<Vec2>()
            .clamp_length_max(1.0);
        let thrust_left = 1.0 - hold_against_wells.length();

        steering.0 = hold_against_wells + wanted * thrust_left;
    }
}

/// Where to aim. A hit from the middle side of the player pushes the player toward a wall,
/// so when we're on that side, charge straight at the player.
/// Otherwise, first head for a spot on the middle side of the player.
fn attack_point(own_position: Vec2, player_position: Vec2) -> Vec2 {
    // The arena's middle is at the origin, so this points from the middle, through the player, to the nearest walls.
    let toward_walls = player_position.normalize_or_zero();
    let on_middle_side = (own_position - player_position).dot(toward_walls) < 0.0;

    if on_middle_side {
        player_position
    } else {
        player_position - toward_walls * LINE_UP_DISTANCE
    }
}

/// A push away from any wall the ball is about to hit. Zero when the path ahead is safe,
/// and stronger the further the predicted path goes past the safe area.
fn avoid_walls(position: Vec2, velocity: Vec2, radius: f32, arena: &Arena) -> Vec2 {
    let predicted_position = position + velocity * LOOK_AHEAD_SECONDS;
    let safe_limit = (arena.half_size - Vec2::splat(radius + WALL_SAFETY_MARGIN)).max(Vec2::ZERO);
    let past_safe_area = predicted_position - predicted_position.clamp(-safe_limit, safe_limit);

    -past_safe_area / WALL_SAFETY_MARGIN
}

/// A swerve away from and around spikes the ball is heading into. Zero when its path stays clear.
///
/// It checks the whole stretch of path it will cover in the next `LOOK_AHEAD_SECONDS`, not just
/// where it ends up: a fast ball's predicted position may already be past the spikes. Inside the
/// danger zone it's pushed straight away, and also sideways, around the spikes toward the side its
/// target is on. Without the sideways part, a ball whose target is right behind the spikes would
/// stop in front of them, pulled forward and pushed back equally hard.
fn avoid_spikes(
    position: Vec2,
    velocity: Vec2,
    toward_target: Vec2,
    spikes_position: Vec2,
    keep_out_distance: f32,
) -> Vec2 {
    let predicted_position = position + velocity * LOOK_AHEAD_SECONDS;
    let closest_on_path = closest_point_on_segment(position, predicted_position, spikes_position);
    let offset = closest_on_path - spikes_position;

    let danger_distance = keep_out_distance + SPIKE_SAFETY_MARGIN;
    let distance = offset.length();
    if distance >= danger_distance {
        return Vec2::ZERO;
    }

    // From 0 at the edge of the danger zone to 1 at the keep-out distance (more if already inside).
    let danger = (danger_distance - distance) / SPIKE_SAFETY_MARGIN;

    // If the path runs right through the middle of the spikes, back away the way it came from.
    let away = offset
        .try_normalize()
        .unwrap_or_else(|| (position - spikes_position).normalize_or(Vec2::Y));
    // Of the two ways around, the one on the target's side.
    let around = if away.perp().dot(toward_target) >= 0.0 {
        away.perp()
    } else {
        -away.perp()
    };

    (away + around) * danger * SPIKE_AVOIDANCE
}

/// Red balls can't stand each other. After the normal bounce, two red balls that collide
/// get an extra violent shove apart.
fn pop_apart_when_red_balls_collide(
    mut body_hits: MessageReader<BodyHit>,
    mut red_balls: Query<&mut Velocity, With<RedBall>>,
) {
    for hit in body_hits.read() {
        // A ball still flying from an earlier hit just bounces: no extras on top (see `BodyHit`).
        if !hit.under_control {
            continue;
        }

        // Only collisions where both balls are red.
        let Ok([mut velocity_a, mut velocity_b]) = red_balls.get_many_mut([hit.a, hit.b]) else {
            continue;
        };

        // `normal` points from a to b, so a is shoved backward along it and b forward.
        velocity_a.0 -= hit.normal * POP_SPEED;
        velocity_b.0 += hit.normal * POP_SPEED;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPIKES_AT: Vec2 = Vec2::new(0.0, 0.0);
    /// A red ball touches spikes at this distance.
    const TOUCHING: f32 = spikes::KILL_REACH + RADIUS;

    #[test]
    fn a_path_clear_of_spikes_needs_no_swerve() {
        // Passing 300 pixels below the spikes, heading right.
        let swerve = avoid_spikes(
            Vec2::new(-200.0, -300.0),
            Vec2::new(800.0, 0.0),
            Vec2::X,
            SPIKES_AT,
            TOUCHING,
        );
        assert_eq!(swerve, Vec2::ZERO);
    }

    #[test]
    fn heading_straight_into_spikes_backs_off_and_goes_around() {
        // 150 pixels left of the spikes, rushing right at them, with the target right behind them.
        let swerve = avoid_spikes(
            Vec2::new(-150.0, 0.0),
            Vec2::new(800.0, 0.0),
            Vec2::X,
            SPIKES_AT,
            TOUCHING,
        );
        // Strong enough to beat the pull toward the target, and sideways too, so it doesn't stall.
        assert!(swerve.x < -1.0, "swerve {swerve}");
        assert!(swerve.y.abs() > 1.0, "swerve {swerve}");
    }

    #[test]
    fn swerves_around_on_the_targets_side() {
        // Heading right at the spikes, slightly above their middle line, with the target up ahead.
        let swerve = avoid_spikes(
            Vec2::new(-100.0, 10.0),
            Vec2::new(400.0, 0.0),
            Vec2::new(1.0, 1.0).normalize(),
            SPIKES_AT,
            TOUCHING,
        );
        assert!(swerve.y > 0.0, "swerve {swerve}");
    }
}
