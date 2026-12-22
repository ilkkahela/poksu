//! Smashing red balls: the yellow ball's big move.
//!
//! When the yellow ball runs into a red one hard enough, the red one is knocked back extra far
//! and left dazed for a moment. A dazed ball can't steer, so it can't save itself from the wall.
//! The play this invites: hit a red ball hard, then chase it down and pin it against the wall
//! before it comes to its senses. Hitting a dazed ball again keeps it dazed.
//!
//! "Hard enough" is measured in energy (see `hit_energy`), so a powered-up yellow ball smashes at a
//! lower speed. A bigger yellow ball also sends the red one flying faster: the red ball's speed
//! limit is raised for that flight, up to twice its usual one (see `knockout_speed_limit`).
//!
//! Dazed balls show it: little stars circle above their heads.
//!
//! Only red balls can be smashed. The heavy balls (green and turquoise) get jolted away by a hard
//! hit instead, and much harder by a hit while thrusting into them (not just coasting). Slow shoves
//! don't count, so they still win a head-on shoving match. Only a far more violent hit stuns them
//! (dazes them, like a smashed red ball): each heavy ball has its own `HeavyBall::stun_energy`, and
//! a powered-up yellow ball reaches it at a lower speed.

use std::f32::consts::TAU;
use std::time::Duration;

use bevy::prelude::*;

use crate::adversary::{self, RedBall};
use crate::heavy_balls::HeavyBall;
use crate::physics::{Body, BodyHit, PhysicsStep, SpeedLimit, Steering, Velocity};
use crate::player::{self, Player};

/// The hit thresholds (smashing a red ball here, stunning heavy ones: see `heavy_balls.rs`) are
/// the energy of a yellow ball this heavy at some speed. It was the yellow ball's starting mass
/// until the user made it 10% heavier, to punch harder, and later 10% lighter again (3.2076, a
/// hair under this): the thresholds stayed, so the mass counts.
pub const THRESHOLD_MASS: f32 = 3.24;

/// A hit from the yellow ball needs at least this much energy to smash a red ball: 33% more than
/// a yellow ball of `THRESHOLD_MASS` hitting at 350 px/s, which is what it used to take (the user
/// asked for it, along with heavier, quicker red balls). A fresh yellow ball (1% lighter) needs
/// about 406 px/s, one at double mass about 287.
const SMASH_ENERGY: f32 = hit_energy(THRESHOLD_MASS, 350.0) * 1.33;
/// A smashed red ball gets this fraction of the impact speed as extra speed away from the player,
/// on top of the normal bounce.
const KNOCKBACK: f32 = 0.8;
/// A smashed red ball may fly faster than its usual speed limit (see `adversary::SPEED_LIMIT`):
/// the limit grows in step with the yellow ball's mass, up to this many times the usual one.
const MAX_KNOCKOUT_SPEED_FACTOR: f32 = 2.0;

/// Hits slower than this (pixels per second) are just bumps for a heavy ball: no jolt.
const MIN_JOLT_SPEED: f32 = 350.0;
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
                end_knockout_flights,
                jolt_heavy_balls,
                stun_heavy_balls,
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

/// A ball that was just smashed or stunned: it can't steer until the timer runs out.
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
    players: Query<&Body, With<Player>>,
    mut red_balls: Query<(&mut Velocity, &mut Steering, &mut SpeedLimit), With<RedBall>>,
    mut commands: Commands,
) {
    for hit in body_hits.read() {
        // A ball still flying from an earlier hit just bounces: no extras on top (see `BodyHit`).
        if !hit.under_control {
            continue;
        }

        let Some(PlayerHit {
            player,
            other_ball: red_ball,
            away_from_player,
        }) = PlayerHit::find(hit, |ball| players.contains(ball))
        else {
            continue;
        };

        let Ok((mut velocity, mut steering, mut speed_limit)) = red_balls.get_mut(red_ball) else {
            continue;
        };

        // Too soft a hit: just a bounce.
        let player_mass = players.get(player).map_or(player::MASS, |body| body.mass);
        if hit_energy(player_mass, hit.impact_speed) < SMASH_ENERGY {
            continue;
        }

        velocity.0 += away_from_player * KNOCKBACK * hit.impact_speed;
        speed_limit.0 = knockout_speed_limit(player_mass);

        // Stop pushing right away; `chase_player` leaves dazed balls alone until they recover.
        steering.0 = Vec2::ZERO;

        // `try_insert`: the ball may be knocked out by a wall in this same frame.
        commands.entity(red_ball).try_insert(Dazed::default());
    }
}

/// How fast a red ball smashed by a yellow ball of this mass may fly: its usual speed limit for a
/// yellow ball at its starting mass, growing in step with the yellow ball's mass, up to
/// `MAX_KNOCKOUT_SPEED_FACTOR` times that (asked for by the user: a big yellow ball sends red ones
/// flying far faster than anything else can). Without the raise, nearly every full-speed smash
/// ends up at the usual limit, however big the yellow ball.
fn knockout_speed_limit(player_mass: f32) -> f32 {
    let growth = (player_mass / player::MASS).clamp(1.0, MAX_KNOCKOUT_SPEED_FACTOR);
    adversary::SPEED_LIMIT * growth
}

/// A smashed red ball's raised speed limit (or one spewed out by spikes, see `spikes.rs`) lasts only
/// for that one flight: once it
/// has slowed down to its usual limit, that one applies again.
fn end_knockout_flights(mut red_balls: Query<(&Velocity, &mut SpeedLimit), With<RedBall>>) {
    for (velocity, mut speed_limit) in &mut red_balls {
        // Only write when it changes, so other balls aren't marked as changed.
        if speed_limit.0 > adversary::SPEED_LIMIT && velocity.length() <= adversary::SPEED_LIMIT {
            speed_limit.0 = adversary::SPEED_LIMIT;
        }
    }
}

fn jolt_heavy_balls(
    mut body_hits: MessageReader<BodyHit>,
    players: Query<&Steering, With<Player>>,
    mut heavy_balls: Query<(&mut Velocity, &HeavyBall)>,
) {
    for hit in body_hits.read() {
        // Too slow, or a ball still flying from an earlier hit: just a bounce (see `BodyHit`).
        if hit.impact_speed < MIN_JOLT_SPEED || !hit.under_control {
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

/// A hit from the yellow ball hard enough stuns a heavy ball: it gets dazed, like a smashed red one.
fn stun_heavy_balls(
    mut body_hits: MessageReader<BodyHit>,
    players: Query<&Body, With<Player>>,
    mut heavy_balls: Query<(&HeavyBall, &mut Steering)>,
    mut commands: Commands,
) {
    for hit in body_hits.read() {
        // A ball still flying from an earlier hit just bounces: no extras on top (see `BodyHit`).
        if !hit.under_control {
            continue;
        }

        let Some(PlayerHit {
            player,
            other_ball: heavy_ball,
            ..
        }) = PlayerHit::find(hit, |ball| players.contains(ball))
        else {
            continue;
        };

        let Ok((heavy, mut steering)) = heavy_balls.get_mut(heavy_ball) else {
            continue;
        };

        let player_mass = players.get(player).map_or(0.0, |body| body.mass);
        if hit_energy(player_mass, hit.impact_speed) < heavy.stun_energy {
            continue;
        }

        // Stop pushing right away; `chase_player` leaves dazed balls alone until they recover.
        steering.0 = Vec2::ZERO;

        // `try_insert`: the ball may be knocked out by a wall in this same frame.
        commands.entity(heavy_ball).try_insert(Dazed::default());
    }
}

/// How hard the yellow ball hits: its kinetic energy at the impact speed, ½ × mass × speed².
/// Measured this way, a heavier (powered-up) yellow ball needs less speed for the same hit.
pub const fn hit_energy(player_mass: f32, impact_speed: f32) -> f32 {
    0.5 * player_mass * impact_speed * impact_speed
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smash_takes_a_third_more_energy_than_it_used_to() {
        // At its old starting mass it used to take 350 px/s; now about 350 × √1.33 ≈ 404.
        assert!(hit_energy(THRESHOLD_MASS, 400.0) < SMASH_ENERGY);
        assert!(hit_energy(THRESHOLD_MASS, 405.0) >= SMASH_ENERGY);
    }

    #[test]
    fn a_heavier_yellow_ball_smashes_at_lower_speed() {
        // A fresh one is 1% lighter than the threshold mass: about 404 × √1.01 ≈ 406 px/s.
        assert!(hit_energy(player::MASS, 405.0) < SMASH_ENERGY);
        assert!(hit_energy(player::MASS, 407.0) >= SMASH_ENERGY);
        // Twice as heavy, it smashes even at 290 px/s.
        assert!(hit_energy(player::MASS * 2.0, 285.0) < SMASH_ENERGY);
        assert!(hit_energy(player::MASS * 2.0, 290.0) >= SMASH_ENERGY);
    }

    #[test]
    fn a_bigger_yellow_ball_sends_red_ones_flying_faster_up_to_twice_the_usual_limit() {
        let times_usual =
            |mass_factor| knockout_speed_limit(player::MASS * mass_factor) / adversary::SPEED_LIMIT;
        assert!((times_usual(1.0) - 1.0).abs() < 1e-4);
        assert!((times_usual(1.5) - 1.5).abs() < 1e-4);
        assert!((times_usual(2.0) - 2.0).abs() < 1e-4);
        // No further than that, however big.
        assert!((times_usual(3.0) - 2.0).abs() < 1e-4);
    }
}
