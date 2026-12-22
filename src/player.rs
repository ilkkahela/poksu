//! The player's yellow ball, and how input steers it.
//! Each wall hit costs a life; how many it has left carries over between levels (see `levels.rs`).

use bevy::prelude::*;

use crate::arena::Arena;
use crate::face::Eyes;
use crate::game::{GameState, Lives};
use crate::levels::{Level, PlayerLives};
use crate::meteor_trail::MeteorTrail;
use crate::physics::{Body, PhysicsStep, Steering, Thruster};

// Tuning knobs. The physics has no top speed: a ball settles where acceleration and drag balance
// out, at ACCELERATION / DRAG pixels per second. So the player's drag is set from the top speed.
// Compared to a red ball (mass 1.4465, top speed 1278), the player is about 2.2× as heavy and 30% faster.
const RADIUS: f32 = 18.0;
/// Powerups grow the yellow ball until its diameter is this share of the arena's height (asked for
/// by the user), and no further.
const MAX_SHARE_OF_ARENA_HEIGHT: f32 = 0.25;
/// The player's mass at the start of each level: 10% less than the 3.564 it had (asked for by the
/// user), which was 10% more than 3.24. Powerups raise it (see `powerups.rs`).
pub const MASS: f32 = 3.2076;
/// 10% more than the 3291.75 it had (asked for by the user, for every ball: a 10% higher top
/// speed, reached just as quickly). Also marks the gravity well's danger zone (see `spikes.rs`).
pub const ACCELERATION: f32 = 3620.925;
/// Pixels per second: 10% more than the 1512 it had, along with the acceleration (before that,
/// 1260, raised by 20% at the user's request).
const TOP_SPEED: f32 = 1663.2;
/// About 2.18, less than any enemy's 2.5: with a higher top speed, the yellow ball takes a little
/// longer to get up to speed than they do (90% of it in about 1.06 s), and coasts further.
pub const DRAG: f32 = ACCELERATION / TOP_SPEED;
const BOUNCINESS: f32 = 0.75;

const BALL_COLOR: Color = Color::srgb(1.0, 0.84, 0.2);

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Playing), spawn_player)
            .add_systems(Update, steer_player.before(PhysicsStep));
    }
}

#[derive(Component)]
pub struct Player;

/// The biggest radius the yellow ball can grow to in this arena.
pub fn max_radius(arena: &Arena) -> f32 {
    // A share of the full height for the diameter is the same share of half the height for the radius.
    arena.half_size.y * MAX_SHARE_OF_ARENA_HEIGHT
}

/// Whether the yellow ball is as big as it gets: powerups do nothing for it any more, and no more
/// waves of reinforcements come.
pub fn is_full_grown(player_body: &Body, arena: &Arena) -> bool {
    player_body.radius >= max_radius(arena)
}

fn spawn_player(
    level: Res<Level>,
    player_lives: Res<PlayerLives>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    commands.spawn((
        Player,
        Body {
            radius: RADIUS,
            mass: MASS,
            drag: DRAG,
            bounciness: BOUNCINESS,
        },
        Thruster {
            max_acceleration: ACCELERATION,
        },
        Lives(player_lives.0),
        Eyes::Googly,
        MeteorTrail::default(),
        Mesh2d(meshes.add(Circle::new(RADIUS).mesh().resolution(64))),
        MeshMaterial2d(materials.add(BALL_COLOR)),
        Transform::from_translation(level.setup().player_start.extend(0.0)),
    ));
}

/// Turn keyboard and gamepad input into steering.
/// No input means no push, so drag slowly brings the ball to rest.
fn steer_player(
    keyboard: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut player: Single<&mut Steering, With<Player>>,
) {
    let mut direction = keyboard_direction(&keyboard);

    for gamepad in &gamepads {
        direction += gamepad.left_stick();
    }

    // Clamp instead of normalizing: a half-tilted stick should give half the push,
    // but pressing two keys diagonally should not be faster than one.
    player.0 = direction.clamp_length_max(1.0);
}

fn keyboard_direction(keyboard: &ButtonInput<KeyCode>) -> Vec2 {
    let mut direction = Vec2::ZERO;

    if keyboard.any_pressed([KeyCode::KeyW, KeyCode::ArrowUp]) {
        direction.y += 1.0;
    }
    if keyboard.any_pressed([KeyCode::KeyS, KeyCode::ArrowDown]) {
        direction.y -= 1.0;
    }
    if keyboard.any_pressed([KeyCode::KeyA, KeyCode::ArrowLeft]) {
        direction.x -= 1.0;
    }
    if keyboard.any_pressed([KeyCode::KeyD, KeyCode::ArrowRight]) {
        direction.x += 1.0;
    }

    direction
}
