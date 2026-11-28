//! The heavy balls: big, slow bruisers on the adversaries' side. There are two kinds (how many of
//! each a level has: see `levels.rs`):
//! - **green** balls: one behind the red balls, or two flanking them, above and below;
//! - one **turquoise** ball behind the red balls: even bigger, heavier and slower, and it always
//!   drops a huge powerup when knocked out.
//!
//! They think like the red balls (see `adversary.rs`), but play differently:
//! - They're much heavier than the yellow ball, so their hits shove the player hard, and the player
//!   bounces off them instead of knocking them away.
//! - They can't be smashed or dazed (see `smash.rs`): they're too big for that. A hard hit still
//!   jolts them, though, and much harder when the yellow ball is thrusting into them.
//! - Head-on, they win a shoving match against a fresh yellow ball. Powerups turn that around.
//! - Red balls hate them even more than each other: when one runs into a heavy ball, the red ball
//!   is flung away and dazed, and the heavy ball recoils. Lure red balls into them to throw the red
//!   balls into the walls, and to knock the heavy balls off balance.
//! - Balls that hit them hard bounce off in a slightly random direction, so a red ball caught
//!   between one and the yellow ball can't ping-pong on a straight line forever.
//! - They can't stand each other either: two heavy balls that bump pop apart, along a slightly
//!   random line. Being heavy, they're pushed much less far than popping red balls, and the
//!   turquoise ball less than a green one.

use bevy::prelude::*;

use crate::adversary::{Adversary, RedBall};
use crate::face::Eyes;
use crate::game::{GameState, Lives};
use crate::levels::Level;
use crate::physics::{Body, BodyHit, MIN_KICK_SPEED, PhysicsStep, Steering, Thruster, Velocity};
use crate::powerups::{DropsPowerup, PowerupKind};
use crate::random::standard_normal;
use crate::smash::Dazed;

/// Everything that sets one kind of heavy ball apart.
struct HeavyBallKind {
    radius: f32,
    mass: f32,
    /// Top speed is `acceleration / DRAG`.
    acceleration: f32,
    bounciness: f32,
    lives: u32,
    color: Color,
    drops_powerup: DropsPowerup,
    /// How strongly jolts and recoils move it: 1 for a green ball, less for heavier ones.
    knockback_scale: f32,
}

// Compared to the player (radius 18, mass 3.6, top speed 1400): much bigger, 4.7× as heavy, and
// much slower (top speed 850 / 2.5 = 340 pixels per second).
// Shoving match: a green ball pushes with mass × acceleration = 16.8 × 850 = 14280, a fresh player
// with only 3.6 × 3500 = 12600, so the green ball wins until the player is powered up
// (one small powerup: 15120).
const GREEN: HeavyBallKind = HeavyBallKind {
    radius: 30.0,
    mass: 16.8,
    acceleration: 850.0,
    // Soft and heavy: it thuds rather than bounces.
    bounciness: 0.5,
    lives: 2,
    color: Color::srgb(0.25, 0.7, 0.3),
    drops_powerup: DropsPowerup {
        chance: 0.4,
        kind: PowerupKind::MuchHeavier,
    },
    knockback_scale: 1.0,
};

// Even bigger, heavier and slower than a green ball: 7.8× the player's mass, top speed
// 600 / 2.5 = 240 pixels per second. Shoving force 28 × 600 = 16800: the player needs a big
// powerup (×1.5: 18900) to out-push it. It's the reward, too: it always drops a huge powerup.
const TURQUOISE: HeavyBallKind = HeavyBallKind {
    radius: 40.0,
    mass: 28.0,
    acceleration: 600.0,
    bounciness: 0.4,
    lives: 2,
    color: Color::srgb(0.2, 0.8, 0.78),
    drops_powerup: DropsPowerup {
        chance: 1.0,
        kind: PowerupKind::Huge,
    },
    knockback_scale: 0.6,
};

/// Where green balls start, by how many a level has: a single one waits behind the red balls,
/// two flank them, above and below.
fn green_start_positions(count: usize) -> &'static [Vec2] {
    const ONE_GREEN: [Vec2; 1] = [Vec2::new(600.0, 0.0)];
    const TWO_GREENS: [Vec2; 2] = [Vec2::new(600.0, 300.0), Vec2::new(600.0, -300.0)];

    match count {
        0 => &[],
        1 => &ONE_GREEN,
        _ => &TWO_GREENS,
    }
}

/// Behind the red balls (levels with a turquoise ball have two greens, so this spot is free).
const TURQUOISE_START_POSITION: Vec2 = Vec2::new(620.0, 0.0);

const DRAG: f32 = 2.5;

/// When a red ball runs into a heavy one, the red ball is flung away at this extra speed
/// (pixels per second) and dazed, so it can't save itself from the wall,
const FLING_SPEED: f32 = 1800.0;
/// and the heavy ball recoils the other way at this extra speed (times its `knockback_scale`).
const RECOIL_SPEED: f32 = 600.0;

/// When two heavy balls bump, each gets this much extra momentum (mass × pixels per second) away
/// from the other. The same push moves a lighter ball more: a green ball (mass 16.8) pops off at
/// 500 px/s and coasts about 200 px, the turquoise one (mass 28) at 300 px/s, about 120 px.
/// Red balls pop at 1500 px/s (see `adversary.rs`), so heavy balls jostle rather than fly.
const POP_IMPULSE: f32 = 8400.0;

/// Random turns, for balls bouncing off a heavy ball and for heavy balls popping apart, follow a
/// normal distribution with this standard deviation (radians, about 11°): mostly small, about
/// one in twenty past 23°, and now and then a big one.
/// Without them, a red ball caught on a straight line between the yellow ball and a heavy one
/// ping-pongs between them for seconds; with them, the red ball soon squirts out sideways.
const JITTER_SPREAD: f32 = 0.2;

pub struct HeavyBallsPlugin;

impl Plugin for HeavyBallsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Playing), spawn_heavy_balls)
            .add_systems(
                Update,
                (
                    fling_red_balls_off_heavy_ones,
                    jitter_balls_bouncing_off_heavy_ones,
                    pop_apart_when_heavy_balls_collide,
                )
                    .chain()
                    .after(PhysicsStep),
            );
    }
}

/// A green or turquoise ball.
#[derive(Component)]
pub struct HeavyBall {
    /// How strongly jolts and recoils move it: 1 for a green ball, less for heavier ones.
    pub knockback_scale: f32,
}

/// The level's green and turquoise balls.
fn spawn_heavy_balls(
    level: Res<Level>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let setup = level.setup();
    let greens = green_start_positions(setup.green_balls)
        .iter()
        .map(|&position| (&GREEN, position));
    let turquoise = setup
        .turquoise_ball
        .then_some((&TURQUOISE, TURQUOISE_START_POSITION));

    for (kind, start_position) in greens.chain(turquoise) {
        commands.spawn((
            Adversary,
            HeavyBall {
                knockback_scale: kind.knockback_scale,
            },
            Body {
                radius: kind.radius,
                mass: kind.mass,
                drag: DRAG,
                bounciness: kind.bounciness,
            },
            Thruster {
                max_acceleration: kind.acceleration,
            },
            Lives(kind.lives),
            kind.drops_powerup,
            Eyes::Beady,
            Mesh2d(meshes.add(Circle::new(kind.radius).mesh().resolution(64))),
            // Each ball gets its own material, so a hit can darken just that one.
            MeshMaterial2d(materials.add(kind.color)),
            Transform::from_translation(start_position.extend(0.0)),
        ));
    }
}

/// Red balls, never heavy ones. Both queries below change `Velocity`, so Bevy needs to be told
/// they can't overlap.
type RedNotHeavy = (With<RedBall>, Without<HeavyBall>);

/// After the normal bounce, a red ball that hits a heavy one is flung away and dazed,
/// and the heavy ball recoils.
fn fling_red_balls_off_heavy_ones(
    mut body_hits: MessageReader<BodyHit>,
    mut red_balls: Query<(&mut Velocity, &mut Steering), RedNotHeavy>,
    mut heavy_balls: Query<(&mut Velocity, &HeavyBall)>,
    mut commands: Commands,
) {
    for hit in body_hits.read() {
        // A ball still flying from an earlier hit just bounces: no extras on top (see `BodyHit`).
        if !hit.under_control {
            continue;
        }

        // A hit lists its two balls in either order, and `normal` points from `a` to `b`.
        let (red_ball, heavy_ball, heavy_to_red) =
            if red_balls.contains(hit.a) && heavy_balls.contains(hit.b) {
                (hit.a, hit.b, -hit.normal)
            } else if red_balls.contains(hit.b) && heavy_balls.contains(hit.a) {
                (hit.b, hit.a, hit.normal)
            } else {
                continue;
            };

        if let Ok((mut velocity, mut steering)) = red_balls.get_mut(red_ball) {
            velocity.0 += heavy_to_red * FLING_SPEED;
            // Stop pushing right away; `chase_player` leaves dazed balls alone until they recover.
            steering.0 = Vec2::ZERO;
            // `try_insert`: the ball may be knocked out by a wall in this same frame.
            commands.entity(red_ball).try_insert(Dazed::default());
        }

        if let Ok((mut velocity, heavy)) = heavy_balls.get_mut(heavy_ball) {
            velocity.0 -= heavy_to_red * RECOIL_SPEED * heavy.knockback_scale;
        }
    }
}

/// Turns the direction of every (non-heavy) ball that hits a heavy ball hard by a small random angle.
/// Runs after the fling, so it turns the final direction.
fn jitter_balls_bouncing_off_heavy_ones(
    mut body_hits: MessageReader<BodyHit>,
    heavy_balls: Query<(), With<HeavyBall>>,
    mut other_balls: Query<&mut Velocity, Without<HeavyBall>>,
) {
    for hit in body_hits.read() {
        // Gentle contacts, like a shoving match, stay steady.
        if hit.impact_speed < MIN_KICK_SPEED {
            continue;
        }

        let other_ball = if heavy_balls.contains(hit.a) {
            hit.b
        } else if heavy_balls.contains(hit.b) {
            hit.a
        } else {
            continue;
        };

        let Ok(mut velocity) = other_balls.get_mut(other_ball) else {
            continue;
        };

        velocity.0 = random_turn() * velocity.0;
    }
}

/// Two heavy balls that bump push each other apart, along a slightly random line.
fn pop_apart_when_heavy_balls_collide(
    mut body_hits: MessageReader<BodyHit>,
    mut heavy_balls: Query<(&mut Velocity, &Body), With<HeavyBall>>,
) {
    for hit in body_hits.read() {
        // A ball still flying from an earlier hit just bounces: no extras on top (see `BodyHit`).
        if !hit.under_control {
            continue;
        }

        // Only collisions where both balls are heavy.
        let Ok([(mut velocity_a, body_a), (mut velocity_b, body_b)]) =
            heavy_balls.get_many_mut([hit.a, hit.b])
        else {
            continue;
        };

        // `normal` points from a to b. Turning it shoves both along the same tilted line, in
        // opposite directions, so the pop still adds no net momentum.
        let pop_direction = random_turn() * hit.normal;
        velocity_a.0 -= pop_direction * POP_IMPULSE / body_a.mass;
        velocity_b.0 += pop_direction * POP_IMPULSE / body_b.mass;
    }
}

/// A rotation by a random angle, normally distributed around zero with `JITTER_SPREAD`.
fn random_turn() -> Rot2 {
    Rot2::radians(standard_normal() * JITTER_SPREAD)
}
