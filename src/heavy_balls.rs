//! The heavy balls: big, slow bruisers on the adversaries' side. There are two kinds (how many of
//! each a level has: see `levels.rs`):
//! - **green** balls: one behind the red balls, or two flanking them, above and below. Later in a
//!   level, more may materialize as reinforcements (see `reinforcements.rs`);
//! - **turquoise** balls: one behind the red balls, two on the last level. Even bigger, heavier and
//!   slower, and each always drops a huge powerup when knocked out.
//!
//! They think like the red balls (see `adversary.rs`), but play differently:
//! - They're much heavier than the yellow ball, so their hits shove the player hard, and the player
//!   bounces off them instead of knocking them away.
//! - A hard hit jolts them away (see `smash.rs`), much harder when the yellow ball is thrusting
//!   into them. Only a far more violent hit than it takes to smash a red ball stuns them, too.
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
use crate::smash::{Dazed, THRESHOLD_MASS, hit_energy};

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
    /// A hit from the yellow ball needs at least this much energy to stun it (see `smash.rs`).
    stun_energy: f32,
}

// Compared to the player (radius 18, mass 3.2076, top speed 1663): much bigger, 5.8× as heavy, and
// much slower (top speed 1234 / 2.5 = 494 pixels per second; the acceleration was 935, then 1122,
// each raised at the user's request). Shoving match: a green ball pushes with mass × acceleration
// = 18.48 × 1234.2 ≈ 22810, a fresh player with only 3.2076 × 3620.9 ≈ 11610, so the green ball
// wins until the player has about twice its starting mass (a huge powerup and a big one,
// ×1.5625 × 1.28125: 23250; a huge one and two small ones, ×1.5625 × 1.1125²: 22460, falls just short).
const GREEN: HeavyBallKind = HeavyBallKind {
    radius: 30.0,
    mass: 18.48,
    acceleration: 1234.2,
    // Soft and heavy: it thuds rather than bounces.
    bounciness: 0.5,
    lives: 2,
    color: Color::srgb(0.25, 0.7, 0.3),
    drops_powerup: DropsPowerup {
        chance: 0.54,
        kind: PowerupKind::MuchHeavier,
    },
    knockback_scale: 1.0,
    // A yellow ball at the threshold mass has to hit it at 1200 px/s to stun it; a fresh one, a
    // hair lighter, at about 1206: a fast charge (top speed is 1663). A red ball is smashed with
    // about a ninth of the energy.
    stun_energy: hit_energy(THRESHOLD_MASS, 1200.0),
};

// Even bigger, heavier and slower than a green ball: 13× the player's mass (35% more than the
// 30.8 it had, for more punch), top speed 726 / 2.5 = 290 pixels per second (10% more than the
// 660 / 2.5 it had). Shoving force 41.58 × 726 ≈ 30190: the player needs about 2.6 times its
// starting mass to out-push it (two huge powerups and a small one, ×1.5625² × 1.1125: 31550; a
// huge one and two big ones, ×1.5625 × 1.28125²: 29790, falls just short).
// It's the reward, too: it always drops a huge powerup.
const TURQUOISE: HeavyBallKind = HeavyBallKind {
    radius: 40.0,
    mass: 41.58,
    acceleration: 726.0,
    bounciness: 0.4,
    lives: 2,
    color: Color::srgb(0.2, 0.8, 0.78),
    drops_powerup: DropsPowerup {
        chance: 1.0,
        kind: PowerupKind::Huge,
    },
    // Moved less than a green ball, in proportion to its mass: 18.48 / 41.58.
    knockback_scale: 0.44,
    // A yellow ball at the threshold mass has to hit it at 1450 px/s; a fresh one at about 1457: a
    // full-speed charge, or a fast head-on one. A powered-up yellow ball needs less speed still.
    stun_energy: hit_energy(THRESHOLD_MASS, 1450.0),
};

/// How big a green ball is, in pixels. A green reinforcement's materializing ring closes in on this.
pub const GREEN_RADIUS: f32 = GREEN.radius;

const DRAG: f32 = 2.5;

/// When a red ball runs into a heavy one, the red ball is flung away at this extra speed
/// (pixels per second) and dazed, so it can't save itself from the wall,
const FLING_SPEED: f32 = 1800.0;
/// and the heavy ball recoils the other way at this extra speed (times its `knockback_scale`).
const RECOIL_SPEED: f32 = 600.0;

/// When two heavy balls bump, each gets this much extra momentum (mass × pixels per second) away
/// from the other. The same push moves a lighter ball more: a green ball (mass 18.48) pops off at
/// 455 px/s and coasts about 180 px, a turquoise one (mass 41.58) at 200 px/s, about 80 px.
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
    /// A hit from the yellow ball needs at least this much energy to stun it (see `smash.rs`).
    pub stun_energy: f32,
}

/// The level's green and turquoise balls, where it wants them (see `levels.rs`).
pub fn spawn_heavy_balls(
    level: Res<Level>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let setup = level.setup();
    let greens = setup.green_balls.iter().map(|&position| (&GREEN, position));
    let turquoise = setup
        .turquoise_balls
        .iter()
        .map(|&position| (&TURQUOISE, position));

    for (kind, start_position) in greens.chain(turquoise) {
        commands.spawn((
            heavy_ball(kind, start_position),
            heavy_ball_look(kind, &mut meshes, &mut materials),
        ));
    }
}

/// What makes a green ball a green ball at `position`: everything except its looks
/// (see `green_ball_look`). Reinforcements turn into these (see `reinforcements.rs`).
pub fn green_ball(position: Vec2) -> impl Bundle {
    heavy_ball(&GREEN, position)
}

/// A green circle, with its own material.
pub fn green_ball_look(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
) -> impl Bundle {
    heavy_ball_look(&GREEN, meshes, materials)
}

/// A heavy ball of this `kind` at `position`, without its looks. The face is built when `Eyes`
/// is added, sized from the `Body`.
fn heavy_ball(kind: &HeavyBallKind, position: Vec2) -> impl Bundle {
    (
        Adversary,
        HeavyBall {
            knockback_scale: kind.knockback_scale,
            stun_energy: kind.stun_energy,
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
        Transform::from_translation(position.extend(0.0)),
    )
}

/// A circle in the kind's color. Each ball gets its own material, so a hit can darken just that one.
fn heavy_ball_look(
    kind: &HeavyBallKind,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
) -> impl Bundle {
    (
        Mesh2d(meshes.add(Circle::new(kind.radius).mesh().resolution(64))),
        MeshMaterial2d(materials.add(kind.color)),
    )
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
