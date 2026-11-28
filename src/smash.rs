//! Smashing red balls: the yellow ball's big move.
//!
//! When the yellow ball runs into a red one hard enough, the red one is knocked back extra far
//! and left dazed for a moment. A dazed ball can't steer, so it can't save itself from the wall.
//! The play this invites: hit a red ball hard, then chase it down and pin it against the wall
//! before it comes to its senses. Hitting a dazed ball again keeps it dazed.
//!
//! Dazed balls show it: little stars circle above their heads.
//!
//! Only red balls can be smashed. The heavy balls (green and turquoise) are too big to daze, but a
//! hard hit still jolts them away, and a hit while thrusting into them (not just coasting) jolts
//! them much harder. Slow shoves don't count, so they still win a head-on shoving match.

use std::f32::consts::TAU;
use std::time::Duration;

use bevy::prelude::*;

use crate::adversary::RedBall;
use crate::heavy_balls::HeavyBall;
use crate::physics::{Body, BodyHit, PhysicsStep, Steering, Velocity};
use crate::player::Player;

/// Hits slower than this (pixels per second) are just bumps: no knockback, no daze, no jolt.
pub const MIN_SMASH_SPEED: f32 = 350.0;
/// A smashed red ball gets this fraction of the impact speed as extra speed away from the player,
/// on top of the normal bounce.
const KNOCKBACK: f32 = 0.8;
/// How long a smashed red ball can't steer.
const DAZE_TIME: Duration = Duration::from_millis(1200);

/// A hard hit gives a green ball this fraction of the impact speed as extra speed away from
/// the player, on top of the normal bounce,
const HEAVY_JOLT: f32 = 0.3;
/// plus up to this much more when the player is thrusting into it: all of it at full thrust
/// straight at the ball, none when coasting. Heavier balls than green get less of both
/// (`HeavyBall::knockback_scale`).
const HEAVY_JOLT_WHEN_THRUSTING: f32 = 0.7;

const STAR_COUNT: usize = 3;
const STAR_COLOR: Color = Color::srgb(1.0, 0.95, 0.5);
/// Size of each star, as a fraction of the ball's radius.
const STAR_SIZE: f32 = 0.15;
/// The stars circle on a flat ellipse this high above the ball's center (fractions of its radius),
const STAR_ORBIT_HEIGHT: f32 = 1.35;
/// this wide,
const STAR_ORBIT_WIDTH: f32 = 0.9;
/// and this tall: flat, as if seen from the side.
const STAR_ORBIT_DEPTH: f32 = 0.3;
const STAR_TURNS_PER_SECOND: f32 = 1.5;
/// Line thickness of the star outlines, in pixels. Gizmos default to a hairline.
const STAR_LINE_WIDTH: f32 = 3.0;

pub struct SmashPlugin;

impl Plugin for SmashPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, set_star_line_width).add_systems(
            Update,
            (
                smash_red_balls,
                jolt_heavy_balls,
                wear_off_daze,
                draw_dizzy_stars,
            )
                .after(PhysicsStep),
        );
    }
}

fn set_star_line_width(mut gizmo_settings: ResMut<GizmoConfigStore>) {
    let (config, _) = gizmo_settings.config_mut::<DefaultGizmoConfigGroup>();
    config.line.width = STAR_LINE_WIDTH;
}

/// A red ball that was just smashed: it can't steer until the timer runs out.
#[derive(Component)]
pub struct Dazed(Timer);

/// A fresh daze, lasting `DAZE_TIME`.
impl Default for Dazed {
    fn default() -> Self {
        Self(Timer::new(DAZE_TIME, TimerMode::Once))
    }
}

fn smash_red_balls(
    mut body_hits: MessageReader<BodyHit>,
    players: Query<(), With<Player>>,
    mut red_balls: Query<(&mut Velocity, &mut Steering), With<RedBall>>,
    mut commands: Commands,
) {
    for hit in body_hits.read() {
        // Too slow, or a ball still flying from an earlier hit: just a bounce (see `BodyHit`).
        if hit.impact_speed < MIN_SMASH_SPEED || !hit.under_control {
            continue;
        }

        let Some(PlayerHit {
            other_ball: red_ball,
            away_from_player,
            ..
        }) = PlayerHit::find(hit, |ball| players.contains(ball))
        else {
            continue;
        };

        let Ok((mut velocity, mut steering)) = red_balls.get_mut(red_ball) else {
            continue;
        };

        velocity.0 += away_from_player * KNOCKBACK * hit.impact_speed;

        // Stop pushing right away; `chase_player` leaves dazed balls alone until they recover.
        steering.0 = Vec2::ZERO;

        // `try_insert`: the ball may be knocked out by a wall in this same frame.
        commands.entity(red_ball).try_insert(Dazed::default());
    }
}

fn jolt_heavy_balls(
    mut body_hits: MessageReader<BodyHit>,
    players: Query<&Steering, With<Player>>,
    mut heavy_balls: Query<(&mut Velocity, &HeavyBall)>,
) {
    for hit in body_hits.read() {
        // Too slow, or a ball still flying from an earlier hit: just a bounce (see `BodyHit`).
        if hit.impact_speed < MIN_SMASH_SPEED || !hit.under_control {
            continue;
        }

        let Some(PlayerHit {
            player,
            other_ball: heavy_ball,
            away_from_player,
        }) = PlayerHit::find(hit, |ball| players.contains(ball))
        else {
            continue;
        };

        let Ok((mut velocity, heavy)) = heavy_balls.get_mut(heavy_ball) else {
            continue;
        };

        // 1 at full thrust straight into the heavy ball; 0 when coasting or steering away.
        let thrust_into_it = players
            .get(player)
            .map_or(0.0, |steering| steering.dot(away_from_player).max(0.0));
        let jolt =
            (HEAVY_JOLT + HEAVY_JOLT_WHEN_THRUSTING * thrust_into_it) * heavy.knockback_scale;

        velocity.0 += away_from_player * jolt * hit.impact_speed;
    }
}

/// A `BodyHit` between the player and some other ball.
struct PlayerHit {
    player: Entity,
    other_ball: Entity,
    /// Points from the player toward the other ball.
    away_from_player: Vec2,
}

impl PlayerHit {
    /// A hit lists its two balls in either order, and `normal` points from `a` to `b`.
    /// Sort out which one is the player. `None` if neither is.
    fn find(hit: &BodyHit, is_player: impl Fn(Entity) -> bool) -> Option<Self> {
        if is_player(hit.a) {
            Some(Self {
                player: hit.a,
                other_ball: hit.b,
                away_from_player: hit.normal,
            })
        } else if is_player(hit.b) {
            Some(Self {
                player: hit.b,
                other_ball: hit.a,
                away_from_player: -hit.normal,
            })
        } else {
            None
        }
    }
}

fn wear_off_daze(
    time: Res<Time>,
    mut dazed_balls: Query<(Entity, &mut Dazed)>,
    mut commands: Commands,
) {
    for (ball, mut dazed) in &mut dazed_balls {
        if dazed.0.tick(time.delta()).is_finished() {
            commands.entity(ball).remove::<Dazed>();
        }
    }
}

fn draw_dizzy_stars(
    time: Res<Time>,
    dazed_balls: Query<(&Transform, &Body, &InheritedVisibility), With<Dazed>>,
    mut gizmos: Gizmos,
) {
    let orbit_angle = time.elapsed_secs() * STAR_TURNS_PER_SECOND * TAU;

    for (transform, body, visibility) in &dazed_balls {
        // Hidden balls (blinking after a hit) hide their stars too.
        if !visibility.get() {
            continue;
        }

        let orbit_center =
            transform.translation.truncate() + Vec2::Y * STAR_ORBIT_HEIGHT * body.radius;

        for star in 0..STAR_COUNT {
            let angle = orbit_angle + star as f32 * TAU / STAR_COUNT as f32;
            let on_orbit = Vec2::new(
                angle.cos() * STAR_ORBIT_WIDTH,
                angle.sin() * STAR_ORBIT_DEPTH,
            );

            gizmos.circle_2d(
                orbit_center + on_orbit * body.radius,
                STAR_SIZE * body.radius,
                STAR_COLOR,
            );
        }
    }
}
