//! Thinking caps: some enemies wear one, a little mortarboard. A red, green or turquoise ball in a
//! thinking cap:
//! - is brighter than a regular one of its kind;
//! - plans its moves instead of just charging: it cuts the yellow ball off where it's heading,
//!   meets it head-on, charges it when it zooms by, punches, lies in wait on the player's usual
//!   routes, and works together with the others (see `tactics.rs`). Now and then it's in another
//!   mood for a while: it counters the curve the yellow ball is making, or bluffs (see
//!   `mindsets.rs`);
//! - guards a powerup lying on the field: it stands in the yellow ball's way to it (see `guards.rs`);
//! - takes one more wall hit: the first one knocks the cap off (see `game::lose_lives`), and from
//!   then on it's a regular ball of its kind, with both its lives. Three hits instead of two.
//!
//! How many wear one depends on the level (`LevelSetup::thinking_cap_share`, asked for by the user:
//! none before level 5, a tenth there, six in ten on levels 9 and 10). That share of the level's own
//! enemies get one, picked at random, and every reinforcement gets one with that chance. Most
//! enemies are red, so most thinking caps are too.

use bevy::prelude::*;

use crate::adversary::{self, Adversary};
use crate::game::GameState;
use crate::heavy_balls;
use crate::levels::{Level, LevelSetup};
use crate::mindsets::Mind;
use crate::physics::Body;

/// How much lighter and more vivid a ball in a thinking cap is than a regular one of its kind:
/// HSL lightness added, and saturation multiplied. So brighter is tougher, and darker is hurt
/// (see `game::DAMAGE_DARKENING`).
const BRIGHTER_LIGHTNESS: f32 = 0.12;
const BRIGHTER_SATURATION: f32 = 1.25;

// The cap is a mortarboard: a flat square board on a skullcap, with a tassel. It sits on top of the
// ball. Sizes and positions are fractions of the cap's size (the ball's radius, but at least
// `MIN_CAP_RADIUS`), with positions measured from the top of the ball.
/// Slate blue, not a real mortarboard's black: that vanished against the dark background. The
/// board's top catches the light.
const SKULLCAP_COLOR: Color = Color::srgb(0.27, 0.29, 0.47);
const BOARD_COLOR: Color = Color::srgb(0.42, 0.45, 0.68);
const TASSEL_COLOR: Color = Color::srgb(1.0, 0.75, 0.15);
/// The cap is sized for a ball at least this big (pixels): on a red ball (radius 12) a cap in
/// proportion was too small to make out.
const MIN_CAP_RADIUS: f32 = 15.0;
/// The skullcap sits on the ball's crown,
const SKULLCAP_SIZE: Vec2 = Vec2::new(1.1, 0.4);
const SKULLCAP_POSITION: Vec2 = Vec2::new(0.0, -0.15);
/// and the board on top of it, seen from the front and a little above: a wide, flat diamond
/// (these are its diagonals).
const BOARD_SIZE: Vec2 = Vec2::new(2.3, 0.6);
const BOARD_POSITION: Vec2 = Vec2::new(0.0, 0.1);
/// The tassel hangs from the board's right side on a cord.
const CORD_SIZE: Vec2 = Vec2::new(0.12, 0.55);
const CORD_POSITION: Vec2 = Vec2::new(0.8, -0.15);
const TASSEL_RADIUS: f32 = 0.18;
const TASSEL_POSITION: Vec2 = Vec2::new(0.8, -0.45);
/// Above the face (see `face.rs`), and each part of the cap a little above the one before.
const CAP_Z: f32 = 2.0;
const LAYER_STEP: f32 = 0.1;

pub struct ThinkingCapsPlugin;

impl Plugin for ThinkingCapsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(put_on_cap)
            .add_observer(take_off_cap)
            .add_systems(
                OnEnter(GameState::Playing),
                hand_out_thinking_caps
                    .after(adversary::spawn_adversaries)
                    .after(heavy_balls::spawn_heavy_balls),
            );
    }
}

/// An enemy in a thinking cap. Add this to an enemy ball and the cap is put on; remove it and the
/// cap comes off again.
#[derive(Component, Default)]
pub struct ThinkingCap {
    /// Where its plan says to head right now (see `tactics.rs`). `None`: no plan, so it charges
    /// like a regular enemy.
    pub target: Option<Vec2>,
    /// Lie in wait at `target`, coming to rest there, instead of rushing at it.
    pub waits: bool,
    /// What it has in mind for now: made up at random when the cap goes on, and again every so
    /// often (see `mindsets.rs`).
    pub mind: Mind,
    /// The powerup it guards, if it's on guard duty (see `guards.rs`).
    pub guards: Option<Entity>,
}

/// The cap on a ball's head. It remembers the ball's color from before the cap brightened it.
#[derive(Component)]
struct Cap {
    ball_color: Color,
}

/// Whether a new enemy (a reinforcement) on this level gets a thinking cap: a roll of the dice.
pub fn gets_thinking_cap(setup: &LevelSetup) -> bool {
    fastrand::f32() < setup.thinking_cap_share
}

/// The level's share of its own enemies (rounded to whole balls) get thinking caps, picked at
/// random.
fn hand_out_thinking_caps(
    level: Res<Level>,
    enemies: Query<Entity, With<Adversary>>,
    mut commands: Commands,
) {
    let share = level.setup().thinking_cap_share;
    let count = (share * enemies.iter().count() as f32).round() as usize;
    for enemy in fastrand::choose_multiple(enemies.iter(), count) {
        commands.entity(enemy).insert(ThinkingCap::default());
    }
}

/// A new thinking cap: the ball turns brighter, and the cap appears on its head.
fn put_on_cap(
    add: On<Add, ThinkingCap>,
    balls: Query<(&Body, &MeshMaterial2d<ColorMaterial>)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let ball = add.entity;
    let Ok((body, ball_material)) = balls.get(ball) else {
        return;
    };
    let ball_color = {
        let Some(mut ball_material) = materials.get_mut(&ball_material.0) else {
            return;
        };
        let ball_color = ball_material.color;
        ball_material.color = brighter(ball_color);
        ball_color
    };

    let size = body.radius.max(MIN_CAP_RADIUS);
    let skullcap_material = materials.add(SKULLCAP_COLOR);
    let board_material = materials.add(BOARD_COLOR);
    let tassel_material = materials.add(TASSEL_COLOR);
    let mut part = |shape: Mesh, material: &Handle<ColorMaterial>, position: Vec2, layer: f32| {
        (
            Mesh2d(meshes.add(shape)),
            MeshMaterial2d(material.clone()),
            Transform::from_translation((position * size).extend(layer * LAYER_STEP)),
        )
    };

    // On top of the ball, and a child of it, so it moves along (balls never turn).
    commands.spawn((
        Cap { ball_color },
        ChildOf(ball),
        Transform::from_xyz(0.0, body.radius, CAP_Z),
        Visibility::default(),
        children![
            part(
                Rectangle::from_size(SKULLCAP_SIZE * size).into(),
                &skullcap_material,
                SKULLCAP_POSITION,
                0.0,
            ),
            part(
                Rhombus::new(BOARD_SIZE.x * size, BOARD_SIZE.y * size).into(),
                &board_material,
                BOARD_POSITION,
                1.0,
            ),
            part(
                Rectangle::from_size(CORD_SIZE * size).into(),
                &tassel_material,
                CORD_POSITION,
                2.0,
            ),
            part(
                Circle::new(TASSEL_RADIUS * size).into(),
                &tassel_material,
                TASSEL_POSITION,
                3.0,
            ),
        ],
    ));
}

/// The cap is knocked off (or its ball is gone): the ball gets its regular color back, and the
/// cap disappears.
fn take_off_cap(
    remove: On<Remove, ThinkingCap>,
    balls: Query<(&Children, &MeshMaterial2d<ColorMaterial>)>,
    caps: Query<&Cap>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    let Ok((children, ball_material)) = balls.get(remove.entity) else {
        return;
    };
    for child in children.iter() {
        let Ok(cap) = caps.get(child) else {
            continue;
        };
        if let Some(mut ball_material) = materials.get_mut(&ball_material.0) {
            ball_material.color = cap.ball_color;
        }
        // `try_`: when the whole ball is despawned, the cap may already be gone with it.
        commands.entity(child).try_despawn();
    }
}

/// `color`, lighter and more vivid (see `BRIGHTER_LIGHTNESS`).
fn brighter(color: Color) -> Color {
    let hsla = Hsla::from(color);
    Hsla {
        lightness: (hsla.lightness + BRIGHTER_LIGHTNESS).min(1.0),
        saturation: (hsla.saturation * BRIGHTER_SATURATION).min(1.0),
        ..hsla
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thinking_cap_makes_a_ball_lighter_and_more_vivid() {
        let red = Color::srgb(0.85, 0.12, 0.10);
        let regular = Hsla::from(red);
        let bright = Hsla::from(brighter(red));
        assert!(bright.lightness > regular.lightness + 0.1);
        assert!(bright.saturation > regular.saturation);
        // Still red.
        assert!((bright.hue - regular.hue).abs() < 1.0);
    }
}
