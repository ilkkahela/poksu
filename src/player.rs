//! The player's yellow ball, and how input steers it.
//! Each wall hit costs a life; how many it has left carries over between levels (see `levels.rs`).

use bevy::prelude::*;

use crate::face::Eyes;
use crate::game::{GameState, Lives};
use crate::levels::{Level, PlayerLives};
use crate::meteor_trail::MeteorTrail;
use crate::physics::{Body, PhysicsStep, Steering, Thruster};

// Tuning knobs. Top speed is not set directly: it settles where
// acceleration and drag balance out, at ACCELERATION / DRAG pixels per second.
// Compared to a red ball (mass 1.315, top speed 1056), the player is about 2.5× as heavy and 19% faster.
const RADIUS: f32 = 18.0;
/// The player's mass at the start of each level. Powerups raise it (see `powerups.rs`).
pub const MASS: f32 = 3.24;
/// Also marks the gravity well's danger zone (see `spikes.rs`).
pub const ACCELERATION: f32 = 3150.0; // top speed 3150 / 2.5 = 1260 pixels per second
const DRAG: f32 = 2.5;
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
