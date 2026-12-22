//! Spikes: small spiky stars fixed in place that cost any ball touching them a life, and throw it
//! back out: enemies are spewed out in a random direction. Which ones a level has depends on the
//! level (see `levels.rs`): a red one above the middle (the "shredder"), and a magenta one below it that is also a gravity well (levels 8 to 10
//! move them into opposite corners, and on levels 9 and 10 both are gravity wells): it pulls every
//! ball on the field toward itself, by the inverse-square law of
//! real gravity. Far away that's a gentle drift; close in it gets violent, and past a ball's
//! "point of no return" the pull beats the ball's own thrust and it falls in. Heavier balls have
//! weaker thrust, so their point of no return is further out. Faint rings creeping into the
//! well show the pull, and a stronger well has more of them.
//!
//! They work for both sides. The adversaries steer clear of them (see `avoid_spikes` in
//! `adversary.rs`), so the player can't just lead them in. But a smashed red ball is dazed and
//! can't steer, and a heavy ball reels after a hard hit: knock them in. Careful yourself, though:
//! the red shredder throws the yellow ball back like a wall does, and like a wall hit that costs
//! a life. The gravity well's spikes cost a life too, and punch the yellow ball violently back out
//! (a mere bounce would only drop it straight back in).
//!
//! The spikes are scenery rather than balls: they never move, and the physics doesn't know
//! about them. They appear with the level's intro text, so the player sees them before the balls
//! arrive.

use std::f32::consts::TAU;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::arena::Arena;
use crate::game::{GameState, LoseLives};
use crate::levels::Level;
use crate::physics::{Body, PhysicsStep, SpeedLimit, Velocity, WallHit, hit_wall};
use crate::player::{self, Player};

/// Above and below the middle of the arena. The middle itself stays clear: powerups gather there
/// (see `powerups.rs`).
const ABOVE_MIDDLE_POSITION: Vec2 = Vec2::new(0.0, 220.0);
const BELOW_MIDDLE_POSITION: Vec2 = Vec2::new(0.0, -220.0);
/// Spikes in a corner sit this far from both walls: wide gaps for the yellow ball to get past
/// between them and a wall, even next to the level 8 gravity well (passing ~330 px from it, the
/// pull is ~460 px/s², a seventh of yellow's thrust). 1.5 × the 250 px first tried, at the user's
/// request.
const CORNER_INSET: f32 = 375.0;

/// The tips of the spikes reach this far from the center, in pixels,
const OUTER_RADIUS: f32 = 17.0;
/// and the dips between them this far.
const INNER_RADIUS: f32 = 10.0;
const SPIKE_COUNT: usize = 12;
/// How fast the gravity well's spikes punch the yellow ball back out, in pixels per second. Right
/// at the spikes the pull is enormous (~49,000 px/s² on level 8): this escapes it with a margin.
/// Simulated (pull and drag, from just touching): coasting, level 8 carries it ~940 px out; level 7
/// further. Only holding straight into the well for a whole second drags it back in.
const WELL_PUNCH_SPEED: f32 = 3000.0;

/// How fast any spikes spew an enemy out, in pixels per second. Red balls are the smallest, so they
/// start deepest in a well's pull: at their usual speed limit (2500) they fell straight back into
/// level 8's (simulated at 60 frames per second), so the spew raises that limit for one flight.
const ENEMY_SPEW_SPEED: f32 = 3500.0;
/// An enemy is spewed out in a random direction, up to this far (in radians, 60°) to either side
/// of straight out. Never further, so it can't be thrown through the spikes, or skim along them and
/// be pulled back in.
const MAX_SPEW_TURN: f32 = TAU / 6.0;

/// A ball thrown back out of spikes is put this far beyond just touching them. Next frame's
/// touch check starts from here: exactly at touching distance, rounding errors would count it as
/// touching again and keep throwing it back in place (seen in game: pinned for 0.4 s).
const BACK_OUT_MARGIN: f32 = 1.0;

/// A ball is hit when its edge comes this close to the center: a little inside the tips, so a
/// ball that's clearly only grazing a tip on screen gets away with it.
pub const KILL_REACH: f32 = 14.0;

/// Closer than this, the pull stops growing. Only keeps the numbers finite: a ball this close is
/// already touching the spikes.
const MIN_PULL_DISTANCE: f32 = 10.0;
/// Rings around the well show how its pull grows. They are contour lines of the pull, drawn
/// brighter where it's stronger: by the inverse-square law they bunch up toward the middle.
/// The rings span this many doublings of the pull outside the yellow ball's point of no return
/// (the outermost are almost invisible),
const RING_DOUBLINGS_OUTSIDE_POINT_OF_NO_RETURN: f32 = 6.0;
/// and this many inside it, where they are as bright as they get.
const RING_DOUBLINGS_INSIDE_POINT_OF_NO_RETURN: f32 = 2.0;
/// A well this strong (level 7's) gets one ring per doubling of the pull. Stronger wells get
/// proportionally more, so the deadlier well looks busier: level 8's gets 2.5.
const GRAVITY_FOR_ONE_RING_PER_DOUBLING: f32 = 2.0e7;
/// The rings creep inward: each takes this many seconds to go in by one doubling of the pull.
/// The same in every well, so a well with more rings doesn't look slower.
const SECONDS_PER_RING_DOUBLING: f32 = 1.5;
/// How bright a ring gets, where the pull is a match for the yellow ball's full thrust.
const RING_MAX_ALPHA: f32 = 0.3;
/// A shade darker than the magenta spikes, so the rings stay in the background.
const RING_COLOR: Color = Color::srgb(0.71, 0.11, 0.64);
/// Thinner than the default gizmo lines (see `smash.rs`), so the rings stay in the background.
const RING_LINE_WIDTH: f32 = 1.5;

/// A slow, menacing turn, in radians per second. Only for show: they hurt the same at any angle.
const SPIN_SPEED: f32 = 0.6;

const RED_SPIKE_COLOR: Color = Color::srgb(0.92, 0.1, 0.14);
/// A darker heart, drawn on top, gives the star some depth.
const RED_CORE_COLOR: Color = Color::srgb(0.45, 0.02, 0.05);
const MAGENTA_SPIKE_COLOR: Color = Color::srgb(0.95, 0.15, 0.85);
const MAGENTA_CORE_COLOR: Color = Color::srgb(0.42, 0.03, 0.38);
const CORE_RADIUS: f32 = 0.6 * INNER_RADIUS;
/// Under the balls, so a ball touching them is drawn on top.
const SPIKES_Z: f32 = -0.2;
/// The core sits just above the star, in the star's local space.
const CORE_Z: f32 = 0.01;

pub struct SpikesPlugin;

impl Plugin for SpikesPlugin {
    fn build(&self, app: &mut App) {
        app.init_gizmo_group::<WellRingGizmos>()
            .add_systems(Startup, set_ring_line_width)
            .add_systems(OnEnter(GameState::GetReady), spawn_spikes)
            .add_systems(OnExit(GameState::Won), remove_spikes)
            .add_systems(OnExit(GameState::Lost), remove_spikes)
            .add_systems(
                Update,
                (
                    throw_balls_off_spikes.after(PhysicsStep).before(LoseLives),
                    spin_spikes,
                    pull_balls_into_gravity_wells.before(PhysicsStep),
                    draw_gravity_well_rings,
                    keep_spikes_in_place
                        .run_if(resource_changed::<Arena>)
                        .before(PhysicsStep),
                ),
            );
    }
}

/// A spiky star. Every ball that touches one loses a life and is thrown back out.
#[derive(Component)]
pub struct Spikes;

/// Spikes that also pull every ball toward themselves.
///
/// `gravity` sets how strong: at distance r (pixels) the well pulls with gravity / r² pixels per
/// second², the same for light and heavy balls, like real gravity. Level 8's well (5×10⁷):
///
/// | distance | pull  | |
/// |---------:|------:|-|
/// |     1000 |    50 | a drift, anywhere on the field |
/// |      300 |   560 | a bit under a turquoise ball's thrust (726) |
/// |      100 |  5000 | more than any thrust |
/// |       30 | 55000 | violent |
#[derive(Component)]
pub struct GravityWell {
    pub gravity: f32,
}

/// Where a level puts a spiky star.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub enum SpikesPlace {
    AboveMiddle,
    BelowMiddle,
    /// The corners are `CORNER_INSET` from both walls, wherever the walls are.
    BottomLeftCorner,
    TopRightCorner,
}

impl SpikesPlace {
    fn position(self, arena: &Arena) -> Vec2 {
        let corner_inset = Vec2::splat(CORNER_INSET);
        match self {
            SpikesPlace::AboveMiddle => ABOVE_MIDDLE_POSITION,
            SpikesPlace::BelowMiddle => BELOW_MIDDLE_POSITION,
            SpikesPlace::BottomLeftCorner => -arena.half_size + corner_inset,
            SpikesPlace::TopRightCorner => arena.half_size - corner_inset,
        }
    }
}

impl GravityWell {
    /// How hard the well pulls (pixels per second²) at `distance` from its center: inverse square.
    pub fn pull_at(&self, distance: f32) -> f32 {
        self.gravity / distance.max(MIN_PULL_DISTANCE).powi(2)
    }

    /// How close a ball with this thrust (`Thruster::max_acceleration`) can get and still escape:
    /// here the pull is exactly as strong as its thrust, and any closer it can't get out.
    pub fn point_of_no_return(&self, max_acceleration: f32) -> f32 {
        (self.gravity / max_acceleration).sqrt()
    }

    /// How densely the well's rings are drawn: one per doubling of the pull for a mild well, more
    /// for a stronger one (see `GRAVITY_FOR_ONE_RING_PER_DOUBLING`). Never fewer than one.
    fn rings_per_pull_doubling(&self) -> f32 {
        (self.gravity / GRAVITY_FOR_ONE_RING_PER_DOUBLING).max(1.0)
    }
}

/// The level's spikes, if it has any.
fn spawn_spikes(
    level: Res<Level>,
    arena: Res<Arena>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    let star = meshes.add(star_mesh(SPIKE_COUNT, INNER_RADIUS, OUTER_RADIUS));
    let core = meshes.add(Circle::new(CORE_RADIUS).mesh().resolution(32));

    // A spiky star of the given colors at `place`.
    let mut spikes = |place: SpikesPlace, spike_color: Color, core_color: Color| {
        (
            Spikes,
            place,
            Mesh2d(star.clone()),
            MeshMaterial2d(materials.add(spike_color)),
            Transform::from_translation(place.position(&arena).extend(SPIKES_Z)),
            children![(
                Mesh2d(core.clone()),
                MeshMaterial2d(materials.add(core_color)),
                Transform::from_xyz(0.0, 0.0, CORE_Z),
            )],
        )
    };

    let setup = level.setup();
    if let Some(place) = setup.red_shredder {
        commands.spawn(spikes(place, RED_SPIKE_COLOR, RED_CORE_COLOR));
    }
    for well in setup.gravity_wells {
        commands.spawn((
            spikes(well.place, MAGENTA_SPIKE_COLOR, MAGENTA_CORE_COLOR),
            GravityWell {
                gravity: well.gravity,
            },
        ));
    }
}

/// Spikes in a corner move with the walls when the window changes size.
fn keep_spikes_in_place(arena: Res<Arena>, mut spikes: Query<(&mut Transform, &SpikesPlace)>) {
    for (mut transform, place) in &mut spikes {
        let position = place.position(&arena);
        transform.translation = position.extend(transform.translation.z);
    }
}

/// The round is over: the next level brings its own spikes.
fn remove_spikes(spikes: Query<Entity, With<Spikes>>, mut commands: Commands) {
    for spikes in &spikes {
        commands.entity(spikes).despawn();
    }
}

/// A flat star: `points` tips at `outer_radius`, with dips at `inner_radius` between them.
/// Built as a fan of triangles around the center, which works because every point of a star can
/// see the center.
fn star_mesh(points: usize, inner_radius: f32, outer_radius: f32) -> Mesh {
    // Going around: tip, dip, tip, dip, ...
    let corner_count = points * 2;
    let corners: Vec<Vec2> = (0..corner_count)
        .map(|i| {
            let angle = i as f32 / corner_count as f32 * TAU;
            let radius = if i % 2 == 0 {
                outer_radius
            } else {
                inner_radius
            };
            Vec2::from_angle(angle) * radius
        })
        .collect();

    // The center first, then the corners.
    let mut positions = vec![[0.0, 0.0, 0.0]];
    positions.extend(corners.iter().map(|corner| [corner.x, corner.y, 0.0]));
    let vertex_count = positions.len();

    // One triangle from the center to each pair of neighboring corners, counterclockwise.
    let indices: Vec<u32> = (0..corner_count as u32)
        .flat_map(|i| [0, 1 + i, 1 + (i + 1) % corner_count as u32])
        .collect();

    // The 2D shader also expects normals and texture coordinates. Map the star onto the unit
    // square for the latter, like Bevy's own 2D shapes.
    let uvs: Vec<[f32; 2]> = positions
        .iter()
        .map(|[x, y, _]| {
            [
                0.5 + x / (2.0 * outer_radius),
                0.5 - y / (2.0 * outer_radius),
            ]
        })
        .collect();

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; vertex_count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// Spikes, never balls. The ball query below changes `Transform`, so Bevy needs to be told they
/// can't overlap.
type SpikesNotBall = (With<Spikes>, Without<Body>);

/// What throwing a ball off spikes needs: where it is and how it moves, its speed limit if it has
/// one (red balls), and whether it's the yellow ball.
type ThrowableBall = (
    Entity,
    &'static mut Transform,
    &'static mut Velocity,
    &'static Body,
    Option<&'static mut SpeedLimit>,
    Has<Player>,
);

/// Balls touching spikes are thrown back out, and it counts as a wall hit: one life. Enemies are
/// spewed out in a random direction by any spikes. The yellow ball bounces off the red shredder and
/// is punched out of a gravity well.
///
/// Checks the whole stretch each ball moved this frame, not just where it ended up: close to the
/// gravity well balls get so fast that they could otherwise skip right over the spikes.
fn throw_balls_off_spikes(
    time: Res<Time>,
    spikes: Query<(&Transform, Has<GravityWell>), SpikesNotBall>,
    mut balls: Query<ThrowableBall>,
    mut wall_hits: MessageWriter<WallHit>,
) {
    for (ball, mut ball_transform, mut velocity, body, mut speed_limit, is_player) in &mut balls {
        let ball_position = ball_transform.translation.truncate();
        // Where it was at the start of this frame's move (near enough: bounces may have changed
        // its velocity since).
        let previous_position = ball_position - velocity.0 * time.delta_secs();

        for (spikes_transform, is_gravity_well) in &spikes {
            let spikes_position = spikes_transform.translation.truncate();
            let Some(closest_on_path) =
                touch_on_path(previous_position, ball_position, body, spikes_position)
            else {
                continue;
            };

            let bounce = if !is_player {
                // Only for this flight: `end_knockout_flights` (in `smash.rs`) puts the usual limit back.
                if let Some(speed_limit) = &mut speed_limit {
                    speed_limit.0 = speed_limit.0.max(ENEMY_SPEW_SPEED);
                }
                let turn = MAX_SPEW_TURN * (2.0 * fastrand::f32() - 1.0);
                spew_out_enemy(closest_on_path, velocity.0, body, spikes_position, turn)
            } else if is_gravity_well {
                punch_out_of_well(closest_on_path, velocity.0, body, spikes_position)
            } else {
                bounce_off_spikes(closest_on_path, velocity.0, body, spikes_position)
            };
            ball_transform.translation = bounce.position.extend(ball_transform.translation.z);
            velocity.0 = bounce.velocity;
            if bounce.was_real_hit {
                wall_hits.write(WallHit { body: ball });
            }
        }
    }
}

/// If the stretch a ball moved this frame (from `previous_position` to `position`) touches the
/// spikes, the point on it that came closest to them.
fn touch_on_path(
    previous_position: Vec2,
    position: Vec2,
    body: &Body,
    spikes_position: Vec2,
) -> Option<Vec2> {
    let closest_on_path = closest_point_on_segment(previous_position, position, spikes_position);
    let touching = closest_on_path.distance(spikes_position) < body.radius + KILL_REACH;
    touching.then_some(closest_on_path)
}

/// Where a ball ends up after touching spikes and being thrown back out.
#[derive(Debug)]
struct Bounce {
    /// Just clear of the spikes, on the side it came from.
    position: Vec2,
    velocity: Vec2,
    /// `true` if it was moving into the spikes (costs a life, like a wall hit), not just resting
    /// against them or already moving away.
    was_real_hit: bool,
}

/// The ball touched the spikes at `closest_on_path` (see `touch_on_path`): back it out to just
/// clear of them, and bounce it off like off a wall, with its own bounciness.
fn bounce_off_spikes(
    closest_on_path: Vec2,
    velocity: Vec2,
    body: &Body,
    spikes_position: Vec2,
) -> Bounce {
    let away = away_from_spikes(closest_on_path, velocity, spikes_position);

    let mut bounced_velocity = velocity;
    let was_real_hit = hit_wall(&mut bounced_velocity, away, body);

    Bounce {
        position: spikes_position + away * (body.radius + KILL_REACH + BACK_OUT_MARGIN),
        velocity: bounced_velocity,
        was_real_hit,
    }
}

/// The yellow ball touched a gravity well's spikes at `closest_on_path`: back it out to just clear
/// of them, and punch it away at `WELL_PUNCH_SPEED`, keeping its sideways speed. Unlike
/// the shredder's bounce this doesn't depend on how fast it came in: falling in slowly must still
/// get it clear of the pull.
fn punch_out_of_well(
    closest_on_path: Vec2,
    velocity: Vec2,
    body: &Body,
    well_position: Vec2,
) -> Bounce {
    let away = away_from_spikes(closest_on_path, velocity, well_position);
    let speed_out = velocity.dot(away);
    let sideways_velocity = velocity - away * speed_out;

    Bounce {
        position: well_position + away * (body.radius + KILL_REACH + BACK_OUT_MARGIN),
        velocity: sideways_velocity + away * WELL_PUNCH_SPEED,
        // Like a wall: only falling in costs a life, not grazing them on the way out.
        was_real_hit: speed_out < 0.0,
    }
}

/// An enemy touched spikes at `closest_on_path`: back it out to just clear of them, and spew it out
/// at `ENEMY_SPEW_SPEED`, `turn` radians to the side of straight out. How it came in doesn't matter.
fn spew_out_enemy(
    closest_on_path: Vec2,
    velocity: Vec2,
    body: &Body,
    spikes_position: Vec2,
    turn: f32,
) -> Bounce {
    let away = away_from_spikes(closest_on_path, velocity, spikes_position);

    Bounce {
        position: spikes_position + away * (body.radius + KILL_REACH + BACK_OUT_MARGIN),
        velocity: Vec2::from_angle(turn).rotate(away) * ENEMY_SPEW_SPEED,
        // Like a wall: only moving in costs a life, not grazing them on the way out.
        was_real_hit: velocity.dot(away) < 0.0,
    }
}

/// Which way to throw a ball back out of spikes it touched: through where its path came closest.
/// Straight through the middle: back the way it came.
fn away_from_spikes(closest_on_path: Vec2, velocity: Vec2, spikes_position: Vec2) -> Vec2 {
    (closest_on_path - spikes_position)
        .try_normalize()
        .unwrap_or_else(|| -velocity.normalize_or(Vec2::Y))
}

/// Every ball speeds up toward every well. Runs before the physics step, so the pull counts in
/// this frame's move.
fn pull_balls_into_gravity_wells(
    time: Res<Time>,
    wells: Query<(&Transform, &GravityWell)>,
    mut balls: Query<(&Transform, &mut Velocity), With<Body>>,
) {
    let dt = time.delta_secs();

    for (well_transform, well) in &wells {
        let well_position = well_transform.translation.truncate();

        for (transform, mut velocity) in &mut balls {
            let toward_well = well_position - transform.translation.truncate();
            let pull = well.pull_at(toward_well.length());
            velocity.0 += toward_well.normalize_or_zero() * pull * dt;
        }
    }
}

/// The point on the line segment from `start` to `end` that is closest to `point`.
pub fn closest_point_on_segment(start: Vec2, end: Vec2, point: Vec2) -> Vec2 {
    let segment = end - start;
    let length_squared = segment.length_squared();
    if length_squared == 0.0 {
        return start;
    }

    let along = ((point - start).dot(segment) / length_squared).clamp(0.0, 1.0);
    start + segment * along
}

/// The well's rings get their own, thinner lines.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct WellRingGizmos;

fn set_ring_line_width(mut gizmo_settings: ResMut<GizmoConfigStore>) {
    let (config, _) = gizmo_settings.config_mut::<WellRingGizmos>();
    config.line.width = RING_LINE_WIDTH;
}

/// Rings around each well that creep slowly inward. Each is a contour of the pull, drawn brighter
/// where the pull is stronger: far out they're barely there, then they bunch up and light up fast
/// toward the middle, reaching full brightness at the yellow ball's point of no return.
///
/// Every ring moves: the outermost fades in and the innermost fades out, so the flow never jumps.
/// (A fixed ring at the point of no return used to flash brighter whenever a ring crossed it.)
fn draw_gravity_well_rings(
    time: Res<Time>,
    wells: Query<(&Transform, &GravityWell)>,
    mut gizmos: Gizmos<WellRingGizmos>,
) {
    for (transform, well) in &wells {
        let center = transform.translation.truncate();
        let rings_per_doubling = well.rings_per_pull_doubling();
        let rings_inside = (RING_DOUBLINGS_INSIDE_POINT_OF_NO_RETURN * rings_per_doubling).round();
        let rings_outside =
            (RING_DOUBLINGS_OUTSIDE_POINT_OF_NO_RETURN * rings_per_doubling).round();
        // How far each ring has crept toward where the next one in was, from 0 to 1.
        let creep = (time.elapsed_secs() * rings_per_doubling / SECONDS_PER_RING_DOUBLING).fract();

        for ring in 0..(rings_inside + rings_outside) as usize {
            // How many ring spacings out from the point of no return: negative inside it.
            let rings_out = (ring + 1) as f32 - rings_inside - creep;
            let pull_share = 2.0_f32.powf(-rings_out / rings_per_doubling);
            let radius = well.point_of_no_return(player::ACCELERATION * pull_share);
            let brightness = pull_share.min(1.0);
            // The outermost ring fades in on its first step and the innermost fades out on its
            // last, so none pops in or out.
            let fade_in = (rings_outside - rings_out).min(1.0);
            let fade_out = (rings_out + rings_inside).min(1.0);

            gizmos
                .circle_2d(
                    center,
                    radius,
                    RING_COLOR.with_alpha(RING_MAX_ALPHA * brightness * fade_in * fade_out),
                )
                // Big rings need more segments to look round.
                .resolution(96);
        }
    }
}

fn spin_spikes(time: Res<Time>, mut spikes: Query<&mut Transform, With<Spikes>>) {
    for mut transform in &mut spikes {
        transform.rotate_z(SPIN_SPEED * time.delta_secs());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WELL: GravityWell = GravityWell { gravity: 5.0e7 };

    /// The yellow ball's size and bounciness, without its drag (the bounce doesn't use it).
    const YELLOW: Body = Body {
        radius: 18.0,
        mass: 3.6,
        drag: 0.0,
        bounciness: 0.75,
    };
    const SPIKES_AT: Vec2 = Vec2::new(0.0, 220.0);
    /// The yellow ball touches the spikes when its center is closer than this.
    const TOUCHING: f32 = 18.0 + KILL_REACH;
    /// Where a ball thrown back out of them ends up.
    const BACKED_OUT: f32 = TOUCHING + BACK_OUT_MARGIN;
    /// How far a ball moves in one frame at 144 frames per second, at 1400 pixels per second.
    const STEP_AT_TOP_SPEED: f32 = 1400.0 / 144.0;

    #[test]
    fn flying_straight_into_the_shredder_throws_the_ball_back_like_a_wall() {
        let velocity = Vec2::new(0.0, 1400.0);
        let position = SPIKES_AT - Vec2::new(0.0, TOUCHING - 5.0);
        let previous = position - Vec2::new(0.0, STEP_AT_TOP_SPEED);

        let touch = touch_on_path(previous, position, &YELLOW, SPIKES_AT).expect("it touches");
        let bounce = bounce_off_spikes(touch, velocity, &YELLOW, SPIKES_AT);

        assert!(bounce.was_real_hit);
        // Back down at its bounciness times the speed it came in with.
        assert!((bounce.velocity - Vec2::new(0.0, -1400.0 * 0.75)).length() < 0.01);
        // Backed out to just clear of them, below the spikes.
        assert!((bounce.position - (SPIKES_AT - Vec2::new(0.0, BACKED_OUT))).length() < 0.01);
    }

    #[test]
    fn a_ball_punched_out_of_the_well_is_not_touching_it_next_frame() {
        // Falling straight in, punched out; next frame its path starts where it was put.
        let touch = SPIKES_AT + Vec2::new(0.0, TOUCHING - 1.0);
        let punch = punch_out_of_well(touch, Vec2::new(0.0, -800.0), &YELLOW, SPIKES_AT);
        let next_position = punch.position + punch.velocity / 144.0;

        assert_eq!(
            touch_on_path(punch.position, next_position, &YELLOW, SPIKES_AT),
            None
        );
    }

    #[test]
    fn passing_well_clear_of_the_spikes_is_no_touch() {
        // Moving right, 100 pixels below them.
        let position = SPIKES_AT - Vec2::new(0.0, 100.0);
        let previous = position - Vec2::new(STEP_AT_TOP_SPEED, 0.0);

        assert_eq!(touch_on_path(previous, position, &YELLOW, SPIKES_AT), None);
    }

    #[test]
    fn a_ball_fast_enough_to_skip_over_the_spikes_in_one_frame_still_touches_them() {
        // One frame takes it from 100 pixels below the spikes to 100 above: neither end touches.
        let previous = SPIKES_AT - Vec2::new(0.0, 100.0);
        let position = SPIKES_AT + Vec2::new(0.0, 100.0);

        let touch = touch_on_path(previous, position, &YELLOW, SPIKES_AT).expect("it touches");
        let bounce = bounce_off_spikes(touch, Vec2::new(0.0, 14400.0), &YELLOW, SPIKES_AT);

        // The path ran right through the middle: thrown back the way it came.
        assert!(bounce.was_real_hit);
        assert!(bounce.velocity.y < 0.0, "velocity {}", bounce.velocity);
        assert!(
            bounce.position.y < SPIKES_AT.y,
            "position {}",
            bounce.position
        );
    }

    #[test]
    fn touching_the_spikes_while_moving_away_costs_no_life() {
        // Just inside their reach below them, but already heading down, away from them.
        let velocity = Vec2::new(0.0, -300.0);
        let position = SPIKES_AT - Vec2::new(0.0, TOUCHING - 2.0);
        let previous = position + Vec2::new(0.0, 2.0);

        let touch = touch_on_path(previous, position, &YELLOW, SPIKES_AT).expect("it touches");
        let bounce = bounce_off_spikes(touch, velocity, &YELLOW, SPIKES_AT);

        assert!(!bounce.was_real_hit);
        assert_eq!(bounce.velocity, velocity);
    }

    #[test]
    fn falling_into_the_well_punches_the_ball_out_at_full_speed() {
        // Drifting slowly straight down into the well: still punched out hard, for one life.
        let velocity = Vec2::new(0.0, -200.0);
        let position = SPIKES_AT + Vec2::new(0.0, TOUCHING - 1.0);

        let touch = touch_on_path(position, position, &YELLOW, SPIKES_AT).expect("it touches");
        let punch = punch_out_of_well(touch, velocity, &YELLOW, SPIKES_AT);

        assert!(punch.was_real_hit);
        assert!((punch.velocity - Vec2::new(0.0, WELL_PUNCH_SPEED)).length() < 0.01);
        // Backed out to just clear of it, above the well.
        assert!((punch.position - (SPIKES_AT + Vec2::new(0.0, BACKED_OUT))).length() < 0.01);
    }

    #[test]
    fn a_glancing_touch_on_the_well_keeps_the_sideways_speed() {
        // Moving up and to the right, it clips the well's left side.
        let velocity = Vec2::new(1000.0, 1000.0);
        let touch = SPIKES_AT - Vec2::new(TOUCHING - 1.0, 0.0);
        let punch = punch_out_of_well(touch, velocity, &YELLOW, SPIKES_AT);

        assert!(punch.was_real_hit);
        assert!((punch.velocity - Vec2::new(-WELL_PUNCH_SPEED, 1000.0)).length() < 0.01);
    }

    #[test]
    fn an_enemy_is_spewed_out_to_either_side_and_clear_of_the_spikes() {
        let touch = SPIKES_AT + Vec2::new(0.0, TOUCHING - 1.0);
        let falling_in = Vec2::new(0.0, -200.0);

        for turn in [-MAX_SPEW_TURN, 0.0, MAX_SPEW_TURN] {
            let spew = spew_out_enemy(touch, falling_in, &YELLOW, SPIKES_AT, turn);

            assert!(spew.was_real_hit);
            assert!((spew.velocity.length() - ENEMY_SPEW_SPEED).abs() < 0.1);
            assert!((Vec2::Y.angle_to(spew.velocity) - turn).abs() < 1e-3);
            // Even at the widest turn it isn't touching them again next frame.
            let next_position = spew.position + spew.velocity / 144.0;
            assert_eq!(
                touch_on_path(spew.position, next_position, &YELLOW, SPIKES_AT),
                None
            );
        }
    }

    #[test]
    fn a_spewed_out_red_ball_escapes_the_strongest_well() {
        // Red balls start deepest in the pull. Coasting straight out (the hardest way: a turned
        // spew gets further), at a low frame rate, with a red ball's drag.
        let dt = 1.0 / 60.0;
        let red_drag = 2.5_f32;
        let mut distance = 12.0 + KILL_REACH + BACK_OUT_MARGIN;
        let mut speed_out = ENEMY_SPEW_SPEED;

        while speed_out > 0.0 {
            speed_out -= WELL.pull_at(distance) * dt;
            speed_out *= (-red_drag * dt).exp();
            distance += speed_out * dt;
        }

        // Far outside its point of no return (~125 pixels), so it can hold its own again.
        assert!(distance > 500.0, "only got {distance} pixels out");
    }

    #[test]
    fn grazing_the_well_on_the_way_out_costs_no_life() {
        let velocity = Vec2::new(0.0, 500.0);
        let touch = SPIKES_AT + Vec2::new(0.0, TOUCHING - 1.0);
        let punch = punch_out_of_well(touch, velocity, &YELLOW, SPIKES_AT);

        assert!(!punch.was_real_hit);
    }

    #[test]
    fn a_glancing_hit_keeps_the_sideways_speed() {
        // Moving up and to the right, it clips the spikes' left side. The contact points straight
        // left, so only the rightward part of its velocity bounces.
        let velocity = Vec2::new(1000.0, 1000.0);
        let touch = SPIKES_AT - Vec2::new(TOUCHING - 1.0, 0.0);
        let bounce = bounce_off_spikes(touch, velocity, &YELLOW, SPIKES_AT);

        // Pushed back left at bounciness × its speed into them; upward speed untouched.
        assert!(bounce.was_real_hit);
        assert!((bounce.velocity.x - -1000.0 * 0.75).abs() < 0.01);
        assert!((bounce.velocity.y - 1000.0).abs() < 0.01);
    }

    #[test]
    fn the_pull_follows_the_inverse_square_law() {
        // Twice as far, a quarter of the pull.
        let ratio = WELL.pull_at(200.0) / WELL.pull_at(400.0);
        assert!((ratio - 4.0).abs() < 1e-3, "ratio {ratio}");
        // Felt anywhere on the field.
        assert!(WELL.pull_at(2000.0) > 0.0);
        // Finite even right at the center.
        assert!(WELL.pull_at(0.0).is_finite());
    }

    #[test]
    fn at_the_point_of_no_return_the_pull_matches_the_thrust() {
        let turquoise_thrust = 726.0;
        let pull = WELL.pull_at(WELL.point_of_no_return(turquoise_thrust));
        assert!((pull - turquoise_thrust).abs() < 0.1, "pull {pull}");
    }

    #[test]
    fn a_stronger_well_has_denser_rings() {
        let mild = GravityWell { gravity: 2.0e7 };
        let intense = GravityWell { gravity: 5.0e7 };
        let weak = GravityWell { gravity: 1.0e7 };
        assert_eq!(mild.rings_per_pull_doubling(), 1.0);
        assert_eq!(intense.rings_per_pull_doubling(), 2.5);
        // Never sparser than one ring per doubling.
        assert_eq!(weak.rings_per_pull_doubling(), 1.0);
    }
}
