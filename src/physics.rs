//! Simple, frame-rate independent 2D motion for round bodies.
//!
//! Each frame, for every `Body`:
//! 1. its thruster (if it has one) turns steering into acceleration
//! 2. acceleration changes velocity
//! 3. drag slows it down, and a `SpeedLimit` caps its speed
//! 4. velocity moves the body
//! 5. bodies that overlap bounce off each other (with an extra kick on hard hits: see
//!    `BALL_HIT_KICK`), and a `BodyHit` message is sent
//! 6. bodies bounce off the arena walls, and a `WallHit` message is sent
//!
//! Every contact (body against body, or body against wall) is handled the same way: a bounce.
//! Bodies don't spin and there is no friction, so a hit only changes speed along the contact normal.

use bevy::prelude::*;

use crate::arena::Arena;

pub struct PhysicsPlugin;

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<WallHit>()
            .add_message::<BodyHit>()
            .add_systems(
                Update,
                (
                    apply_thrust,
                    accelerate,
                    apply_drag,
                    limit_speed,
                    move_bodies,
                    collide_bodies,
                    collide_with_walls,
                )
                    .chain()
                    .in_set(PhysicsStep),
            );
    }
}

/// All physics systems run in this set. Systems that steer bodies should run `.before(PhysicsStep)`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PhysicsStep;

/// A round object that moves and bounces.
///
/// Adding a `Body` automatically adds `Velocity`, `Acceleration` and `Transform`.
#[derive(Component)]
#[require(Velocity, Acceleration, Transform)]
pub struct Body {
    pub radius: f32,
    /// Heavier bodies are harder to push around. Only the ratio between bodies matters.
    pub mass: f32,
    /// How quickly the body loses speed, per second. `0.0` means it glides forever.
    pub drag: f32,
    /// Fraction of speed kept after a bounce. `1.0` is a perfect bounce, `0.0` stops dead.
    pub bounciness: f32,
}

/// Speed and direction, in pixels per second.
#[derive(Component, Default, Deref, DerefMut)]
pub struct Velocity(pub Vec2);

/// Change in velocity, in pixels per second squared.
#[derive(Component, Default, Deref, DerefMut)]
pub struct Acceleration(pub Vec2);

/// The fastest a body may go, in pixels per second. Hits, smashes and pops can push a body far
/// past its usual top speed, and that can run away: a ball caught between two others can bounce
/// back and forth faster and faster. This keeps it in check.
#[derive(Component)]
pub struct SpeedLimit(pub f32);

/// Lets a body push itself around. Whoever controls the body (a player, an AI) sets its `Steering`.
#[derive(Component)]
#[require(Steering)]
pub struct Thruster {
    /// Acceleration at full steering, in pixels per second squared.
    pub max_acceleration: f32,
}

/// Where the body wants to go: a direction with a length from 0 (no push) to 1 (full push).
#[derive(Component, Default, Deref, DerefMut)]
pub struct Steering(pub Vec2);

/// Sent whenever two bodies run into each other. `normal` points from `a` toward `b`.
#[derive(Message)]
pub struct BodyHit {
    pub a: Entity,
    pub b: Entity,
    pub normal: Vec2,
    /// How fast they ran into each other, in pixels per second.
    pub impact_speed: f32,
    /// `false` if either ball was still reeling from an earlier hit (see `is_reeling`).
    /// Violent extras (the kick here; smashes, jolts, pops and flings in gameplay code) only happen
    /// when this is `true`, so they can't stack up on a ball that's already flying.
    pub under_control: bool,
}

/// Sent whenever a body runs into an arena wall.
#[derive(Message)]
pub struct WallHit {
    pub body: Entity,
}

fn apply_thrust(mut bodies: Query<(&mut Acceleration, &Steering, &Thruster)>) {
    for (mut acceleration, steering, thruster) in &mut bodies {
        // Clamp so that no controller can push harder than the thruster allows.
        acceleration.0 = steering.clamp_length_max(1.0) * thruster.max_acceleration;
    }
}

fn accelerate(time: Res<Time>, mut bodies: Query<(&mut Velocity, &Acceleration)>) {
    let dt = time.delta_secs();

    for (mut velocity, acceleration) in &mut bodies {
        **velocity += **acceleration * dt;
    }
}

fn apply_drag(time: Res<Time>, mut bodies: Query<(&mut Velocity, &Body)>) {
    let dt = time.delta_secs();

    for (mut velocity, body) in &mut bodies {
        // Exponential decay gives the same result at 30 fps and at 240 fps,
        // unlike `velocity *= 1.0 - drag * dt`.
        **velocity *= (-body.drag * dt).exp();
    }
}

/// Runs before the body moves, so a speed boost given after last frame's physics (a smash, a pop)
/// is already capped when it takes effect.
fn limit_speed(mut bodies: Query<(&mut Velocity, &SpeedLimit)>) {
    for (mut velocity, limit) in &mut bodies {
        // Only write when over the limit, so unaffected bodies aren't marked as changed.
        if velocity.length() > limit.0 {
            velocity.0 = velocity.clamp_length_max(limit.0);
        }
    }
}

fn move_bodies(time: Res<Time>, mut bodies: Query<(&mut Transform, &Velocity)>) {
    let dt = time.delta_secs();

    for (mut transform, velocity) in &mut bodies {
        transform.translation += velocity.extend(0.0) * dt;
    }
}

/// Ball-ball hits are more violent than real ones: on top of the normal bounce, the two balls are
/// kicked apart with this fraction of the impact speed again. With it, balls fly apart faster than
/// they came together: an explosive pop rather than a realistic clack.
const BALL_HIT_KICK: f32 = 0.8;
/// Hits slower than this (pixels per second) get no kick: only real hits pop.
/// The yellow ball's meteor trail shows when it's going this fast (see `meteor_trail.rs`). Balls shoving against
/// each other stay calm, instead of bouncing apart and ramming back in harder and harder.
pub const MIN_KICK_SPEED: f32 = 350.0;

/// A body counts as reeling while it goes faster than its own top speed by more than this factor.
const REELING_MARGIN: f32 = 1.1;

/// `true` while a body is still flying from an earlier hit: faster than it can go under its own
/// power. Without this check, violent extras stack up: a ball caught between two others gets
/// kicked harder on every bounce, and ping-pongs back and forth faster and faster.
fn is_reeling(velocity: Vec2, body: &Body, thruster: Option<&Thruster>) -> bool {
    // A body without a thruster has no top speed of its own, so it never counts as reeling.
    thruster.is_some_and(|thruster| {
        let top_speed = thruster.max_acceleration / body.drag;
        velocity.length() > REELING_MARGIN * top_speed
    })
}

fn collide_bodies(
    mut bodies: Query<(
        Entity,
        &mut Transform,
        &mut Velocity,
        &Body,
        Option<&Thruster>,
    )>,
    mut body_hits: MessageWriter<BodyHit>,
) {
    // Check every pair of bodies once.
    let mut pairs = bodies.iter_combinations_mut();

    while let Some([first, second]) = pairs.fetch_next() {
        let (entity_a, mut transform_a, mut velocity_a, body_a, thruster_a) = first;
        let (entity_b, mut transform_b, mut velocity_b, body_b, thruster_b) = second;

        let a_to_b = (transform_b.translation - transform_a.translation).truncate();
        let overlap = body_a.radius + body_b.radius - a_to_b.length();

        if overlap <= 0.0 {
            continue;
        }

        // If both centers are in exactly the same spot, any direction will do.
        let normal = a_to_b.try_normalize().unwrap_or(Vec2::X);

        // Push them apart so they just touch. The lighter body moves more.
        let total_mass = body_a.mass + body_b.mass;
        transform_a.translation -= (normal * overlap * body_b.mass / total_mass).extend(0.0);
        transform_b.translation += (normal * overlap * body_a.mass / total_mass).extend(0.0);

        let under_control = !is_reeling(velocity_a.0, body_a, thruster_a)
            && !is_reeling(velocity_b.0, body_b, thruster_b);

        let mut a = ContactSide::body(body_a, velocity_a.0);
        let mut b = ContactSide::body(body_b, velocity_b.0);
        let bounciness = (body_a.bounciness + body_b.bounciness) / 2.0;

        let impact_speed = resolve_contact(&mut a, &mut b, normal, bounciness);

        // Only report real hits, not bodies that are already moving apart.
        if let Some(impact_speed) = impact_speed {
            if under_control && impact_speed >= MIN_KICK_SPEED {
                kick_apart(&mut a, &mut b, normal, impact_speed);
            }

            body_hits.write(BodyHit {
                a: entity_a,
                b: entity_b,
                normal,
                impact_speed,
                under_control,
            });
        }

        velocity_a.0 = a.velocity;
        velocity_b.0 = b.velocity;
    }
}

fn collide_with_walls(
    arena: Res<Arena>,
    mut bodies: Query<(Entity, &mut Transform, &mut Velocity, &Body)>,
    mut wall_hits: MessageWriter<WallHit>,
) {
    for (entity, mut transform, mut velocity, body) in &mut bodies {
        // The body's center must stay at least `radius` away from every wall.
        let limit = (arena.half_size - Vec2::splat(body.radius)).max(Vec2::ZERO);
        let position = transform.translation.truncate();
        let inside = position.clamp(-limit, limit);

        if inside == position {
            continue;
        }

        transform.translation = inside.extend(transform.translation.z);

        // Which way we pushed the body back tells us which wall it touched.
        // In a corner it touches two walls at once.
        let pushed_back = inside - position;
        let mut hit_any_wall = false;

        if pushed_back.x != 0.0 {
            let wall_normal = Vec2::new(pushed_back.x.signum(), 0.0);
            hit_any_wall |= hit_wall(&mut velocity, wall_normal, body);
        }
        if pushed_back.y != 0.0 {
            let wall_normal = Vec2::new(0.0, pushed_back.y.signum());
            hit_any_wall |= hit_wall(&mut velocity, wall_normal, body);
        }

        // One message per body per frame, even in a corner.
        if hit_any_wall {
            wall_hits.write(WallHit { body: entity });
        }
    }
}

/// A body touches a wall, or anything else that never moves (like the red shredder, see
/// `spikes.rs`). `wall_normal` points away from the wall, into the arena.
/// Returns `true` if the body was moving into the wall: a real hit, not just resting against it.
pub fn hit_wall(velocity: &mut Vec2, wall_normal: Vec2, body: &Body) -> bool {
    let mut wall = ContactSide::wall();
    let mut ball = ContactSide::body(body, *velocity);

    let impact_speed = resolve_contact(&mut wall, &mut ball, wall_normal, body.bounciness);

    *velocity = ball.velocity;
    impact_speed.is_some()
}

/// Push `a` and `b` apart along `normal` (pointing from `a` to `b`), on top of their bounce, by
/// `BALL_HIT_KICK` × `impact_speed`. Equal and opposite pushes: the lighter side flies off faster,
/// and total momentum doesn't change.
fn kick_apart(a: &mut ContactSide, b: &mut ContactSide, normal: Vec2, impact_speed: f32) {
    let kick_impulse = BALL_HIT_KICK * impact_speed / (a.inverse_mass + b.inverse_mass);
    a.apply_impulse(-normal * kick_impulse);
    b.apply_impulse(normal * kick_impulse);
}

/// One of the two things in a contact: a body, or a wall that never moves.
struct ContactSide {
    velocity: Vec2,
    /// 1 / mass. Zero for a wall: it can't be pushed.
    inverse_mass: f32,
}

impl ContactSide {
    fn body(body: &Body, velocity: Vec2) -> Self {
        Self {
            velocity,
            inverse_mass: 1.0 / body.mass,
        }
    }

    fn wall() -> Self {
        Self {
            velocity: Vec2::ZERO,
            inverse_mass: 0.0,
        }
    }

    /// Push this side. An impulse is an instant change in momentum.
    fn apply_impulse(&mut self, impulse: Vec2) {
        self.velocity += impulse * self.inverse_mass;
    }
}

/// Resolve a contact between `a` and `b`: they bounce apart along `normal`, which points from
/// `a` toward `b`. The speed at which they approach is reversed and reduced by `bounciness`,
/// with equal and opposite pushes, so the lighter side changes speed more.
///
/// Returns how fast they ran into each other, or `None` if they were already moving apart
/// (then nothing changes).
fn resolve_contact(
    a: &mut ContactSide,
    b: &mut ContactSide,
    normal: Vec2,
    bounciness: f32,
) -> Option<f32> {
    let approach_speed = -(b.velocity - a.velocity).dot(normal);

    if approach_speed <= 0.0 {
        return None;
    }

    let bounce_impulse = (1.0 + bounciness) * approach_speed / (a.inverse_mass + b.inverse_mass);
    a.apply_impulse(-normal * bounce_impulse);
    b.apply_impulse(normal * bounce_impulse);

    Some(approach_speed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ball() -> Body {
        Body {
            radius: 10.0,
            mass: 1.0,
            drag: 0.0,
            bounciness: 0.0,
        }
    }

    const FLOOR_NORMAL: Vec2 = Vec2::Y;

    #[test]
    fn ball_sliding_along_floor_keeps_its_sideways_speed() {
        let ball = Body {
            bounciness: 0.5,
            ..test_ball()
        };
        let mut velocity = Vec2::new(100.0, -40.0);

        let was_a_hit = hit_wall(&mut velocity, FLOOR_NORMAL, &ball);

        // No friction: only the speed into the floor changes, and it bounces back at half speed.
        assert!(was_a_hit);
        assert!((velocity - Vec2::new(100.0, 20.0)).length() < 1e-3);
    }

    #[test]
    fn ball_moving_away_from_wall_is_not_a_hit() {
        let ball = test_ball();
        let mut velocity = Vec2::new(30.0, 50.0);

        assert!(!hit_wall(&mut velocity, FLOOR_NORMAL, &ball));
        assert_eq!(velocity, Vec2::new(30.0, 50.0));
    }

    #[test]
    fn equal_balls_swap_speeds_in_a_perfect_head_on_bounce() {
        let ball = test_ball();
        let mut a = ContactSide::body(&ball, Vec2::new(100.0, 0.0));
        let mut b = ContactSide::body(&ball, Vec2::ZERO);

        resolve_contact(&mut a, &mut b, Vec2::X, 1.0);

        assert!(a.velocity.length() < 1e-3);
        assert!((b.velocity - Vec2::new(100.0, 0.0)).length() < 1e-3);
    }

    #[test]
    fn collisions_keep_total_momentum() {
        let heavy = Body {
            mass: 3.0,
            ..test_ball()
        };
        let light = Body {
            mass: 0.5,
            ..test_ball()
        };
        let normal = Vec2::new(1.0, 0.3).normalize();
        let mut a = ContactSide::body(&heavy, Vec2::new(80.0, 20.0));
        let mut b = ContactSide::body(&light, Vec2::new(-50.0, 10.0));
        let momentum_before = a.velocity * heavy.mass + b.velocity * light.mass;

        resolve_contact(&mut a, &mut b, normal, 0.8);

        let momentum_after = a.velocity * heavy.mass + b.velocity * light.mass;
        assert!((momentum_before - momentum_after).length() < 1e-3);
    }

    #[test]
    fn only_a_body_faster_than_its_own_top_speed_is_reeling() {
        let ball = Body {
            drag: 2.0,
            ..test_ball()
        };
        // Top speed: 1000 / 2 = 500 pixels per second.
        let thruster = Thruster {
            max_acceleration: 1000.0,
        };

        assert!(!is_reeling(Vec2::new(500.0, 0.0), &ball, Some(&thruster)));
        assert!(is_reeling(Vec2::new(0.0, 600.0), &ball, Some(&thruster)));
        assert!(!is_reeling(Vec2::new(9000.0, 0.0), &ball, None));
    }

    #[test]
    fn kicked_balls_fly_apart_faster_than_they_came_together_and_keep_momentum() {
        let heavy = Body {
            mass: 3.0,
            ..test_ball()
        };
        let light = Body {
            mass: 0.5,
            ..test_ball()
        };
        let mut a = ContactSide::body(&heavy, Vec2::new(100.0, 0.0));
        let mut b = ContactSide::body(&light, Vec2::ZERO);
        let momentum_before = a.velocity * heavy.mass + b.velocity * light.mass;

        let impact_speed = resolve_contact(&mut a, &mut b, Vec2::X, 0.5).unwrap();
        kick_apart(&mut a, &mut b, Vec2::X, impact_speed);

        let separation_speed = (b.velocity - a.velocity).x;
        assert!((separation_speed - (0.5 + BALL_HIT_KICK) * 100.0).abs() < 1e-3);

        let momentum_after = a.velocity * heavy.mass + b.velocity * light.mass;
        assert!((momentum_before - momentum_after).length() < 1e-3);
    }
}
