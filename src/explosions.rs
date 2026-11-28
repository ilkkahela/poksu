//! Particle explosions: a ball that loses a life bursts into a spray of debris.
//!
//! A knocked-out ball explodes into lots of particles; a red ball that only loses its first life
//! throws off a smaller spray. Particles fly out fast, slow down, bounce off the walls and shrink
//! away. Purely for show: nothing in the game depends on them.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::arena::Arena;
use crate::game::LifeLost;
use crate::physics::PhysicsStep;

const KNOCKOUT_PARTICLES: usize = 40;
const DAMAGE_PARTICLES: usize = 14;
/// Particles fly out at speeds between these (pixels per second),
const MIN_SPEED: f32 = 150.0;
const MAX_SPEED: f32 = 900.0;
/// and a knocked-out ball's debris flies this much faster.
const KNOCKOUT_SPEED_BOOST: f32 = 1.4;
/// Particle sizes, as fractions of the ball's radius.
const MIN_SIZE: f32 = 0.12;
const MAX_SIZE: f32 = 0.4;
/// How quickly particles slow down, per second.
const PARTICLE_DRAG: f32 = 3.0;
/// Fraction of speed a particle keeps when it bounces off a wall.
const WALL_BOUNCINESS: f32 = 0.5;
/// Particles shrink away over somewhere between these many seconds.
const MIN_LIFETIME_SECONDS: f32 = 0.4;
const MAX_LIFETIME_SECONDS: f32 = 0.9;
/// Every other particle is a hot spark: the ball's color, this much of the way toward white.
const SPARK_WHITENESS: f32 = 0.6;
/// Particles fly above the balls, but under the messages.
const PARTICLE_Z: f32 = 5.0;

/// The golden ratio's fraction. Stepping by it gives values that look scattered but never bunch up.
const GOLDEN_FRACTION: f32 = 0.618_034;

pub struct ExplosionsPlugin;

impl Plugin for ExplosionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, create_particle_mesh).add_systems(
            Update,
            (explode_on_lost_life, move_particles).after(PhysicsStep),
        );
    }
}

/// One circle mesh of radius 1, shared by all particles. Each particle scales it to its size.
#[derive(Resource)]
struct ParticleMesh(Handle<Mesh>);

/// A piece of debris. It flies on its own, without the ball physics.
#[derive(Component)]
struct Particle {
    velocity: Vec2,
    /// Radius in pixels when it's born. It shrinks to nothing as the timer runs out.
    size: f32,
    lifetime: Timer,
}

fn create_particle_mesh(mut meshes: ResMut<Assets<Mesh>>, mut commands: Commands) {
    let mesh = meshes.add(Circle::new(1.0).mesh().resolution(12));
    commands.insert_resource(ParticleMesh(mesh));
}

fn explode_on_lost_life(
    time: Res<Time>,
    mut lost_lives: MessageReader<LifeLost>,
    particle_mesh: Res<ParticleMesh>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    for lost in lost_lives.read() {
        let (count, speed_boost) = if lost.knocked_out {
            (KNOCKOUT_PARTICLES, KNOCKOUT_SPEED_BOOST)
        } else {
            (DAMAGE_PARTICLES, 1.0)
        };

        let debris = materials.add(lost.color);
        let spark = materials.add(lost.color.mix(&Color::WHITE, SPARK_WHITENESS));

        // Changes every explosion, so no two look the same.
        let variation = time.elapsed_secs().fract();

        for i in 0..count {
            // Evenly spaced around the circle, each nudged a bit within its slice.
            let angle = (i as f32 + scattered(i, variation)) / count as f32 * TAU;
            let direction = Vec2::from_angle(angle);

            let speed = MIN_SPEED.lerp(MAX_SPEED, scattered(i, variation + 0.3)) * speed_boost;
            let size = MIN_SIZE.lerp(MAX_SIZE, scattered(i, variation + 0.6)) * lost.radius;
            let lifetime =
                MIN_LIFETIME_SECONDS.lerp(MAX_LIFETIME_SECONDS, scattered(i, variation + 0.9));

            // Start from all over the ball, not just its center.
            let start = lost.position + direction * lost.radius * 0.5;
            let material = if i % 2 == 0 { &spark } else { &debris };

            commands.spawn((
                Particle {
                    velocity: direction * speed,
                    size,
                    lifetime: Timer::from_seconds(lifetime, TimerMode::Once),
                },
                Mesh2d(particle_mesh.0.clone()),
                MeshMaterial2d(material.clone()),
                Transform::from_translation(start.extend(PARTICLE_Z)).with_scale(Vec3::splat(size)),
            ));
        }
    }
}

/// A value between 0 and 1 for particle number `i`. Neighboring particles get very different
/// values, so speeds and sizes look random, without needing random numbers.
fn scattered(i: usize, offset: f32) -> f32 {
    (i as f32 * GOLDEN_FRACTION + offset).fract()
}

fn move_particles(
    time: Res<Time>,
    arena: Res<Arena>,
    mut particles: Query<(Entity, &mut Particle, &mut Transform)>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();

    for (entity, mut particle, mut transform) in &mut particles {
        if particle.lifetime.tick(time.delta()).is_finished() {
            commands.entity(entity).despawn();
            continue;
        }

        particle.velocity *= (-PARTICLE_DRAG * dt).exp();
        let mut position = transform.translation.truncate() + particle.velocity * dt;

        // Bounce off the walls, so debris from a wall hit sprays back into the arena.
        if position.x.abs() > arena.half_size.x {
            position.x = position.x.clamp(-arena.half_size.x, arena.half_size.x);
            particle.velocity.x *= -WALL_BOUNCINESS;
        }
        if position.y.abs() > arena.half_size.y {
            position.y = position.y.clamp(-arena.half_size.y, arena.half_size.y);
            particle.velocity.y *= -WALL_BOUNCINESS;
        }

        let size_left = particle.size * (1.0 - particle.lifetime.fraction());
        transform.translation = position.extend(PARTICLE_Z);
        transform.scale = Vec3::splat(size_left);
    }
}
