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
//!    out of a gravity well's pull where it's stronger than its own thrust. Red balls also steer
//!    around the heavy balls: running into one gets them flung away and dazed.
//! 4. Before all that, spend just enough thrust to cancel the gravity wells' pull, and use what's
//!    left for the rest. So a ball in control isn't dragged off course, only slowed down near a
//!    well. A dazed ball doesn't steer at all, though: smash one into the spikes, or the well.
//!
//! Red balls are more careful than heavy ones (see `Caution`): they look further ahead and keep
//! more room from walls and traps.
//!
//! Enemies in thinking caps (see `thinking_caps.rs`) skip step 1: they plan where to head instead
//! (see `tactics.rs`), maybe to lie in wait there. They still do steps 2 to 4, and they also steer
//! around every other enemy, not just the heavy ones: a bump pops two of them apart. Except while
//! one punches (see `punch.rs`): then it's all in, and only spikes and wells still count.
//!
//! Red balls can't stand each other: when two of them collide, they pop violently apart,
//! often straight into a wall.

use bevy::prelude::*;

use crate::arena::Arena;
use crate::face::Eyes;
use crate::game::{GameState, Lives};
use crate::heavy_balls::HeavyBall;
use crate::levels::Level;
use crate::physics::{Body, BodyHit, PhysicsStep, SpeedLimit, Steering, Thruster, Velocity};
use crate::player::Player;
use crate::powerups::{DropsPowerup, PowerupKind};
use crate::punch::Punch;
use crate::random::standard_normal;
use crate::smash::Dazed;
use crate::spikes::{self, GravityWell, Spikes, closest_point_on_segment};
use crate::tactics::settle_at;
use crate::thinking_caps::ThinkingCap;

/// When two red balls collide, each is shoved away from the other at this extra speed (pixels per
/// second). 20% less than the 1500 it was: they kept knocking each other out without any help.
const POP_SPEED: f32 = 1200.0;

/// Red balls don't start exactly on their spots in the level's table, but nearby: each one is
/// moved by a random, normally distributed offset with this spread (pixels, per axis). Why: in a
/// mirrored lineup, the two front red balls reach the player at the same moment from both sides,
/// collide on its line and pop each other into the walls. With the player idle, that chain of pops
/// slammed level 2's four red balls into the walls 5 times within 3 s, the same way every round.
const START_SCATTER: f32 = 25.0;
/// Never further than this from its spot (pixels): enough to break the symmetry, and small enough
/// to keep the level's careful placement (on levels 9 and 10 red balls start just outside the wells' reach).
const MAX_START_SCATTER: f32 = 50.0;

// Smaller, lighter and slower than the player (see `player.rs`), but bouncier.
// Top speed: ACCELERATION / DRAG = 1278 pixels per second.
pub const RADIUS: f32 = 12.0;
/// What makes its hits hurt (punch is mass: a heavier ball at the same speed carries more momentum
/// into a hit). Raised at the user's request, by 20%, 20% and 10%: 0.913, 1.096, 1.315, now 1.4465.
const MASS: f32 = 1.4465;
/// Raised at the user's request, by 20%, 10% and 10%: 2200, 2640, 2904, now 3194.4. With the drag
/// left alone, the top speed rises just as much: quicker off the mark, and faster.
const ACCELERATION: f32 = 3194.4;
const DRAG: f32 = 2.5;
const BOUNCINESS: f32 = 0.9;
const LIVES: u32 = 2;
/// However hard it's hit or popped, a red ball never goes faster than this (pixels per second).
/// Without it, a red ball caught between the yellow and a heavy ball bounces back and forth faster
/// and faster: every hit kicks it harder than the last. Only a smash from a powered-up yellow ball
/// raises it, for one flight (see `smash.rs`).
pub const SPEED_LIMIT: f32 = 2500.0;
/// Chance (0 to 1) that a knocked-out red ball drops a powerup.
const POWERUP_CHANCE: f32 = 0.405;

const BALL_COLOR: Color = Color::srgb(0.85, 0.12, 0.10);

/// When on the wrong side of the player, aim for a spot this far (in pixels) on the middle side of it.
pub const LINE_UP_DISTANCE: f32 = 120.0;

/// How carefully an adversary keeps clear of walls, spikes and gravity wells.
struct Caution {
    /// How far ahead (in seconds) to predict its own path when watching out for danger.
    look_ahead_seconds: f32,
    /// Try to keep at least this many pixels between itself and the walls.
    wall_margin: f32,
    /// Try to keep at least this many pixels outside the reach of any spikes (and outside a
    /// gravity well's point of no return).
    spike_margin: f32,
    /// How hard it swerves from spikes, compared to wanting its target. Above 1, so that close to
    /// spikes, staying alive beats chasing the player.
    spike_avoidance: f32,
    /// Near a gravity well, keep out of where the pull would take more than this share of its
    /// thrust. Not 1 (where the pull beats its thrust outright): the rest is headroom to recover
    /// from a shove toward the well. With 1, heavy balls bumping into each other kept knocking one
    /// another in.
    well_thrust_share: f32,
}

/// The heavy balls: slow, so they rarely get into trouble under their own power.
const HEAVY_BALL_CAUTION: Caution = Caution {
    look_ahead_seconds: 0.35,
    wall_margin: 60.0,
    spike_margin: 70.0,
    spike_avoidance: 1.5,
    well_thrust_share: 0.5,
};

/// Red balls keep more room from walls and traps (asked for by the user): they're light and quick,
/// and pops and flings send them flying, so they need to start braking sooner. Their bigger thrust
/// would shrink the well's keep-out zone (it's measured in thrust), and the smaller share puts it
/// back to about where it was (~220 px around an intense well).
const RED_BALL_CAUTION: Caution = Caution {
    look_ahead_seconds: 0.4,
    wall_margin: 75.0,
    spike_margin: 90.0,
    spike_avoidance: 1.8,
    well_thrust_share: 0.4,
};

/// Red balls keep at least this many pixels between themselves and a heavy ball (green or
/// turquoise): running into one gets a red ball flung away and dazed (see `heavy_balls.rs`),
/// often into a wall.
const HEAVY_BALL_MARGIN: f32 = 80.0;
/// How hard a red ball swerves from a heavy ball, compared to wanting its target. Above 1, but
/// below the spikes' (a bump costs a fling, not a life).
const HEAVY_BALL_AVOIDANCE: f32 = 1.2;
/// Thinking caps also keep this many pixels between themselves and any other enemy: two red balls
/// that bump pop apart, and so do two heavy balls, and a heavy ball flings a red one away.
const COLLEAGUE_MARGIN: f32 = 40.0;
/// How hard they swerve from one. Below 1: a bump is no disaster, so the target matters more.
const COLLEAGUE_AVOIDANCE: f32 = 0.8;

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

/// The level's red balls, where it wants them (see `levels.rs`). More may materialize later (see
/// `reinforcements.rs`).
pub fn spawn_adversaries(
    level: Res<Level>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    for &spot in level.setup().red_balls {
        commands.spawn((
            red_ball(near(spot)),
            red_ball_look(&mut meshes, &mut materials),
        ));
    }
}

/// A random start position close to `spot` (see `START_SCATTER`).
fn near(spot: Vec2) -> Vec2 {
    let offset = Vec2::new(standard_normal(), standard_normal()) * START_SCATTER;
    spot + offset.clamp_length_max(MAX_START_SCATTER)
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
/// What `chase_player` reads about an adversary (whether it's red, its thinking cap if it wears
/// one, and its punch if it's throwing one), and the steering it sets.
type ChasingAdversary = (
    Entity,
    &'static Transform,
    &'static Velocity,
    &'static Body,
    &'static Thruster,
    Has<RedBall>,
    Option<&'static ThinkingCap>,
    Option<&'static Punch>,
    &'static mut Steering,
);
/// Every enemy, as something to steer around: where it is, how it moves, how big it is, and
/// whether it's heavy.
type Colleague = (
    Entity,
    &'static Transform,
    &'static Velocity,
    &'static Body,
    Has<HeavyBall>,
);

pub fn chase_player(
    arena: Res<Arena>,
    player: Option<Single<&Transform, With<Player>>>,
    spikes: Query<(&Transform, Option<&GravityWell>), With<Spikes>>,
    colleagues: Query<Colleague, With<Adversary>>,
    mut adversaries: Query<ChasingAdversary, SteerableAdversary>,
) {
    for (entity, transform, velocity, body, thruster, is_red, thinking_cap, punch, mut steering) in
        &mut adversaries
    {
        let caution = caution_for(is_red);
        let position = transform.translation.truncate();
        let velocity = velocity.0;
        let punching = punch.is_some_and(Punch::is_thrusting);

        // With no player left, just stay put (and away from walls). A thinking cap heads where its
        // plan says; without a plan, it charges like the others.
        let planned_target = thinking_cap.and_then(|thinking_cap| thinking_cap.target);
        let target = match (&player, planned_target) {
            (None, _) => position,
            (Some(_), Some(planned_target)) => planned_target,
            (Some(player), None) => attack_point(position, player.translation.truncate()),
        };
        let lies_in_wait =
            player.is_some() && thinking_cap.is_some_and(|thinking_cap| thinking_cap.waits);
        let toward_target = if lies_in_wait {
            settle_at(
                position,
                velocity,
                target,
                thruster.max_acceleration,
                body.drag,
            )
        } else {
            (target - position).normalize_or_zero()
        };

        let swerve = |obstacle: Obstacle| {
            swerve_around(
                position,
                velocity,
                toward_target,
                &obstacle,
                caution.look_ahead_seconds,
            )
        };
        // A punch is all in: no braking for walls, and no swerving round other enemies.
        let away_from_walls = if punching {
            Vec2::ZERO
        } else {
            avoid_walls(position, velocity, body.radius, &arena, caution)
        };
        let around_spikes: Vec2 = spikes
            .iter()
            .map(|(spikes_transform, gravity_well)| {
                let spikes_position = spikes_transform.translation.truncate();
                swerve(Obstacle::spikes(
                    spikes_position,
                    gravity_well,
                    body,
                    thruster,
                    caution,
                ))
            })
            .sum();
        // Every red ball dodges the heavy ones. Thinking caps dodge everyone; regular heavy balls
        // just jostle.
        let around_colleagues: Vec2 = colleagues
            .iter()
            .filter(|&(other, ..)| other != entity)
            .filter_map(
                |(_, other_transform, other_velocity, other_body, other_is_heavy)| {
                    let would_fling_it = is_red && other_is_heavy;
                    let dodges_it = would_fling_it || thinking_cap.is_some();
                    (dodges_it && !punching).then(|| {
                        swerve(Obstacle::colleague(
                            other_transform.translation.truncate(),
                            other_velocity.0,
                            other_body.radius + body.radius,
                            would_fling_it,
                        ))
                    })
                },
            )
            .sum();

        let wanted = (toward_target + away_from_walls + around_spikes + around_colleagues)
            .clamp_length_max(1.0);

        // Holding against the wells comes first: whatever thrust that takes is spoken for, and
        // the rest goes where the ball wants to go.
        let wells = spikes.iter().filter_map(|(well_transform, well)| {
            Some((well_transform.translation.truncate(), well?))
        });
        let hold = hold_against_wells(position, thruster, wells);
        let thrust_left = 1.0 - hold.length();

        steering.0 = hold + wanted * thrust_left;
    }
}

/// How careful a ball is: red balls more than heavy ones.
fn caution_for(is_red: bool) -> &'static Caution {
    if is_red {
        &RED_BALL_CAUTION
    } else {
        &HEAVY_BALL_CAUTION
    }
}

/// Where a regular enemy aims. A hit from the middle side of the player pushes the player toward
/// a wall, so when we're on that side, charge straight at the player.
/// Otherwise, first head for a spot on the middle side of the player.
pub fn attack_point(own_position: Vec2, player_position: Vec2) -> Vec2 {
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
fn avoid_walls(
    position: Vec2,
    velocity: Vec2,
    radius: f32,
    arena: &Arena,
    caution: &Caution,
) -> Vec2 {
    let predicted_position = position + velocity * caution.look_ahead_seconds;
    let safe_limit = (arena.half_size - Vec2::splat(radius + caution.wall_margin)).max(Vec2::ZERO);
    let past_safe_area = predicted_position - predicted_position.clamp(-safe_limit, safe_limit);

    -past_safe_area / caution.wall_margin
}

/// Just enough thrust to cancel the pull of every gravity well (given as position and well), as
/// steering: at most full thrust.
fn hold_against_wells<'a>(
    position: Vec2,
    thruster: &Thruster,
    wells: impl Iterator<Item = (Vec2, &'a GravityWell)>,
) -> Vec2 {
    wells
        .map(|(well_position, well)| {
            let away_from_well = position - well_position;
            let pull = well.pull_at(away_from_well.length());
            // The share of its full thrust that exactly cancels the pull.
            away_from_well.normalize_or_zero() * pull / thruster.max_acceleration
        })
        .sum::<Vec2>()
        .clamp_length_max(1.0)
}

/// How close (center to center) a ball with this body and thruster lets itself come to spikes
/// (maybe a gravity well) before it swerves (see `Obstacle::spikes`). Thinking caps plan their
/// moves outside it (see `tactics.rs`).
pub fn spikes_danger_distance(
    gravity_well: Option<&GravityWell>,
    body: &Body,
    thruster: &Thruster,
    is_red: bool,
) -> f32 {
    let spikes = Obstacle::spikes(
        Vec2::ZERO,
        gravity_well,
        body,
        thruster,
        caution_for(is_red),
    );
    spikes.keep_out_distance + spikes.margin
}

/// Something to steer around: spikes, or another enemy.
struct Obstacle {
    position: Vec2,
    /// Zero for spikes. What counts is how the ball moves relative to it: another ball moving out
    /// of the way is no danger, and one coming at it is.
    velocity: Vec2,
    /// Closer than this, center to center, is a disaster: touching it, or for a gravity well,
    /// too deep in its pull.
    keep_out_distance: f32,
    /// How much room to keep beyond that, in pixels.
    margin: f32,
    /// How hard to swerve, compared to wanting the target.
    avoidance: f32,
}

impl Obstacle {
    /// Spikes at `position` (maybe a gravity well), for a ball with this body, thruster and caution.
    fn spikes(
        position: Vec2,
        gravity_well: Option<&GravityWell>,
        body: &Body,
        thruster: &Thruster,
        caution: &Caution,
    ) -> Self {
        // Stay clear of the spikes' reach, and of a well's pull where it gets strong enough that
        // a shove could send the ball past the point of no return.
        let touching_distance = spikes::KILL_REACH + body.radius;
        let keep_out_distance = match gravity_well {
            Some(well) => {
                let thrust_to_spare = thruster.max_acceleration * caution.well_thrust_share;
                touching_distance.max(well.point_of_no_return(thrust_to_spare))
            }
            None => touching_distance,
        };

        Obstacle {
            position,
            velocity: Vec2::ZERO,
            keep_out_distance,
            margin: caution.spike_margin,
            avoidance: caution.spike_avoidance,
        }
    }

    /// Another enemy: keep out of `touching_distance` (both radii). A heavy ball that would fling
    /// this (red) one away gets a wide berth; any other a narrower one.
    fn colleague(
        position: Vec2,
        velocity: Vec2,
        touching_distance: f32,
        would_fling_it: bool,
    ) -> Self {
        let (margin, avoidance) = if would_fling_it {
            (HEAVY_BALL_MARGIN, HEAVY_BALL_AVOIDANCE)
        } else {
            (COLLEAGUE_MARGIN, COLLEAGUE_AVOIDANCE)
        };
        Obstacle {
            position,
            velocity,
            keep_out_distance: touching_distance,
            margin,
            avoidance,
        }
    }
}

/// A swerve away from and around an obstacle the ball is heading into. Zero when its path stays clear.
///
/// It checks the whole stretch of path it will cover (relative to the obstacle) in the next
/// `look_ahead_seconds`, not just where it ends up: a fast ball's predicted position may already be
/// past the obstacle. Inside the danger zone it's pushed straight away, and also sideways, around
/// the obstacle toward the side its target is on. Without the sideways part, a ball whose target is
/// right behind the obstacle would stop in front of it, pulled forward and pushed back equally hard.
fn swerve_around(
    position: Vec2,
    velocity: Vec2,
    toward_target: Vec2,
    obstacle: &Obstacle,
    look_ahead_seconds: f32,
) -> Vec2 {
    let relative_velocity = velocity - obstacle.velocity;
    let predicted_position = position + relative_velocity * look_ahead_seconds;
    let closest_on_path = closest_point_on_segment(position, predicted_position, obstacle.position);
    let offset = closest_on_path - obstacle.position;

    let danger_distance = obstacle.keep_out_distance + obstacle.margin;
    let distance = offset.length();
    if distance >= danger_distance {
        return Vec2::ZERO;
    }

    // From 0 at the edge of the danger zone to 1 at the keep-out distance (more if already inside).
    let danger = (danger_distance - distance) / obstacle.margin;

    // If the path runs right through the middle of the obstacle, back away the way it came from.
    let away = offset
        .try_normalize()
        .unwrap_or_else(|| (position - obstacle.position).normalize_or(Vec2::Y));
    // Of the two ways around, the one on the target's side.
    let around = if away.perp().dot(toward_target) >= 0.0 {
        away.perp()
    } else {
        -away.perp()
    };

    (away + around) * danger * obstacle.avoidance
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
    const LOOK_AHEAD: f32 = RED_BALL_CAUTION.look_ahead_seconds;

    fn red_ball_body() -> Body {
        Body {
            radius: RADIUS,
            mass: MASS,
            drag: DRAG,
            bounciness: BOUNCINESS,
        }
    }

    /// Plain spikes (not a gravity well) at `SPIKES_AT`, as a red ball sees them.
    fn spikes_seen_by_a_red_ball() -> Obstacle {
        let thruster = Thruster {
            max_acceleration: ACCELERATION,
        };
        Obstacle::spikes(
            SPIKES_AT,
            None,
            &red_ball_body(),
            &thruster,
            &RED_BALL_CAUTION,
        )
    }

    #[test]
    fn a_path_clear_of_spikes_needs_no_swerve() {
        // Passing 300 pixels below the spikes, heading right.
        let swerve = swerve_around(
            Vec2::new(-200.0, -300.0),
            Vec2::new(800.0, 0.0),
            Vec2::X,
            &spikes_seen_by_a_red_ball(),
            LOOK_AHEAD,
        );
        assert_eq!(swerve, Vec2::ZERO);
    }

    #[test]
    fn heading_straight_into_spikes_backs_off_and_goes_around() {
        // 150 pixels left of the spikes, rushing right at them, with the target right behind them.
        let swerve = swerve_around(
            Vec2::new(-150.0, 0.0),
            Vec2::new(800.0, 0.0),
            Vec2::X,
            &spikes_seen_by_a_red_ball(),
            LOOK_AHEAD,
        );
        // Strong enough to beat the pull toward the target, and sideways too, so it doesn't stall.
        assert!(swerve.x < -1.0, "swerve {swerve}");
        assert!(swerve.y.abs() > 1.0, "swerve {swerve}");
    }

    #[test]
    fn swerves_around_on_the_targets_side() {
        // Heading right at the spikes, slightly above their middle line, with the target up ahead.
        let swerve = swerve_around(
            Vec2::new(-100.0, 10.0),
            Vec2::new(400.0, 0.0),
            Vec2::new(1.0, 1.0).normalize(),
            &spikes_seen_by_a_red_ball(),
            LOOK_AHEAD,
        );
        assert!(swerve.y > 0.0, "swerve {swerve}");
    }

    #[test]
    fn only_a_heavy_ball_in_the_way_is_dodged() {
        let red_ball_at = Vec2::new(-200.0, 0.0);
        let heading_right = Vec2::new(800.0, 0.0);
        let green_ball_moving_at =
            |velocity| Obstacle::colleague(Vec2::ZERO, velocity, 30.0 + RADIUS, true);
        let swerve = |red_velocity, green_velocity| {
            swerve_around(
                red_ball_at,
                red_velocity,
                Vec2::X,
                &green_ball_moving_at(green_velocity),
                LOOK_AHEAD,
            )
        };

        // Rushing at a green ball that stands in the way: back off.
        assert!(swerve(heading_right, Vec2::ZERO).x < 0.0);
        // Standing still while a green ball rushes in: get out of the way just the same.
        assert!(swerve(Vec2::ZERO, -heading_right).x < 0.0);
        // Chasing a green ball that moves away just as fast: no danger.
        assert_eq!(swerve(heading_right, heading_right), Vec2::ZERO);
    }

    #[test]
    fn red_balls_brake_for_walls_sooner_than_heavy_balls() {
        let arena = Arena {
            half_size: Vec2::new(800.0, 450.0),
        };
        // Going up at a moderate speed, 150 pixels below the top wall.
        let position = Vec2::new(0.0, 300.0);
        let velocity = Vec2::new(0.0, 300.0);
        let push_back = |caution| avoid_walls(position, velocity, RADIUS, &arena, caution);

        let red = push_back(&RED_BALL_CAUTION);
        let heavy = push_back(&HEAVY_BALL_CAUTION);
        assert!(red.y < heavy.y && heavy.y < 0.0, "red {red}, heavy {heavy}");
    }
}
