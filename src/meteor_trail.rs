//! Meteor trail: a fiery tail behind a ball that's moving fast enough for a violent hit.
//!
//! At that speed, running into a ball kicks both apart extra hard (see `MIN_KICK_SPEED` in
//! `physics.rs`), and a little faster (less for a powered-up ball) a red ball also gets smashed
//! (see `smash.rs`). So the trail tells the player: a hit now will count. Like a meteor burning through the sky, the ball sheds glowing embers that
//! glow orange and cool to dark red, shrinking away as they go: a thick, short, fiery tail.
//! The faster the ball, the bigger the embers and the longer the tail. Purely for show.

use bevy::prelude::*;

use crate::physics::{Body, MIN_KICK_SPEED, PhysicsStep, Velocity};

/// A new ember is dropped every this many pixels the ball travels. Measured in distance rather
/// than frames, so the trail looks the same at any frame rate.
const EMBER_SPACING: f32 = 4.0;
/// How long an ember glows, in seconds. With the ball at full speed, this makes the tail
/// about 1260 × 0.1 = 126 pixels long.
const EMBER_LIFETIME_SECONDS: f32 = 0.1;
/// Ember size when dropped, as a fraction of the ball's radius: from this just above
/// `MIN_KICK_SPEED`
const MIN_EMBER_SIZE: f32 = 0.35;
/// to this at `SPEED_FOR_FULL_TRAIL` and faster.
const MAX_EMBER_SIZE: f32 = 0.7;
const SPEED_FOR_FULL_TRAIL: f32 = 1200.0;
/// Embers drop up to this far to either side of the ball's path (a fraction of its radius),
const EMBER_SCATTER: f32 = 0.4;
/// and drift sideways, away from the path, at up to this speed (pixels per second),
const EMBER_DRIFT_SPEED: f32 = 40.0;
/// slowing down this quickly (per second).
const EMBER_DRAG: f32 = 4.0;
/// The colors an ember cools through as it ages, from just dropped to burnt out.
/// Orange tones, a little see-through (and more so as they cool), so the trail glows.
const COOLING_COLORS: [Color; 4] = [
    Color::srgba(1.0, 0.7, 0.25, 0.8),
    Color::srgba(1.0, 0.5, 0.12, 0.7),
    Color::srgba(0.9, 0.32, 0.08, 0.55),
    Color::srgba(0.6, 0.15, 0.05, 0.4),
];
/// Embers lie just under the balls, so the newest ones are hidden behind the ball itself.
const EMBER_Z: f32 = -0.5;

pub struct MeteorTrailPlugin;

impl Plugin for MeteorTrailPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, create_ember_look).add_systems(
            Update,
            (drop_embers, burn_out_embers).chain().after(PhysicsStep),
        );
    }
}

/// Add this to a ball with a `Body`, and it leaves a meteor trail whenever it's fast enough.
#[derive(Component, Default)]
pub struct MeteorTrail {
    /// Where the ball was last frame, to drop embers along the path it took since.
    previous_position: Option<Vec2>,
    /// How far the ball has gone since it dropped its last ember, in pixels.
    travel_since_last_ember: f32,
}

#[derive(Component)]
struct Ember {
    /// Radius in pixels when dropped. It shrinks to nothing as it burns out.
    size: f32,
    velocity: Vec2,
    lifetime: Timer,
}

/// One circle mesh of radius 1, scaled to each ember's size, and one material per cooling color.
#[derive(Resource)]
struct EmberLook {
    mesh: Handle<Mesh>,
    cooling_materials: Vec<Handle<ColorMaterial>>,
}

fn create_ember_look(
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    commands.insert_resource(EmberLook {
        mesh: meshes.add(Circle::new(1.0).mesh().resolution(12)),
        cooling_materials: COOLING_COLORS
            .iter()
            .map(|&color| materials.add(color))
            .collect(),
    });
}

fn drop_embers(
    mut balls: Query<(&Transform, &Velocity, &Body, &mut MeteorTrail)>,
    look: Res<EmberLook>,
    mut commands: Commands,
) {
    for (transform, velocity, body, mut trail) in &mut balls {
        let position = transform.translation.truncate();
        let Some(previous_position) = trail.previous_position.replace(position) else {
            continue;
        };

        let speed = velocity.length();
        if speed < MIN_KICK_SPEED {
            trail.travel_since_last_ember = 0.0;
            continue;
        }

        let how_fast =
            ((speed - MIN_KICK_SPEED) / (SPEED_FOR_FULL_TRAIL - MIN_KICK_SPEED)).min(1.0);
        let size = MIN_EMBER_SIZE.lerp(MAX_EMBER_SIZE, how_fast) * body.radius;

        let path = position - previous_position;
        let backward = -path.normalize_or_zero();
        let sideways = backward.perp();
        trail.travel_since_last_ember += path.length();

        // Drop embers evenly along the stretch of path covered since last frame.
        while trail.travel_since_last_ember >= EMBER_SPACING {
            trail.travel_since_last_ember -= EMBER_SPACING;

            // What's left over is how far back from the ball this ember belongs.
            let on_path = position + backward * trail.travel_since_last_ember;
            // -1 to 1: which side of the path, and how far out.
            let side = fastrand::f32() * 2.0 - 1.0;

            commands.spawn((
                Ember {
                    size,
                    velocity: sideways * side * EMBER_DRIFT_SPEED,
                    lifetime: Timer::from_seconds(EMBER_LIFETIME_SECONDS, TimerMode::Once),
                },
                Mesh2d(look.mesh.clone()),
                MeshMaterial2d(look.cooling_materials[0].clone()),
                Transform::from_translation(
                    (on_path + sideways * side * EMBER_SCATTER * body.radius).extend(EMBER_Z),
                )
                .with_scale(Vec3::new(size, size, 1.0)),
            ));
        }
    }
}

fn burn_out_embers(
    time: Res<Time>,
    look: Res<EmberLook>,
    mut embers: Query<(
        Entity,
        &mut Ember,
        &mut Transform,
        &mut MeshMaterial2d<ColorMaterial>,
    )>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();

    for (entity, mut ember, mut transform, mut material) in &mut embers {
        if ember.lifetime.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
            continue;
        }

        let drift = ember.velocity * dt;
        transform.translation += drift.extend(0.0);
        ember.velocity *= (-EMBER_DRAG * dt).exp();

        let age = ember.lifetime.fraction();
        let size_left = ember.size * (1.0 - age);
        transform.scale = Vec3::new(size_left, size_left, 1.0);

        // Cool down through the colors as it ages. Only swap the material when the color changes.
        let stage = ((age * COOLING_COLORS.len() as f32) as usize).min(COOLING_COLORS.len() - 1);
        let cooler = &look.cooling_materials[stage];
        if material.0 != *cooler {
            material.0 = cooler.clone();
        }
    }
}
