//! What the enemies remember about how the player moves. The thinking caps build their
//! counterstrategies on it (see `tactics.rs`).
//!
//! Two habits, learned from what the yellow ball does:
//! - **Routes**: where it goes, and which way it usually moves there. The arena is split into a
//!   coarse grid, and each cell remembers how long the yellow ball spent in it lately, and its
//!   usual velocity there. A player who keeps taking the same way round leaves a steady current
//!   in every cell along it; one that wanders, or goes back and forth, leaves weak, mixed ones.
//!   Older visits fade. The counter: thinking caps expect the yellow ball to keep to its routes,
//!   and lie in wait on them, facing the way it comes, to hit it head-on.
//! - **Dodges**: which way it swerves when an enemy charges at it. The counter: a thinking cap
//!   closing in aims a little to that side.
//!
//! And one thing that isn't a habit, but what the yellow ball is doing right now:
//! - **Turning**: how fast its heading turns, over the last moment: the curve it's making. A
//!   thinking cap in a countering mood (see `mindsets.rs`) expects it to keep curving that way.
//!
//! Routes are forgotten when a level starts (its layout is different). The dodge habit is kept
//! for the whole game: that's the player's own style.

use bevy::prelude::*;

use crate::adversary::Adversary;
use crate::arena::Arena;
use crate::game::GameState;
use crate::physics::{Body, PhysicsStep, Steering, Velocity};
use crate::player::Player;

/// The arena is split into this many columns and rows of cells: 200 × 180 px in a 1600 × 900 arena.
const COLUMNS: usize = 8;
const ROWS: usize = 5;
/// How long time spent in a cell is remembered: it fades to about a third every this many seconds.
const ROUTE_MEMORY_SECONDS: f32 = 20.0;
/// A cell's usual velocity follows the yellow ball's velocity while it's in the cell, about this
/// many seconds behind. Crossing a cell takes about 0.2 s, so a few passes the same way make a
/// habit, and a few the other way undo it.
const CURRENT_MEMORY_SECONDS: f32 = 0.5;
/// A cell is part of a route once the yellow ball has spent at least this long in it lately
/// (seconds, fading: two passes at full speed; three, the first threshold tried, took a looping
/// player about 10 s to show),
const MIN_ROUTE_SECONDS: f32 = 0.4;
/// with a usual velocity at least this fast (pixels per second): it mostly goes one way there.
const MIN_ROUTE_SPEED: f32 = 300.0;

/// An enemy is charging at the yellow ball when it's closer than this (pixels, edge to edge),
pub const DODGE_WATCH_DISTANCE: f32 = 250.0;
/// and closing in faster than this (pixels per second).
const CHARGE_SPEED: f32 = 400.0;
/// The dodge habit follows what the player does under a charge, about this many seconds (of
/// being charged at) behind.
const DODGE_MEMORY_SECONDS: f32 = 3.0;

/// The yellow ball's heading only counts as turning while it goes at least this fast (pixels per
/// second): a slow ball's heading swings about with every nudge.
const MIN_TURNING_SPEED: f32 = 200.0;
/// Steering hardly ever turns the yellow ball faster than this (radians per second: full thrust
/// sideways turns it 2.5 at top speed, 5 at half of it). A faster turn is a bounce or a hit, not
/// a curve: it counts as this much.
const MAX_TURN_RATE: f32 = 6.0;
/// The turn rate follows how fast the yellow ball's heading turns, about this many seconds behind:
/// long enough to smooth out a keyboard's jumps between eight directions.
const TURN_MEMORY_SECONDS: f32 = 0.4;

pub struct PlayerHabitsPlugin;

impl Plugin for PlayerHabitsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PlayerHabits>()
            .add_systems(OnEnter(GameState::Playing), forget_routes)
            .add_systems(
                Update,
                (remember_routes, remember_dodges, remember_turns)
                    .after(PhysicsStep)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

/// How the player usually moves (see the top of this file).
#[derive(Resource, Default)]
pub struct PlayerHabits {
    cells: [[Cell; COLUMNS]; ROWS],
    /// Which way the yellow ball usually swerves when an enemy charges at it, as the enemy sees
    /// it: from -1 (always to the enemy's right) through 0 (no habit) to 1 (always to its left).
    pub dodge_side: f32,
    /// How fast the yellow ball's heading turns lately, in radians per second (counterclockwise
    /// positive, 0 going straight): the curve it's making.
    pub turn_rate: f32,
    /// Its velocity last frame, to tell how far it turned since.
    last_velocity: Vec2,
}

/// What one cell of the grid remembers.
#[derive(Clone, Copy, Default)]
struct Cell {
    /// How long the yellow ball was in it lately, in seconds (older time counts less).
    seconds_spent: f32,
    /// Its usual velocity in the cell lately.
    usual_velocity: Vec2,
}

/// A piece of one of the yellow ball's routes: the middle of a cell it often crosses, and the way
/// it usually moves there.
#[derive(Clone, Copy, Debug)]
pub struct RouteSection {
    pub middle: Vec2,
    pub usual_velocity: Vec2,
    /// How long it was there lately: busier sections are surer bets.
    pub seconds_spent: f32,
}

impl PlayerHabits {
    /// The yellow ball's usual velocity around `position`, if that's on one of its routes; zero if
    /// it has no habit there.
    pub fn usual_velocity_at(&self, position: Vec2, arena: &Arena) -> Vec2 {
        let (row, column) = cell_at(position, arena);
        let cell = &self.cells[row][column];
        if is_on_a_route(cell) {
            cell.usual_velocity
        } else {
            Vec2::ZERO
        }
    }

    /// Every piece of the yellow ball's routes.
    pub fn route_sections(&self, arena: &Arena) -> Vec<RouteSection> {
        let mut sections = Vec::new();
        for (row, cells) in self.cells.iter().enumerate() {
            for (column, cell) in cells.iter().enumerate() {
                if is_on_a_route(cell) {
                    sections.push(RouteSection {
                        middle: middle_of_cell(row, column, arena),
                        usual_velocity: cell.usual_velocity,
                        seconds_spent: cell.seconds_spent,
                    });
                }
            }
        }
        sections
    }

    /// The yellow ball spent `seconds` at `position`, moving at `velocity`.
    fn remember_route(&mut self, position: Vec2, velocity: Vec2, arena: &Arena, seconds: f32) {
        let fade = (-seconds / ROUTE_MEMORY_SECONDS).exp();
        for cell in self.cells.iter_mut().flatten() {
            cell.seconds_spent *= fade;
        }

        let (row, column) = cell_at(position, arena);
        let cell = &mut self.cells[row][column];
        cell.seconds_spent += seconds;
        let follow = 1.0 - (-seconds / CURRENT_MEMORY_SECONDS).exp();
        cell.usual_velocity += (velocity - cell.usual_velocity) * follow;
    }

    /// For `seconds` of being charged at, the player steered this much to the charging enemy's
    /// left (-1 to 1: negative is to its right).
    fn remember_dodge(&mut self, sideways_steering: f32, seconds: f32) {
        let follow = 1.0 - (-seconds / DODGE_MEMORY_SECONDS).exp();
        self.dodge_side += (sideways_steering - self.dodge_side) * follow;
    }

    /// `seconds` after last time, the yellow ball moves at `velocity`: how fast did its heading turn?
    fn remember_turn(&mut self, velocity: Vec2, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        let is_moving = |velocity: Vec2| velocity.length() >= MIN_TURNING_SPEED;
        let turn_rate = if is_moving(velocity) && is_moving(self.last_velocity) {
            let turn = self.last_velocity.angle_to(velocity);
            (turn / seconds).clamp(-MAX_TURN_RATE, MAX_TURN_RATE)
        } else {
            0.0
        };

        let follow = 1.0 - (-seconds / TURN_MEMORY_SECONDS).exp();
        self.turn_rate += (turn_rate - self.turn_rate) * follow;
        self.last_velocity = velocity;
    }
}

fn is_on_a_route(cell: &Cell) -> bool {
    cell.seconds_spent >= MIN_ROUTE_SECONDS && cell.usual_velocity.length() >= MIN_ROUTE_SPEED
}

/// The row and column of the cell `position` is in. The grid covers the arena whatever its size.
fn cell_at(position: Vec2, arena: &Arena) -> (usize, usize) {
    let half_size = arena.half_size.max(Vec2::ONE);
    // From 0 at the bottom left corner to just under 1 at the top right.
    let fraction = ((position / half_size + 1.0) / 2.0).clamp(Vec2::ZERO, Vec2::splat(0.999));
    (
        (fraction.y * ROWS as f32) as usize,
        (fraction.x * COLUMNS as f32) as usize,
    )
}

fn middle_of_cell(row: usize, column: usize, arena: &Arena) -> Vec2 {
    let fraction = Vec2::new(
        (column as f32 + 0.5) / COLUMNS as f32,
        (row as f32 + 0.5) / ROWS as f32,
    );
    (fraction * 2.0 - 1.0) * arena.half_size
}

/// A new level: the old routes don't fit its layout.
fn forget_routes(mut habits: ResMut<PlayerHabits>) {
    habits.cells = default();
}

fn remember_routes(
    time: Res<Time>,
    arena: Res<Arena>,
    mut habits: ResMut<PlayerHabits>,
    player: Option<Single<(&Transform, &Velocity), With<Player>>>,
) {
    let Some(player) = player else {
        return;
    };
    let (transform, velocity) = player.into_inner();
    habits.remember_route(
        transform.translation.truncate(),
        velocity.0,
        &arena,
        time.delta_secs(),
    );
}

fn remember_turns(
    time: Res<Time>,
    mut habits: ResMut<PlayerHabits>,
    player: Option<Single<&Velocity, With<Player>>>,
) {
    if let Some(velocity) = player {
        habits.remember_turn(velocity.0, time.delta_secs());
    }
}

/// What dodge watching reads about the yellow ball: where it is, how it moves, its size, and how
/// the player steers it.
type SteeredBall = (
    &'static Transform,
    &'static Velocity,
    &'static Body,
    &'static Steering,
);

/// While an enemy charges at the yellow ball, notes which way the player steers: to the side,
/// as the enemy fastest closing in sees it.
fn remember_dodges(
    time: Res<Time>,
    mut habits: ResMut<PlayerHabits>,
    player: Option<Single<SteeredBall, With<Player>>>,
    enemies: Query<(&Transform, &Velocity, &Body), With<Adversary>>,
) {
    let Some(player) = player else {
        return;
    };
    let (transform, velocity, body, steering) = player.into_inner();
    let position = transform.translation.truncate();

    let fastest_charge = enemies
        .iter()
        .filter_map(|(enemy_transform, enemy_velocity, enemy_body)| {
            let offset = position - enemy_transform.translation.truncate();
            let gap = offset.length() - body.radius - enemy_body.radius;
            let charge_direction = offset.normalize_or_zero();
            let closing_speed = (enemy_velocity.0 - velocity.0).dot(charge_direction);
            (gap < DODGE_WATCH_DISTANCE && closing_speed > CHARGE_SPEED)
                .then_some((charge_direction, closing_speed))
        })
        .max_by(|(_, speed_a), (_, speed_b)| speed_a.total_cmp(speed_b));

    if let Some((charge_direction, _)) = fastest_charge {
        // `perp` turns counterclockwise: to the left, seen from the enemy charging that way.
        let sideways_steering = steering.0.dot(charge_direction.perp());
        habits.remember_dodge(sideways_steering, time.delta_secs());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARENA: Arena = Arena {
        half_size: Vec2::new(800.0, 450.0),
    };
    const FRAME_SECONDS: f32 = 0.01;

    /// The yellow ball drives from `from` to `to` at `speed`.
    fn drive(habits: &mut PlayerHabits, from: Vec2, to: Vec2, speed: f32) {
        let velocity = (to - from).normalize() * speed;
        let frames = (from.distance(to) / speed / FRAME_SECONDS) as usize;
        for frame in 0..frames {
            let position = from + velocity * frame as f32 * FRAME_SECONDS;
            habits.remember_route(position, velocity, &ARENA, FRAME_SECONDS);
        }
    }

    #[test]
    fn a_loop_the_player_keeps_taking_becomes_a_route() {
        let mut habits = PlayerHabits::default();
        // Round and round: right along the bottom, left along the top.
        for _ in 0..4 {
            drive(
                &mut habits,
                Vec2::new(-600.0, -300.0),
                Vec2::new(600.0, -300.0),
                1000.0,
            );
            drive(
                &mut habits,
                Vec2::new(600.0, 300.0),
                Vec2::new(-600.0, 300.0),
                1000.0,
            );
        }

        assert!(habits.usual_velocity_at(Vec2::new(0.0, -300.0), &ARENA).x > 500.0);
        assert!(habits.usual_velocity_at(Vec2::new(0.0, 300.0), &ARENA).x < -500.0);
        // Nothing in between: it never went there.
        assert_eq!(habits.usual_velocity_at(Vec2::ZERO, &ARENA), Vec2::ZERO);
        assert!(!habits.route_sections(&ARENA).is_empty());
    }

    #[test]
    fn going_back_and_forth_is_no_route() {
        let mut habits = PlayerHabits::default();
        for _ in 0..4 {
            drive(
                &mut habits,
                Vec2::new(-600.0, 0.0),
                Vec2::new(600.0, 0.0),
                1000.0,
            );
            drive(
                &mut habits,
                Vec2::new(600.0, 0.0),
                Vec2::new(-600.0, 0.0),
                1000.0,
            );
        }
        // Mixed currents cancel out (the ends, where it turns, may still look one-way).
        assert_eq!(habits.usual_velocity_at(Vec2::ZERO, &ARENA), Vec2::ZERO);
    }

    #[test]
    fn the_dodge_habit_follows_the_players_swerves() {
        let mut habits = PlayerHabits::default();
        // Two seconds of charges, swerving to the enemy's left every time.
        for _ in 0..200 {
            habits.remember_dodge(1.0, FRAME_SECONDS);
        }
        assert!(habits.dodge_side > 0.4, "dodge side {}", habits.dodge_side);
        // Then the player changes its ways.
        for _ in 0..600 {
            habits.remember_dodge(-1.0, FRAME_SECONDS);
        }
        assert!(habits.dodge_side < -0.4, "dodge side {}", habits.dodge_side);
    }

    #[test]
    fn the_turn_rate_follows_the_curve_the_yellow_ball_makes() {
        let mut habits = PlayerHabits::default();
        // Two seconds round a circle, counterclockwise: 1000 px/s on a 400 px radius is 2.5
        // radians a second.
        let turn_rate = 1000.0 / 400.0;
        for frame in 0..200 {
            let heading = frame as f32 * FRAME_SECONDS * turn_rate;
            habits.remember_turn(Vec2::from_angle(heading) * 1000.0, FRAME_SECONDS);
        }
        assert!(
            (habits.turn_rate - turn_rate).abs() < 0.1,
            "turn rate {}",
            habits.turn_rate
        );

        // Then straight on, after a bounce off a wall: the bounce is no curve.
        habits.remember_turn(Vec2::new(-1000.0, 0.0), FRAME_SECONDS);
        for _ in 0..200 {
            habits.remember_turn(Vec2::new(1000.0, 0.0), FRAME_SECONDS);
        }
        assert!(
            habits.turn_rate.abs() < 0.1,
            "turn rate {}",
            habits.turn_rate
        );
    }
}
