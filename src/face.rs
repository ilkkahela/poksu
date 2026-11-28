//! Silly faces for the balls.
//!
//! Every face slides across its ball toward where the ball is moving, like a cartoon leaning into
//! its run. At full speed the eyes even bulge out over the edge of the ball.
//!
//! There are two kinds of eyes:
//! - `Eyes::Googly`: two mismatched googly eyes. The pupils look where the ball is steering, so you can
//!   always see where it wants to go. They hang on a little spring, so they overshoot and wobble,
//!   and when the ball bounces they keep going for a moment and rattle around inside the eyes.
//! - `Eyes::Beady`: small, solid black dots under angry eyebrows. For the bad guys.

use bevy::prelude::*;

use crate::physics::{Body, PhysicsStep, Steering, Velocity};

const RIM_COLOR: Color = Color::srgb(0.15, 0.12, 0.10);
const EYE_WHITE_COLOR: Color = Color::WHITE;
const PUPIL_COLOR: Color = Color::srgb(0.12, 0.10, 0.08);
const GLINT_COLOR: Color = Color::WHITE;
const BEADY_EYE_COLOR: Color = Color::BLACK;

// All sizes below are fractions: of the ball's radius, unless the comment says otherwise.

/// A googly eye: where it sits on the ball, and how big it is.
struct GooglyEyeShape {
    position: Vec2,
    radius: f32,
}

/// Mismatched on purpose: one big eye and one smaller, slightly lower eye.
const GOOGLY_EYES: [GooglyEyeShape; 2] = [
    GooglyEyeShape {
        position: Vec2::new(-0.30, 0.28),
        radius: 0.30,
    },
    GooglyEyeShape {
        position: Vec2::new(0.34, 0.22),
        radius: 0.24,
    },
];
/// Thickness of the dark ring around each googly eye.
const RIM_THICKNESS: f32 = 0.05;
/// Pupil size, as a fraction of its eye's size. The rest is room for the pupil to rattle around.
const PUPIL_SIZE: f32 = 0.5;
/// Glint size and position, as fractions of the pupil's radius. Up and to the left, where the light comes from.
const GLINT_SIZE: f32 = 0.3;
const GLINT_OFFSET: Vec2 = Vec2::new(-0.3, 0.35);

/// Beady eyes: x is the distance from the middle of the face, y is the height.
const BEADY_EYE_POSITION: Vec2 = Vec2::new(0.28, 0.08);
const BEADY_EYE_RADIUS: f32 = 0.1;
/// Angry eyebrows sit just above the beady eyes, tilted down toward the middle.
const EYEBROW_HEIGHT: f32 = 0.30;
const EYEBROW_SIZE: Vec2 = Vec2::new(0.36, 0.10);
const EYEBROW_TILT_RADIANS: f32 = 0.45;

// How the face slides around on the ball.
/// How far the face can slide from the center of the ball.
const FACE_MAX_SHIFT: f32 = 0.4;
/// At this speed (pixels per second) the face has slid as far as it can.
const SPEED_FOR_FULL_SHIFT: f32 = 1000.0;
/// A soft, bouncy spring, so the face sloshes around and lags behind sudden turns.
const FACE_STIFFNESS: f32 = 80.0;
const FACE_DAMPING: f32 = 4.0;

// How googly pupils move.
/// How hard the spring pulls a pupil toward where it wants to look. Higher is snappier.
const PUPIL_STIFFNESS: f32 = 250.0;
/// How quickly the wobble dies down. Lower is wobblier.
const PUPIL_DAMPING: f32 = 6.0;
/// How much the pupils keep going when the ball suddenly changes speed, like when it bounces.
const PUPIL_INERTIA: f32 = 0.03;
/// Fraction of speed a pupil keeps when it bounces off the rim of its eye.
const PUPIL_RIM_BOUNCINESS: f32 = 0.5;

/// Each part of a face is drawn just above the one it sits on (z is relative to the parent).
const FACE_Z: f32 = 1.0;
const LAYER_STEP: f32 = 0.1;

pub struct FacePlugin;

impl Plugin for FacePlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(give_ball_a_face)
            .add_systems(Update, (place_face, wobble_pupils).after(PhysicsStep));
    }
}

/// Which face a ball gets. Add this to a ball with a `Body`, and a face is built to fit it.
#[derive(Component, Clone, Copy)]
pub enum Eyes {
    Googly,
    Beady,
}

/// Holds the eyes. It slides around on the ball on a spring.
#[derive(Component, Default)]
struct Face {
    /// How far the face has slid from the ball's center, in pixels, in screen directions.
    offset: Vec2,
    /// How fast the face is sliding, in pixels per second.
    velocity: Vec2,
}

/// A googly pupil, wobbling around inside its eye.
#[derive(Component)]
struct Pupil {
    /// The ball this pupil belongs to.
    ball: Entity,
    /// How far the pupil's center can move from the eye's center before it touches the rim.
    max_offset: f32,
    /// The pupil's own speed inside the eye, in pixels per second.
    velocity: Vec2,
    /// The ball's velocity last frame, to notice sudden changes like bounces.
    previous_ball_velocity: Vec2,
}

/// The things needed to build a face, bundled so the builder functions stay short.
struct FaceBuilder<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    meshes: &'a mut Assets<Mesh>,
    materials: &'a mut Assets<ColorMaterial>,
    ball: Entity,
    face: Entity,
    ball_radius: f32,
}

fn give_ball_a_face(
    add: On<Add, Eyes>,
    balls: Query<(&Body, &Eyes)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let ball = add.entity;
    let Ok((body, eyes)) = balls.get(ball) else {
        return;
    };

    // The face is a child of the ball so it moves along. `place_face` stops it from turning.
    let face = commands
        .spawn((
            Face::default(),
            ChildOf(ball),
            Transform::from_xyz(0.0, 0.0, FACE_Z),
            Visibility::default(),
        ))
        .id();

    let mut builder = FaceBuilder {
        commands: &mut commands,
        meshes: &mut meshes,
        materials: &mut materials,
        ball,
        face,
        ball_radius: body.radius,
    };

    match eyes {
        Eyes::Googly => builder.add_googly_eyes(),
        Eyes::Beady => builder.add_beady_eyes(),
    }
}

impl FaceBuilder<'_, '_, '_> {
    /// Each googly eye is a stack of circles: rim, white, pupil, glint.
    fn add_googly_eyes(&mut self) {
        let rim_material = self.materials.add(RIM_COLOR);
        let eye_white_material = self.materials.add(EYE_WHITE_COLOR);
        let pupil_material = self.materials.add(PUPIL_COLOR);
        let glint_material = self.materials.add(GLINT_COLOR);

        for eye in GOOGLY_EYES {
            let eye_radius = eye.radius * self.ball_radius;
            let rim_radius = eye_radius + RIM_THICKNESS * self.ball_radius;
            let pupil_radius = PUPIL_SIZE * eye_radius;
            let glint_radius = GLINT_SIZE * pupil_radius;

            let rim = self
                .commands
                .spawn((
                    ChildOf(self.face),
                    Mesh2d(
                        self.meshes
                            .add(Circle::new(rim_radius).mesh().resolution(32)),
                    ),
                    MeshMaterial2d(rim_material.clone()),
                    Transform::from_translation((eye.position * self.ball_radius).extend(0.0)),
                ))
                .id();

            let eye_white = self
                .commands
                .spawn((
                    ChildOf(rim),
                    Mesh2d(
                        self.meshes
                            .add(Circle::new(eye_radius).mesh().resolution(32)),
                    ),
                    MeshMaterial2d(eye_white_material.clone()),
                    Transform::from_xyz(0.0, 0.0, LAYER_STEP),
                ))
                .id();

            let pupil = self
                .commands
                .spawn((
                    Pupil {
                        ball: self.ball,
                        max_offset: eye_radius - pupil_radius,
                        velocity: Vec2::ZERO,
                        previous_ball_velocity: Vec2::ZERO,
                    },
                    ChildOf(eye_white),
                    Mesh2d(
                        self.meshes
                            .add(Circle::new(pupil_radius).mesh().resolution(24)),
                    ),
                    MeshMaterial2d(pupil_material.clone()),
                    Transform::from_xyz(0.0, 0.0, LAYER_STEP),
                ))
                .id();

            // The glint is a child of the pupil, so it moves with the pupil.
            self.commands.spawn((
                ChildOf(pupil),
                Mesh2d(
                    self.meshes
                        .add(Circle::new(glint_radius).mesh().resolution(12)),
                ),
                MeshMaterial2d(glint_material.clone()),
                Transform::from_translation((GLINT_OFFSET * pupil_radius).extend(LAYER_STEP)),
            ));
        }
    }

    /// Two small, solid black dots, under angry eyebrows tilted toward the middle.
    fn add_beady_eyes(&mut self) {
        let eye_mesh = self.meshes.add(
            Circle::new(BEADY_EYE_RADIUS * self.ball_radius)
                .mesh()
                .resolution(16),
        );
        let eyebrow_mesh = self
            .meshes
            .add(Rectangle::from_size(EYEBROW_SIZE * self.ball_radius));
        let black = self.materials.add(BEADY_EYE_COLOR);

        // -1 is the left eye, +1 the right eye.
        for side in [-1.0, 1.0] {
            let eye_position = BEADY_EYE_POSITION * self.ball_radius * Vec2::new(side, 1.0);

            self.commands.spawn((
                ChildOf(self.face),
                Mesh2d(eye_mesh.clone()),
                MeshMaterial2d(black.clone()),
                Transform::from_translation(eye_position.extend(0.0)),
            ));

            // The inner end of each eyebrow points down: the left one turns clockwise, the right one counterclockwise.
            let eyebrow_position = Vec2::new(eye_position.x, EYEBROW_HEIGHT * self.ball_radius);
            self.commands.spawn((
                ChildOf(self.face),
                Mesh2d(eyebrow_mesh.clone()),
                MeshMaterial2d(black.clone()),
                Transform::from_translation(eyebrow_position.extend(0.0))
                    .with_rotation(Quat::from_rotation_z(side * EYEBROW_TILT_RADIANS)),
            ));
        }
    }
}

/// Slide each face toward where its ball is going, and keep it upright.
fn place_face(
    time: Res<Time>,
    balls: Query<(&Transform, &Velocity, &Body), Without<Face>>,
    mut faces: Query<(&mut Transform, &mut Face, &ChildOf)>,
) {
    let dt = time.delta_secs();

    for (mut transform, mut face, child_of) in &mut faces {
        let Ok((ball, ball_velocity, body)) = balls.get(child_of.parent()) else {
            continue;
        };

        // Faster means further: full speed slides the face all the way to the edge.
        let max_shift = FACE_MAX_SHIFT * body.radius;
        let target = (ball_velocity.0 / SPEED_FOR_FULL_SHIFT).clamp_length_max(1.0) * max_shift;
        face.offset = spring_toward(
            face.offset,
            &mut face.velocity,
            target,
            FACE_STIFFNESS,
            FACE_DAMPING,
            dt,
        );

        // The face is a child of the ball, so its position is in the ball's own units. Balls never
        // turn, but they can be scaled up (a powered-up player): shrink the on-screen offset to match.
        let offset_in_ball_units = face.offset / ball.scale.truncate();
        transform.translation = offset_in_ball_units.extend(FACE_Z);
    }
}

/// Move each googly pupil like a weight on a spring, inside its eye.
/// The face is always upright, so a direction on screen is the same direction for the pupils.
fn wobble_pupils(
    time: Res<Time>,
    balls: Query<(&Steering, &Velocity)>,
    mut pupils: Query<(&mut Transform, &mut Pupil)>,
) {
    let dt = time.delta_secs();

    for (mut transform, mut pupil) in &mut pupils {
        let Ok((steering, ball_velocity)) = balls.get(pupil.ball) else {
            continue;
        };

        // When the ball suddenly changes speed, the pupils are left behind for a moment.
        let ball_velocity_change = ball_velocity.0 - pupil.previous_ball_velocity;
        pupil.previous_ball_velocity = ball_velocity.0;
        pupil.velocity -= ball_velocity_change * PUPIL_INERTIA;

        // The spring pulls the pupil toward where the ball is steering.
        let look_target = steering.0 * pupil.max_offset;
        let mut offset = spring_toward(
            transform.translation.truncate(),
            &mut pupil.velocity,
            look_target,
            PUPIL_STIFFNESS,
            PUPIL_DAMPING,
            dt,
        );

        // Hitting the rim: stay inside the eye and bounce back off it.
        if offset.length() > pupil.max_offset {
            offset = offset.clamp_length_max(pupil.max_offset);

            let outward = offset.normalize_or_zero();
            let speed_into_rim = pupil.velocity.dot(outward).max(0.0);
            pupil.velocity -= outward * speed_into_rim * (1.0 + PUPIL_RIM_BOUNCINESS);
        }

        transform.translation = offset.extend(transform.translation.z);
    }
}

/// One step of a damped spring: pulls `offset` toward `target`, overshooting a little.
/// Updates `velocity` and returns the new offset.
fn spring_toward(
    offset: Vec2,
    velocity: &mut Vec2,
    target: Vec2,
    stiffness: f32,
    damping: f32,
    dt: f32,
) -> Vec2 {
    let spring_pull = (target - offset) * stiffness;
    let friction = -*velocity * damping;

    *velocity += (spring_pull + friction) * dt;
    offset + *velocity * dt
}
