//! Powerups: a knocked-out enemy sometimes leaves one behind.
//!
//! Enemies that carry `DropsPowerup` have a chance to drop one when they are knocked out:
//! red balls a small one, green balls a big, stronger one, and the turquoise ball (always) a huge
//! one. Enemies always die against a wall, and a powerup stuck right at the wall would be deadly to
//! fetch, so it first drifts a little way toward the middle of the arena. Then it keeps wandering
//! slowly toward the middle, bobbing gently, with its speed and heading fluctuating at random,
//! until the yellow ball touches it.
//!
//! Picking one up makes the yellow ball heavier, and bigger to match: its disc area grows in step
//! with its mass. Heavier doesn't mean slower (thrust gives acceleration, not force), but every hit
//! it lands pushes enemies harder, and it can win shoving matches it used to lose. Once it's as big
//! as it gets (see `player::max_radius`), picking one up does nothing.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use crate::arena::Arena;
use crate::game::{GameState, LifeLost};
use crate::physics::{Body, PhysicsStep};
use crate::player::{self, Player};
use crate::random::standard_normal;

/// The kinds of powerup, from weakest to strongest (so a stronger one compares greater).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PowerupKind {
    /// Dropped by red balls.
    Heavier,
    /// Dropped by green balls: stronger, bigger, and a different color.
    MuchHeavier,
    /// Always dropped by the turquoise ball: the strongest and biggest of all.
    Huge,
}

impl PowerupKind {
    /// Picking it up multiplies the yellow ball's mass by this. The extra mass is 75% of what it
    /// was (asked for by the user): it was ×1.15, ×1.375 and ×1.75, and before that ×1.2, ×1.5
    /// and ×2.
    fn mass_boost(self) -> f32 {
        match self {
            PowerupKind::Heavier => 1.1125,
            PowerupKind::MuchHeavier => 1.28125,
            PowerupKind::Huge => 1.5625,
        }
    }

    /// Size of the powerup, in pixels.
    fn radius(self) -> f32 {
        match self {
            PowerupKind::Heavier => 10.0,
            PowerupKind::MuchHeavier => 14.0,
            PowerupKind::Huge => 20.0,
        }
    }

    fn color(self) -> Color {
        match self {
            PowerupKind::Heavier => Color::srgb(0.3, 0.75, 1.0),
            PowerupKind::MuchHeavier => Color::srgb(0.8, 0.4, 1.0),
            PowerupKind::Huge => Color::srgb(1.0, 0.3, 0.6),
        }
    }
}

/// Add this to an enemy, and it may drop a powerup when it is knocked out.
#[derive(Component, Clone, Copy, Debug)]
pub struct DropsPowerup {
    /// Chance (0 to 1) that it drops one.
    pub chance: f32,
    pub kind: PowerupKind,
}

/// A new powerup is pushed off the wall toward the middle at this speed (pixels per second).
/// It quickly slows to its wandering speed (see `EASE_RATE`), about 120 pixels in.
const DRIFT_SPEED: f32 = 300.0;
/// Afterward it wanders toward the middle of the arena at about this speed (pixels per second),
const GRAVITATE_SPEED: f32 = 40.0;
/// slowing down within about this many pixels of the middle, so it settles there instead of
/// overshooting back and forth.
const SETTLE_DISTANCE: f32 = 100.0;
/// Every `WANDER_INTERVAL` seconds it picks a new random wandering velocity: its speed is
/// `GRAVITATE_SPEED` × a factor drawn from a normal distribution around 1 with this standard
/// deviation (never below 0),
const SPEED_SPREAD: f32 = 0.5;
/// and its heading is the direction to the middle, turned by a normally distributed angle with
/// this standard deviation (radians, about 34°).
const HEADING_SPREAD: f32 = 0.6;
const WANDER_INTERVAL: f32 = 0.5;
/// The powerup's velocity eases toward the wandering velocity at this rate (per second), so the
/// random changes blend smoothly. It also slows the first push off the wall.
const EASE_RATE: f32 = 2.5;
/// How far up and down it bobs, in pixels,
const BOB_HEIGHT: f32 = 4.0;
/// and how fast.
const BOBS_PER_SECOND: f32 = 0.8;

/// A ring pulses around each powerup, so it catches the eye: it grows from this distance
/// (a fraction of the powerup's radius)
const RING_START_DISTANCE: f32 = 1.2;
/// to this one, fading out as it goes,
const RING_END_DISTANCE: f32 = 2.2;
/// this many times a second.
const RING_PULSES_PER_SECOND: f32 = 1.2;

const PLUS_COLOR: Color = Color::WHITE;
/// The "+" on the powerup: each bar's length and thickness, as fractions of the powerup's radius.
const PLUS_LENGTH: f32 = 1.2;
const PLUS_THICKNESS: f32 = 0.35;
/// Powerups lie under the balls.
const POWERUP_Z: f32 = -1.0;
/// The "+" sits just above the core.
const PLUS_Z: f32 = 0.1;

pub struct PowerupsPlugin;

impl Plugin for PowerupsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, create_powerup_look)
            .add_systems(
                Update,
                (
                    drop_powerups,
                    float_powerups,
                    collect_powerups,
                    draw_powerup_rings,
                )
                    .chain()
                    .after(PhysicsStep),
            )
            .add_systems(OnExit(GameState::Won), clear_powerups)
            .add_systems(OnExit(GameState::Lost), clear_powerups);
    }
}

/// A floating powerup, waiting for the yellow ball to pick it up. Thinking caps guard it (see
/// `guards.rs`).
#[derive(Component)]
pub struct Powerup {
    pub kind: PowerupKind,
    /// Where it floats, not counting the bobbing.
    pub resting_place: Vec2,
    /// Pixels per second. Eases toward `wander_velocity`.
    velocity: Vec2,
    /// The velocity it's currently heading for: a random pick, renewed by `next_wander`.
    wander_velocity: Vec2,
    next_wander: Timer,
    /// When it dropped, in game-clock seconds. Each powerup bobs starting from its own drop.
    dropped_at_seconds: f32,
}

/// The meshes every powerup shares, made once at startup. They are sized for a powerup of
/// radius 1; each powerup scales them to its own size.
#[derive(Resource)]
struct PowerupLook {
    core_mesh: Handle<Mesh>,
    plus_bar_mesh: Handle<Mesh>,
    plus_material: Handle<ColorMaterial>,
}

fn create_powerup_look(
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    commands.insert_resource(PowerupLook {
        core_mesh: meshes.add(Circle::new(1.0).mesh().resolution(32)),
        plus_bar_mesh: meshes.add(Rectangle::new(PLUS_LENGTH, PLUS_THICKNESS)),
        plus_material: materials.add(PLUS_COLOR),
    });
}

fn drop_powerups(
    time: Res<Time>,
    mut lost_lives: MessageReader<LifeLost>,
    look: Res<PowerupLook>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    for lost in lost_lives.read() {
        let Some(drop) = lost.drops_powerup else {
            continue;
        };

        if !lost.knocked_out || fastrand::f32() >= drop.chance {
            continue;
        }

        // The arena's middle is at the origin.
        let toward_middle = (-lost.position).normalize_or_zero();
        let radius = drop.kind.radius();

        let plus_bar = |rotation: f32| {
            (
                Mesh2d(look.plus_bar_mesh.clone()),
                MeshMaterial2d(look.plus_material.clone()),
                Transform::from_xyz(0.0, 0.0, PLUS_Z)
                    .with_rotation(Quat::from_rotation_z(rotation)),
            )
        };

        commands.spawn((
            Powerup {
                kind: drop.kind,
                resting_place: lost.position,
                velocity: toward_middle * DRIFT_SPEED,
                // Picked for real when the timer first runs out.
                wander_velocity: Vec2::ZERO,
                next_wander: Timer::from_seconds(WANDER_INTERVAL, TimerMode::Repeating),
                dropped_at_seconds: time.elapsed_secs(),
            },
            Mesh2d(look.core_mesh.clone()),
            MeshMaterial2d(materials.add(drop.kind.color())),
            // Scale only x and y: scaling z would spread out the layers of the "+".
            Transform::from_translation(lost.position.extend(POWERUP_Z))
                .with_scale(Vec3::new(radius, radius, 1.0)),
            children![plus_bar(0.0), plus_bar(FRAC_PI_2)],
        ));
    }
}

fn float_powerups(time: Res<Time>, mut powerups: Query<(&mut Powerup, &mut Transform)>) {
    let dt = time.delta_secs();

    for (mut powerup, mut transform) in &mut powerups {
        if powerup.next_wander.tick(time.delta()).just_finished() {
            powerup.wander_velocity = random_wander_velocity(powerup.resting_place);
        }

        // Ease toward the wandering velocity: frame-rate independent, like drag.
        let ease = 1.0 - (-EASE_RATE * dt).exp();
        let target = powerup.wander_velocity;
        powerup.velocity = powerup.velocity.lerp(target, ease);

        let step = powerup.velocity * dt;
        powerup.resting_place += step;

        // Starts at zero, so a new powerup doesn't jump.
        let seconds_afloat = time.elapsed_secs() - powerup.dropped_at_seconds;
        let bob = (seconds_afloat * BOBS_PER_SECOND * TAU).sin() * BOB_HEIGHT;

        transform.translation = (powerup.resting_place + Vec2::Y * bob).extend(POWERUP_Z);
    }
}

/// A randomly fluctuating velocity that, on average, heads for the middle of the arena (the origin)
/// at `GRAVITATE_SPEED`, slower close to the middle.
fn random_wander_velocity(position: Vec2) -> Vec2 {
    let to_middle = -position;
    let distance = to_middle.length();
    // Full speed far out, fading to nothing right at the middle.
    let base_speed = GRAVITATE_SPEED * (distance / SETTLE_DISTANCE).min(1.0);

    let speed = base_speed * (1.0 + standard_normal() * SPEED_SPREAD).max(0.0);
    let heading = Rot2::radians(standard_normal() * HEADING_SPREAD) * to_middle.normalize_or_zero();
    heading * speed
}

/// The player, never a powerup. Both queries below read `Transform`, and the player's is changed,
/// so Bevy needs to be told they can't overlap.
type PlayerNotPowerup = (With<Player>, Without<Powerup>);

/// The yellow ball picks up every powerup it touches, and gets heavier and bigger, up to its full size.
fn collect_powerups(
    arena: Res<Arena>,
    player: Option<Single<(&mut Transform, &mut Body), PlayerNotPowerup>>,
    powerups: Query<(Entity, &Powerup, &Transform)>,
    mut commands: Commands,
) {
    let Some(player) = player else {
        return;
    };
    let (mut player_transform, mut player_body) = player.into_inner();

    for (entity, powerup, transform) in &powerups {
        let player_position = player_transform.translation.truncate();
        let distance = player_position.distance(transform.translation.truncate());

        if distance >= player_body.radius + powerup.kind.radius() {
            continue;
        }

        // A full-grown ball still picks it up, but gains nothing.
        if !player::is_full_grown(&player_body, &arena) {
            let mass_boost = powerup.kind.mass_boost();
            let growth = grow(&mut player_body, mass_boost, player::max_radius(&arena));
            // Scaling the ball's transform scales its face along with it.
            player_transform.scale *= Vec3::new(growth, growth, 1.0);
        }

        commands.entity(entity).despawn();
    }
}

/// Makes a ball `mass_boost` times heavier, and bigger to match, but no bigger than `max_radius`:
/// the last powerup before that only gives the mass that still fits. Returns how many times bigger
/// its radius got.
fn grow(body: &mut Body, mass_boost: f32, max_radius: f32) -> f32 {
    // Same density, so disc area grows with mass, and the radius with its square root.
    let new_radius = (body.radius * mass_boost.sqrt()).min(max_radius);
    let growth = new_radius / body.radius;

    body.radius = new_radius;
    body.mass *= growth * growth;
    growth
}

fn draw_powerup_rings(
    time: Res<Time>,
    powerups: Query<(&Powerup, &Transform)>,
    mut gizmos: Gizmos,
) {
    // How far along the current pulse is, from 0 (just started) to 1 (faded out).
    let pulse = (time.elapsed_secs() * RING_PULSES_PER_SECOND).fract();
    let ring_distance = RING_START_DISTANCE.lerp(RING_END_DISTANCE, pulse);

    for (powerup, transform) in &powerups {
        gizmos.circle_2d(
            transform.translation.truncate(),
            ring_distance * powerup.kind.radius(),
            powerup.kind.color().with_alpha(1.0 - pulse),
        );
    }
}

/// Leftover powerups go away with the balls when a new round starts.
fn clear_powerups(powerups: Query<Entity, With<Powerup>>, mut commands: Commands) {
    for powerup in &powerups {
        commands.entity(powerup).despawn();
    }
}

#[cfg(test)]
impl Powerup {
    /// A powerup of this kind floating at `position`, for tests elsewhere.
    pub fn floating_at(position: Vec2, kind: PowerupKind) -> Self {
        Powerup {
            kind,
            resting_place: position,
            velocity: Vec2::ZERO,
            wander_velocity: Vec2::ZERO,
            next_wander: Timer::from_seconds(WANDER_INTERVAL, TimerMode::Repeating),
            dropped_at_seconds: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_player_grows_in_step_with_its_mass_up_to_a_quarter_of_the_arenas_height() {
        let arena = Arena {
            half_size: Vec2::new(800.0, 450.0),
        };
        let max_radius = player::max_radius(&arena);
        // 225 pixels across, in an arena 900 high.
        assert_eq!(max_radius, 112.5);

        let mut body = Body {
            radius: 50.0,
            mass: 10.0,
            drag: 0.0,
            bounciness: 0.0,
        };
        // Room to spare: four times the mass, twice the radius.
        let growth = grow(&mut body, 4.0, max_radius);
        assert!((growth - 2.0).abs() < 1e-5);
        assert!((body.mass - 40.0).abs() < 1e-3);
        assert!(!player::is_full_grown(&body, &arena));

        // Only 12.5% more radius fits: it gets just the mass that goes with that.
        let growth = grow(&mut body, 4.0, max_radius);
        assert!((growth - 1.125).abs() < 1e-5);
        assert!((body.mass - 40.0 * 1.125 * 1.125).abs() < 1e-3);
        assert!(player::is_full_grown(&body, &arena));
    }
}
