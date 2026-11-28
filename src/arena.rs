//! The arena is the visible window. Its edges are the walls the ball bounces off.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::physics::PhysicsStep;

const BACKGROUND_COLOR: Color = Color::srgb(0.08, 0.09, 0.12);

pub struct ArenaPlugin;

impl Plugin for ArenaPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(BACKGROUND_COLOR))
            .init_resource::<Arena>()
            .add_systems(Startup, spawn_camera)
            .add_systems(Update, fit_arena_to_window.before(PhysicsStep));
    }
}

/// The playable area, centered on the world origin.
#[derive(Resource, Default, PartialEq)]
pub struct Arena {
    /// Distance from the center to the right wall (x) and to the top wall (y).
    pub half_size: Vec2,
}

fn spawn_camera(mut commands: Commands) {
    // A 2D camera at the origin: one world unit is one pixel on screen.
    commands.spawn(Camera2d);
}

/// Keep the walls on the window edges, even when the window is resized.
fn fit_arena_to_window(window: Single<&Window, With<PrimaryWindow>>, mut arena: ResMut<Arena>) {
    let half_size = window.size() / 2.0;

    // Only write when the size actually changed, so we don't mark the resource as changed every frame.
    arena.set_if_neq(Arena { half_size });
}
