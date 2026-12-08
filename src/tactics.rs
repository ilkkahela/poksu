//! Tactics: how enemies in thinking caps (see `thinking_caps.rs`) plan their moves.
//!
//! A regular enemy just charges the yellow ball from the middle side (see `adversary.rs`). A
//! thinking cap plans instead, every frame:
//! 1. It predicts where the yellow ball will be over the next `STEPS` × `STEP_SECONDS` (thrust and
//!    drag, as in `physics.rs`). At first the player is expected to keep steering the way it does
//!    now; further ahead, to keep to its usual routes, as far as it has any there (the enemies
//!    remember how the player moves: see `player_habits.rs`).
//! 2. It predicts where every other enemy will be. It knows how the regular ones think (they head
//!    for `adversary::attack_point`), and what the thinking caps that planned before it are up to.
//! 3. Along the yellow ball's predicted path, it looks for the earliest moment it can really be
//!    there, with its own thrust and drag: the most realistic way to cut the player off. When the
//!    yellow ball moves fast, it meets it head-on, from a spot far enough ahead to build up speed:
//!    that knocks the player right off its course. Otherwise (and when the player is heading into
//!    danger anyway), it hits from the side away from the yellow ball's nearest danger (a wall or
//!    spikes), to drive the player into it. And when the yellow ball comes zooming by close, so
//!    there's no time for any of that, it charges it straight from where it is.
//! 4. A spot another enemy will be at by then is taken: two red balls that meet pop apart, and a
//!    red ball that runs into a heavy one is flung away. So it comes in slanted, or from the side,
//!    or further along the player's path. The thinking cap closest to the yellow ball plans first,
//!    and each of the others plans around those before it: together they come at the player from
//!    several sides, or wait where it's heading.
//! 5. On its final run, close in, it aims a little to the side the player usually dodges to, and
//!    punches: a burst of thrust, all in (see `punch.rs`).
//! 6. If it can't reach the yellow ball in time, it lies in wait on one of the player's usual
//!    routes, facing the way the player comes along it, for a head-on hit. With no route known
//!    yet, it heads for where the yellow ball will be at the end of the plan. If no spot is safe
//!    and free, it charges like a regular enemy.
//!
//! The plan only says where to head (`ThinkingCap::target`, and whether to wait there).
//! `chase_player` still steers it around walls, spikes, wells and the other enemies (except while
//! it punches).
//!
//! That's a thinking cap's usual mindset. Now and then it's in another for a while (see
//! `mindsets.rs`): countering, it reads the yellow ball by the curve it's making instead of by its
//! habits (step 1), and it doesn't lie in wait (step 6); bluffing, it doesn't plan at all.

use bevy::prelude::*;

use crate::adversary::{self, Adversary, RedBall, attack_point};
use crate::arena::Arena;
use crate::mindsets::Mindset;
use crate::physics::{Body, Steering, Thruster, Velocity};
use crate::player::Player;
use crate::player_habits::{self, PlayerHabits, RouteSection};
use crate::punch::Punch;
use crate::smash::Dazed;
use crate::spikes::{self, GravityWell, Spikes, closest_point_on_segment};
use crate::thinking_caps::ThinkingCap;

/// Thinking caps plan this many steps ahead,
const STEPS: usize = 12;
/// each this many seconds long: 1.2 s in all. From a standstill, a red ball gets about 870 px in
/// that time, a green one 370 px, a turquoise one 220 px.
const STEP_SECONDS: f32 = 0.1;

/// The yellow ball is zooming when it goes at least this fast (pixels per second). Then a
/// thinking cap would rather meet it head-on (the user asked for it): that disrupts its course the
/// most. And if it comes by close,
const ZOOMING_SPEED: f32 = 400.0;
/// within this many seconds, it charges it straight from where it is, from any side (the user
/// asked for that too: they used to swerve away, to line up for a better hit they never made in
/// time). A red ball covers about 300 px from a standstill in that time.
const CHARGE_WITHIN_SECONDS: f32 = 0.6;
/// But not when it's heading into its nearest danger anyway, within 60° (this is the cosine): then
/// a hit from behind drives it in.
const INTO_DANGER: f32 = 0.5;
/// To meet the yellow ball head-on, a thinking cap lines up this many pixels ahead of it, to have
/// room to build up speed: a red ball gets from a standstill to about 730 px/s over it.
const RUN_UP_DISTANCE: f32 = 200.0;
/// Other ways to come at the yellow ball, as turns (radians) away from straight toward its nearest
/// danger, best first: straight, slanted by 35°, then from the side, 75° off. Two red balls that
/// hit the yellow ball 75° apart don't get in each other's way (see `ELBOW_ROOM`).
const APPROACH_TURNS: [f32; 5] = [0.0, 0.6, -0.6, 1.3, -1.3];
/// A spot is taken if another enemy will be closer to it than touching distance plus this (pixels).
const ELBOW_ROOM: f32 = 10.0;
/// Within this angle (radians, about 57°) of the way the hit should go, a ball goes straight for
/// the contact spot. From further round, it lines up behind the spot first.
const STRAIGHT_IN_ANGLE: f32 = 1.0;
/// Going round the yellow ball to line up, a ball passes it this many pixels clear of touching.
const PASSING_ROOM: f32 = 25.0;

/// How sure a thinking cap is that the player will do what it usually does somewhere: fully sure
/// where its usual velocity is this fast (pixels per second), the mark of a firm habit.
const SURE_HABIT_SPEED: f32 = 900.0;
/// At first the yellow ball is expected to steer the way it does now; over this many seconds,
/// its habits take over.
const HABIT_TAKEOVER_SECONDS: f32 = 0.6;
/// On its final run at the yellow ball, a thinking cap punches once it's this close (pixels
/// between the edges) and closing in,
const PUNCH_RANGE: f32 = 150.0;
/// and from `player_habits::DODGE_WATCH_DISTANCE` on, it aims this many pixels to the side the
/// player usually dodges to (times how set the player is in that habit).
const DODGE_LEAD: f32 = 40.0;
/// Thinking caps lie in wait at least this many pixels from each other.
const AMBUSH_SPACING: f32 = 200.0;
/// Thinking caps line up and lie in wait at least this many pixels clear of the walls: a ball
/// heading for a spot right at a wall runs into it (and close to one, a run-up is cut short anyway).
const WALL_CLEARANCE: f32 = 80.0;
/// Where to lie in wait: a route section this many pixels further away has to have been twice as
/// busy to be worth the trip.
const AMBUSH_TRAVEL_SCALE: f32 = 500.0;
/// Lying in wait, a ball eases to rest at its spot as if on a spring of this frequency (radians per
/// second), critically damped so it doesn't overshoot: once near, it settles in about 0.7 s.
const SETTLE_FREQUENCY: f32 = 6.0;

pub struct TacticsPlugin;

impl Plugin for TacticsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, plan_moves.before(adversary::chase_player));
    }
}

/// Steering (length up to 1) that brings a ball with this thrust and drag to rest at `spot`, as if
/// on a spring (see `SETTLE_FREQUENCY`). Far away, that's full thrust toward it.
pub fn settle_at(
    position: Vec2,
    velocity: Vec2,
    spot: Vec2,
    max_acceleration: f32,
    drag: f32,
) -> Vec2 {
    let spring = (spot - position) * SETTLE_FREQUENCY.powi(2);
    let damping = -velocity * 2.0 * SETTLE_FREQUENCY;
    // The thrust also has to make up for what drag takes, or the spring would be overdamped.
    let wanted_acceleration = spring + damping + velocity * drag;
    (wanted_acceleration / max_acceleration).clamp_length_max(1.0)
}

/// A ball as planning sees it: where it is, how it moves, and how it can move.
#[derive(Clone, Copy, Debug)]
struct Mover {
    position: Vec2,
    velocity: Vec2,
    radius: f32,
    drag: f32,
    max_acceleration: f32,
}

impl Mover {
    fn new(transform: &Transform, velocity: &Velocity, body: &Body, thruster: &Thruster) -> Self {
        Mover {
            position: transform.translation.truncate(),
            velocity: velocity.0,
            radius: body.radius,
            drag: body.drag,
            max_acceleration: thruster.max_acceleration,
        }
    }

    /// The same ball `seconds` later, thrusting with `acceleration` all the while. Drag pulls its
    /// velocity exponentially toward the top velocity for that thrust (`acceleration / drag`):
    /// the physics' motion, worked out exactly instead of frame by frame.
    fn advanced(mut self, acceleration: Vec2, seconds: f32) -> Self {
        let top_velocity = acceleration / self.drag;
        let fade = (-self.drag * seconds).exp();
        self.position +=
            top_velocity * seconds + (self.velocity - top_velocity) * (1.0 - fade) / self.drag;
        self.velocity = top_velocity + (self.velocity - top_velocity) * fade;
        self
    }

    /// Full thrust toward `point`.
    fn thrust_toward(&self, point: Vec2) -> Vec2 {
        (point - self.position).normalize_or_zero() * self.max_acceleration
    }
}

/// Where a ball will be at the end of each planning step.
type Path = [Vec2; STEPS];

/// Another enemy's predicted path, and its size.
struct Forecast {
    path: Path,
    radius: f32,
}

/// Where a ball will be if it thrusts with `thrust_at(step, ball)` during each step.
fn predict(mut ball: Mover, mut thrust_at: impl FnMut(usize, &Mover) -> Vec2) -> Path {
    std::array::from_fn(|step| {
        let acceleration = thrust_at(step, &ball);
        ball = ball.advanced(acceleration, STEP_SECONDS);
        ball.position
    })
}

/// Where the yellow ball will be, and how fast it will go, at the end of each step.
struct PlayerForecast {
    positions: Path,
    velocities: Path,
}

/// Where the yellow ball will be, if the player steers it as `steering_at(seconds_ahead,
/// position)` expects. It stops at the walls (it would bounce and lose a life, but that's close
/// enough).
fn predict_player(
    player: Mover,
    steering_at: impl Fn(f32, Vec2) -> Vec2,
    arena: &Arena,
) -> PlayerForecast {
    let inside = (arena.half_size - Vec2::splat(player.radius)).max(Vec2::ZERO);
    let mut ball = player;
    let mut forecast = PlayerForecast {
        positions: [Vec2::ZERO; STEPS],
        velocities: [Vec2::ZERO; STEPS],
    };
    for step in 0..STEPS {
        let seconds_ahead = step as f32 * STEP_SECONDS;
        let direction = steering_at(seconds_ahead, ball.position);
        ball = ball.advanced(direction * ball.max_acceleration, STEP_SECONDS);
        ball.position = ball.position.clamp(-inside, inside);
        forecast.positions[step] = ball.position;
        forecast.velocities[step] = ball.velocity;
    }
    forecast
}

/// How a thinking cap usually expects the player to steer: at first the way it does now
/// (`steering`), and over `HABIT_TAKEOVER_SECONDS` more and more the way it usually moves where it
/// is by then, as far as it has a habit there (`usual_velocity_at` a position: see `PlayerHabits`).
fn steering_by_habit(
    steering: Vec2,
    usual_velocity_at: impl Fn(Vec2) -> Vec2,
) -> impl Fn(f32, Vec2) -> Vec2 {
    move |seconds_ahead, position| {
        let habit = usual_velocity_at(position);
        let sureness = (habit.length() / SURE_HABIT_SPEED).min(1.0)
            * (seconds_ahead / HABIT_TAKEOVER_SECONDS).min(1.0);
        steering.lerp(habit.normalize_or_zero(), sureness)
    }
}

/// How a countering thinking cap expects the player to steer: on round the curve it's making, its
/// `steering` turning as fast as the yellow ball's heading does now (`turn_rate`, radians per
/// second; see `PlayerHabits::turn_rate`).
fn steering_round_the_curve(steering: Vec2, turn_rate: f32) -> impl Fn(f32, Vec2) -> Vec2 {
    move |seconds_ahead, _| Rot2::radians(turn_rate * seconds_ahead) * steering
}

/// How a thinking cap reads the yellow ball: where it will be, which way its nearest danger is at
/// each step of the way, and its usual routes (to lie in wait on).
struct PlayerReading {
    forecast: PlayerForecast,
    toward_danger: Path,
    route_sections: Vec<RouteSection>,
}

impl PlayerReading {
    fn new(
        forecast: PlayerForecast,
        route_sections: Vec<RouteSection>,
        arena: &Arena,
        spikes: &[Vec2],
    ) -> Self {
        let toward_danger = forecast
            .positions
            .map(|position| toward_nearest_danger(position, arena, spikes));
        PlayerReading {
            forecast,
            toward_danger,
            route_sections,
        }
    }
}

/// Where a regular enemy will be: at each step it heads for its attack point on the yellow ball,
/// as `adversary::attack_point` makes it. A dazed one can't steer, it just coasts.
fn predict_regular(enemy: Mover, dazed: bool, player_path: &Path) -> Path {
    predict(enemy, |step, ball| {
        if dazed {
            Vec2::ZERO
        } else {
            ball.thrust_toward(attack_point(ball.position, player_path[step]))
        }
    })
}

/// Where a thinking cap will be if it heads for `target` all the way.
fn predict_heading_for(me: Mover, target: Vec2) -> Path {
    predict(me, |_, ball| ball.thrust_toward(target))
}

/// Where a thinking cap will be if it lies in wait at `spot` (see `settle_at`).
fn predict_settling_at(me: Mover, spot: Vec2) -> Path {
    predict(me, |_, ball| {
        settle_at(
            ball.position,
            ball.velocity,
            spot,
            ball.max_acceleration,
            ball.drag,
        ) * ball.max_acceleration
    })
}

/// Which way the yellow ball's nearest danger is from `position`: a wall, or spikes (touching
/// either costs it a life).
fn toward_nearest_danger(position: Vec2, arena: &Arena, spikes: &[Vec2]) -> Vec2 {
    let half_size = arena.half_size;
    let walls = [
        (Vec2::X, half_size.x - position.x),
        (Vec2::NEG_X, half_size.x + position.x),
        (Vec2::Y, half_size.y - position.y),
        (Vec2::NEG_Y, half_size.y + position.y),
    ];
    // How far it is to the reach of each spikes, like to the face of each wall.
    let spikes = spikes.iter().map(|&spikes_position| {
        (
            (spikes_position - position).normalize_or_zero(),
            position.distance(spikes_position) - spikes::KILL_REACH,
        )
    });

    walls
        .into_iter()
        .chain(spikes)
        .min_by(|(_, distance_a), (_, distance_b)| distance_a.total_cmp(distance_b))
        .map_or(Vec2::ZERO, |(direction, _)| direction)
}

/// One way to hit the yellow ball: be at `contact` (touching it), moving along `approach`, the
/// way the hit will push it. From the wrong side, line up `line_up_distance` behind the contact
/// spot first.
struct Strike {
    contact: Vec2,
    approach: Vec2,
    line_up_distance: f32,
}

/// How to get to a strike: the point to head for now, about how far it is all the way, and
/// whether it's the final run, straight at the contact spot.
struct Route {
    head_for: Vec2,
    length: f32,
    straight_in: bool,
}

/// What a thinking cap does now.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Move {
    /// Go for a strike, heading for `head_for` now. `straight_in`: on its final run (it may punch).
    Strike { head_for: Vec2, straight_in: bool },
    /// The yellow ball is out of reach: lie in wait at `spot`, on one of the player's routes.
    Ambush { spot: Vec2 },
    /// The yellow ball is out of reach, and none of its routes is known: head for where it will be
    /// at the end of the plan.
    Pursue { head_for: Vec2 },
}

impl Move {
    fn target(self) -> Vec2 {
        match self {
            Move::Strike { head_for, .. } | Move::Pursue { head_for } => head_for,
            Move::Ambush { spot } => spot,
        }
    }
}

/// One thinking cap making its plan, and everything it keeps in mind.
struct Planner<'a> {
    me: Mover,
    player_now: Vec2,
    player_radius: f32,
    player: &'a PlayerForecast,
    /// Which way the yellow ball's nearest danger is, at each step of its path.
    toward_danger: &'a Path,
    /// Spikes, and how close (center to center) this ball lets itself come to each.
    no_go_zones: Vec<(Vec2, f32)>,
    arena: &'a Arena,
    /// Where the other enemies will be.
    others: &'a [Forecast],
    /// The player's usual routes (see `PlayerHabits`),
    route_sections: &'a [RouteSection],
    /// and where other thinking caps already lie in wait on them.
    claimed_ambushes: &'a [Vec2],
    /// Which way the player usually dodges (see `PlayerHabits::dodge_side`).
    dodge_side: f32,
}

impl Planner<'_> {
    /// What to do now: go for the earliest strike it can make in time, the best way it can make
    /// then. If it can't make any within the plan, lie in wait on the player's route, or else head
    /// for where the player will be by then. `None` if no strike is safe and free.
    fn plan(&self) -> Option<Move> {
        let mut pursuit = None;
        for step in 0..STEPS {
            let mut best_way = None;
            for route in self.strikes_at(step).map(|strike| self.route_to(&strike)) {
                if self.can_cover(&route, seconds_to_end_of(step)) {
                    return Some(Move::Strike {
                        head_for: route.head_for,
                        straight_in: route.straight_in,
                    });
                }
                best_way.get_or_insert(route.head_for);
            }
            if let Some(head_for) = best_way {
                pursuit = Some(Move::Pursue { head_for });
            }
        }

        // Chasing a faster ball is hopeless: better to wait where it usually comes by.
        self.ambush_spot()
            .map(|spot| Move::Ambush { spot })
            .or(pursuit)
    }

    /// Every safe, free way to hit the yellow ball at the end of `step`, best first: head-on when
    /// it's zooming, then as straight toward its nearest danger as possible, and last, when it's
    /// zooming by soon (`CHARGE_WITHIN_SECONDS`), a charge straight from where this ball is.
    fn strikes_at(&self, step: usize) -> impl Iterator<Item = Strike> + '_ {
        let player_at = self.player.positions[step];
        let velocity = self.player.velocities[step];
        let toward_danger = self.toward_danger[step];
        let touching_distance = self.me.radius + self.player_radius;

        let heading = velocity.normalize_or_zero();
        let zooming = velocity.length() >= ZOOMING_SPEED;
        let heading_into_danger = heading.dot(toward_danger) >= INTO_DANGER;
        let head_on = (zooming && !heading_into_danger).then_some((-heading, RUN_UP_DISTANCE));
        let toward_the_danger = APPROACH_TURNS.into_iter().map(move |turn| {
            let approach = Rot2::radians(turn) * toward_danger;
            (approach, adversary::LINE_UP_DISTANCE)
        });
        // Coming straight from here, it's always behind the contact spot: no lining up.
        let charge = (zooming && seconds_to_end_of(step) <= CHARGE_WITHIN_SECONDS)
            .then(|| ((player_at - self.me.position).normalize_or_zero(), 0.0));

        head_on
            .into_iter()
            .chain(toward_the_danger)
            .chain(charge)
            .map(move |(approach, line_up_distance)| Strike {
                contact: player_at - approach * touching_distance,
                approach,
                line_up_distance,
            })
            .filter(move |strike| {
                self.is_safe(strike.contact) && !self.is_taken(strike.contact, step)
            })
    }

    /// Inside the arena, and clear of every spikes' danger zone.
    fn is_safe(&self, spot: Vec2) -> bool {
        let inside = self.arena.half_size - Vec2::splat(self.me.radius);
        let in_arena = spot.abs().cmple(inside).all();
        in_arena
            && self
                .no_go_zones
                .iter()
                .all(|&(center, distance)| spot.distance(center) >= distance)
    }

    /// Will another enemy be (nearly) at `spot` at the end of `step`?
    fn is_taken(&self, spot: Vec2, step: usize) -> bool {
        self.others.iter().any(|other| {
            spot.distance(other.path[step]) < self.me.radius + other.radius + ELBOW_ROOM
        })
    }

    fn route_to(&self, strike: &Strike) -> Route {
        let from_contact = self.me.position - strike.contact;
        let distance = from_contact.length();

        // Behind the contact spot, as seen from where the hit should go: straight in.
        if from_contact.dot(-strike.approach) >= distance * STRAIGHT_IN_ANGLE.cos() {
            return Route {
                head_for: strike.contact + self.dodge_lead(strike, distance),
                length: distance,
                straight_in: true,
            };
        }

        // Otherwise, line up behind it first (clear of the walls): hitting the yellow ball from here
        // would push it the wrong way. And go round the ball, not through it.
        let inside = self.arena.half_size - Vec2::splat(self.me.radius + WALL_CLEARANCE);
        let line_up =
            (strike.contact - strike.approach * strike.line_up_distance).clamp(-inside, inside);
        Route {
            head_for: self.around_the_player(line_up),
            length: self.me.position.distance(line_up) + line_up.distance(strike.contact),
            straight_in: false,
        }
    }

    /// Close in (`distance` from the contact spot), aim a little to the side the player usually
    /// dodges to (see `PlayerHabits::dodge_side`).
    fn dodge_lead(&self, strike: &Strike, distance: f32) -> Vec2 {
        if distance > player_habits::DODGE_WATCH_DISTANCE {
            return Vec2::ZERO;
        }
        // `perp` turns counterclockwise: to the left, seen from this ball on its way in.
        strike.approach.perp() * self.dodge_side * DODGE_LEAD
    }

    /// `point`, or if the straight way there passes too close to the yellow ball, a spot beside
    /// the ball to pass it by.
    fn around_the_player(&self, point: Vec2) -> Vec2 {
        let clearance = self.me.radius + self.player_radius + PASSING_ROOM;
        let closest = closest_point_on_segment(self.me.position, point, self.player_now);
        let offset = closest - self.player_now;
        if offset.length() >= clearance {
            return point;
        }

        // Right through its middle: pass it on the left.
        let side = offset
            .try_normalize()
            .unwrap_or_else(|| (point - self.me.position).perp().normalize_or(Vec2::Y));
        self.player_now + side * clearance
    }

    /// Can it get all the way along `route` within `seconds`, at full thrust? Only its speed
    /// toward where it heads helps.
    fn can_cover(&self, route: &Route, seconds: f32) -> bool {
        let direction = (route.head_for - self.me.position).normalize_or_zero();
        let later = self
            .me
            .advanced(direction * self.me.max_acceleration, seconds);
        (later.position - self.me.position).dot(direction) >= route.length
    }

    /// Where to lie in wait: `RUN_UP_DISTANCE` along one of the player's routes from the middle of
    /// a section, so the yellow ball comes along it straight at this ball, with room for a run-up.
    /// Busy sections and nearby ones first. Never where another thinking cap already waits, nor
    /// anywhere unsafe or close to a wall.
    fn ambush_spot(&self) -> Option<Vec2> {
        let worth = |section: &RouteSection, spot: Vec2| {
            section.seconds_spent / (1.0 + self.me.position.distance(spot) / AMBUSH_TRAVEL_SCALE)
        };
        let inside = self.arena.half_size - Vec2::splat(self.me.radius + WALL_CLEARANCE);
        let is_good_spot = |spot: Vec2| {
            spot.abs().cmple(inside).all()
                && self.is_safe(spot)
                && self
                    .claimed_ambushes
                    .iter()
                    .all(|claimed| claimed.distance(spot) >= AMBUSH_SPACING)
        };

        self.route_sections
            .iter()
            .map(|section| {
                let along_the_route = section.usual_velocity.normalize_or_zero();
                (section, section.middle + along_the_route * RUN_UP_DISTANCE)
            })
            .filter(|&(_, spot)| is_good_spot(spot))
            .max_by(|&(a, spot_a), &(b, spot_b)| worth(a, spot_a).total_cmp(&worth(b, spot_b)))
            .map(|(_, spot)| spot)
    }
}

/// How long from now until the end of planning step `step`.
fn seconds_to_end_of(step: usize) -> f32 {
    (step + 1) as f32 * STEP_SECONDS
}

/// Close enough to the yellow ball to punch (`PUNCH_RANGE`), and closing in.
fn is_ready_to_punch(me: &Mover, yellow: &Mover) -> bool {
    let offset = yellow.position - me.position;
    let gap = offset.length() - me.radius - yellow.radius;
    let closing_speed = (me.velocity - yellow.velocity).dot(offset.normalize_or_zero());
    gap <= PUNCH_RANGE && closing_speed > 0.0
}

/// What planning reads about each enemy: whether it's red (for its caution near spikes), dazed
/// (it can't steer), and punching or cooling down from a punch. Whether it wears a thinking cap,
/// and what it has in mind, comes from the cap itself.
type Enemy = (
    Entity,
    &'static Transform,
    &'static Velocity,
    &'static Body,
    &'static Thruster,
    Has<RedBall>,
    Has<Dazed>,
    Has<Punch>,
);
/// What planning reads about the yellow ball.
type YellowBall = (
    &'static Transform,
    &'static Velocity,
    &'static Body,
    &'static Thruster,
    &'static Steering,
);

/// Every thinking cap makes its plan (see the top of this file).
#[allow(clippy::too_many_arguments)]
pub fn plan_moves(
    arena: Res<Arena>,
    habits: Res<PlayerHabits>,
    player: Option<Single<YellowBall, With<Player>>>,
    spikes: Query<(&Transform, Option<&GravityWell>), With<Spikes>>,
    enemies: Query<Enemy, With<Adversary>>,
    mut thinking_caps: Query<&mut ThinkingCap>,
    mut commands: Commands,
) {
    // No player, nothing to plan: `chase_player` keeps everyone where they are.
    let Some(player) = player else {
        return;
    };
    let (transform, velocity, body, thruster, steering) = player.into_inner();
    let yellow = Mover::new(transform, velocity, body, thruster);
    let spikes_positions: Vec<Vec2> = spikes
        .iter()
        .map(|(transform, _)| transform.translation.truncate())
        .collect();

    // Two ways to read the yellow ball: by its habits (the usual way), and by the curve it's
    // making now (countering thinking caps: see `mindsets.rs`). Countering ones go by what it
    // does now, so they don't lie in wait on its routes.
    let usual_velocity_at = |position| habits.usual_velocity_at(position, &arena);
    let by_habits = PlayerReading::new(
        predict_player(
            yellow,
            steering_by_habit(steering.0, usual_velocity_at),
            &arena,
        ),
        habits.route_sections(&arena),
        &arena,
        &spikes_positions,
    );
    let by_its_curve = PlayerReading::new(
        predict_player(
            yellow,
            steering_round_the_curve(steering.0, habits.turn_rate),
            &arena,
        ),
        Vec::new(),
        &arena,
        &spikes_positions,
    );
    let player_path = &by_habits.forecast.positions;

    // Whoever doesn't plan is predicted first: the regular enemies, dazed thinking caps (they
    // can't steer either), and bluffing ones (they dart about: see `mindsets.rs`).
    let mut forecasts = Vec::new();
    let mut planners = Vec::new();
    for (entity, transform, velocity, body, thruster, is_red, dazed, punching) in &enemies {
        let mover = Mover::new(transform, velocity, body, thruster);
        let thinking_cap = thinking_caps.get(entity).ok().filter(|_| !dazed);
        let path = match thinking_cap.map(|cap| (cap.mind.mindset, cap.target)) {
            Some((Mindset::Bluffing, Some(dart_spot))) => predict_settling_at(mover, dart_spot),
            Some((mindset, _)) if mindset != Mindset::Bluffing => {
                planners.push((entity, mover, body, thruster, is_red, punching, mindset));
                continue;
            }
            _ => predict_regular(mover, dazed, player_path),
        };
        forecasts.push(Forecast {
            path,
            radius: mover.radius,
        });
    }

    // The thinking cap closest to the yellow ball plans first, and each of the others around the
    // ones before it.
    planners.sort_by(|(_, a, ..), (_, b, ..)| {
        let distance_a = a.position.distance_squared(yellow.position);
        let distance_b = b.position.distance_squared(yellow.position);
        distance_a.total_cmp(&distance_b)
    });
    let mut claimed_ambushes = Vec::new();
    for (entity, me, body, thruster, is_red, punching, mindset) in planners {
        let no_go_zones = spikes
            .iter()
            .map(|(transform, well)| {
                let distance = adversary::spikes_danger_distance(well, body, thruster, is_red);
                (transform.translation.truncate(), distance)
            })
            .collect();
        let reading = match mindset {
            Mindset::Countering => &by_its_curve,
            _ => &by_habits,
        };
        let plan = Planner {
            me,
            player_now: yellow.position,
            player_radius: yellow.radius,
            player: &reading.forecast,
            toward_danger: &reading.toward_danger,
            no_go_zones,
            arena: &arena,
            others: &forecasts,
            route_sections: &reading.route_sections,
            claimed_ambushes: &claimed_ambushes,
            dodge_side: habits.dodge_side,
        }
        .plan();

        // What it's up to, for the ones planning after it.
        let path = match plan {
            Some(Move::Ambush { spot }) => {
                claimed_ambushes.push(spot);
                predict_settling_at(me, spot)
            }
            Some(plan) => predict_heading_for(me, plan.target()),
            None => predict_regular(me, false, player_path),
        };
        forecasts.push(Forecast {
            path,
            radius: me.radius,
        });

        // On its final run, close in: punch (unless it just did).
        if let Some(Move::Strike {
            straight_in: true, ..
        }) = plan
            && !punching
            && is_ready_to_punch(&me, &yellow)
        {
            commands
                .entity(entity)
                .insert(Punch::new(thruster.max_acceleration));
        }

        if let Ok(mut thinking_cap) = thinking_caps.get_mut(entity) {
            thinking_cap.target = plan.map(Move::target);
            thinking_cap.waits = matches!(plan, Some(Move::Ambush { .. }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARENA: Arena = Arena {
        half_size: Vec2::new(800.0, 450.0),
    };
    const PLAYER_RADIUS: f32 = 18.0;

    /// A red ball at `position`, standing still.
    fn red_ball_at(position: Vec2) -> Mover {
        Mover {
            position,
            velocity: Vec2::ZERO,
            radius: 12.0,
            drag: 2.5,
            max_acceleration: 2640.0,
        }
    }

    /// The yellow ball at `position`, moving at `velocity`.
    fn yellow_ball(position: Vec2, velocity: Vec2) -> Mover {
        Mover {
            position,
            velocity,
            radius: PLAYER_RADIUS,
            drag: crate::player::DRAG,
            max_acceleration: crate::player::ACCELERATION,
        }
    }

    /// What else a red ball keeps in mind besides the yellow ball: other enemies, the player's
    /// habits, and other thinking caps' ambushes.
    #[derive(Default)]
    struct Surroundings<'a> {
        others: &'a [Forecast],
        usual_velocity: Vec2,
        route_sections: &'a [RouteSection],
        claimed_ambushes: &'a [Vec2],
        dodge_side: f32,
    }

    /// The plan of a red ball at `me`, with the yellow ball as given, steering `steering`, on an
    /// arena without spikes.
    fn plan_with(me: Vec2, yellow: Mover, steering: Vec2, around: Surroundings) -> Option<Move> {
        let steering_at = steering_by_habit(steering, |_| around.usual_velocity);
        let player = predict_player(yellow, steering_at, &ARENA);
        let toward_danger = player
            .positions
            .map(|position| toward_nearest_danger(position, &ARENA, &[]));
        Planner {
            me: red_ball_at(me),
            player_now: yellow.position,
            player_radius: PLAYER_RADIUS,
            player: &player,
            toward_danger: &toward_danger,
            no_go_zones: Vec::new(),
            arena: &ARENA,
            others: around.others,
            route_sections: around.route_sections,
            claimed_ambushes: around.claimed_ambushes,
            dodge_side: around.dodge_side,
        }
        .plan()
    }

    /// Where a red ball at `me` heads, with nothing else around and no habits known.
    fn target(me: Vec2, yellow: Mover, steering: Vec2) -> Vec2 {
        plan_with(me, yellow, steering, Surroundings::default())
            .unwrap()
            .target()
    }

    #[test]
    fn worked_out_motion_matches_the_physics_frame_by_frame() {
        let start = yellow_ball(Vec2::ZERO, Vec2::new(-500.0, 300.0));
        let acceleration = Vec2::new(crate::player::ACCELERATION, 0.0);

        // As `physics.rs` does it, at 1000 frames a second.
        let (mut position, mut velocity) = (start.position, start.velocity);
        let dt = 0.001;
        for _ in 0..1000 {
            velocity += acceleration * dt;
            velocity *= (-start.drag * dt).exp();
            position += velocity * dt;
        }

        let worked_out = start.advanced(acceleration, 1.0);
        assert!(
            worked_out.position.distance(position) < 2.0,
            "{worked_out:?} vs {position}"
        );
        assert!(
            worked_out.velocity.distance(velocity) < 2.0,
            "{worked_out:?} vs {velocity}"
        );
    }

    #[test]
    fn the_nearest_danger_is_the_closest_wall_or_spikes() {
        let spikes = [Vec2::new(0.0, 220.0)];
        // Near the right wall.
        assert_eq!(
            toward_nearest_danger(Vec2::new(700.0, 0.0), &ARENA, &spikes),
            Vec2::X
        );
        // Just below the spikes: they're closer than any wall.
        assert_eq!(
            toward_nearest_danger(Vec2::new(0.0, 120.0), &ARENA, &spikes),
            Vec2::Y
        );
    }

    #[test]
    fn a_thinking_cap_heads_for_where_the_yellow_ball_is_going() {
        // The yellow ball races up the middle; a red ball waits to its right.
        let yellow = yellow_ball(Vec2::new(0.0, -200.0), Vec2::new(0.0, 1000.0));
        let target = target(Vec2::new(400.0, 0.0), yellow, Vec2::Y);
        // Not at the ball (a regular enemy would go for (0, -200)): up ahead of it.
        assert!(target.y > 0.0, "target {target}");
    }

    #[test]
    fn it_hits_the_yellow_ball_toward_its_nearest_wall() {
        // The yellow ball sits near the right wall; a red ball comes from the middle.
        let yellow = yellow_ball(Vec2::new(600.0, 0.0), Vec2::ZERO);
        let target = target(Vec2::ZERO, yellow, Vec2::ZERO);
        // Straight in from the left, to touch the yellow ball there and push it right.
        assert!(
            target.distance(Vec2::new(600.0 - 30.0, 0.0)) < 1.0,
            "target {target}"
        );
    }

    #[test]
    fn from_the_wrong_side_it_goes_round_the_yellow_ball_to_line_up() {
        // Between the yellow ball and the wall it should be pushed into.
        let yellow = yellow_ball(Vec2::new(600.0, 0.0), Vec2::ZERO);
        let target = target(Vec2::new(680.0, 0.0), yellow, Vec2::ZERO);
        // Not through the yellow ball (it isn't zooming, so no charge either): beside it, well clear.
        assert!(target.y.abs() > 30.0, "target {target}");
        assert!(target.distance(yellow.position) > 30.0, "target {target}");
    }

    #[test]
    fn it_leaves_a_spot_another_enemy_takes_and_comes_from_the_side() {
        let yellow = yellow_ball(Vec2::new(600.0, 0.0), Vec2::ZERO);
        // Another red ball will sit right where the straight hit would come from.
        let colleague = Forecast {
            path: [Vec2::new(570.0, 0.0); STEPS],
            radius: 12.0,
        };
        let around = Surroundings {
            others: &[colleague],
            ..default()
        };
        let target = plan_with(Vec2::ZERO, yellow, Vec2::ZERO, around)
            .unwrap()
            .target();
        assert!(target.y.abs() > 20.0, "target {target}");
    }

    #[test]
    fn a_fast_yellow_ball_is_met_head_on() {
        // The yellow ball races right along the middle; a red ball waits ahead of it, off its line.
        let yellow = yellow_ball(Vec2::new(-400.0, 0.0), Vec2::new(1000.0, 0.0));
        let target = target(Vec2::new(300.0, 100.0), yellow, Vec2::X);
        // It goes for the spot right in front of the yellow ball, on its line, to hit it head-on.
        assert!(target.y.abs() < 5.0, "target {target}");
        assert!(target.x > -300.0 && target.x < 300.0, "target {target}");
    }

    #[test]
    fn heading_into_a_wall_the_yellow_ball_is_hit_from_behind_instead() {
        // The yellow ball races toward the right wall; a red ball follows it.
        let yellow = yellow_ball(Vec2::new(500.0, 0.0), Vec2::new(1000.0, 0.0));
        let target = target(Vec2::ZERO, yellow, Vec2::X);
        // Behind it, on its line: a hit from there drives it into the wall.
        assert!(target.x > 600.0, "target {target}");
        assert!(target.y.abs() < 5.0, "target {target}");
    }

    #[test]
    fn the_yellow_ball_is_expected_to_keep_to_its_routes() {
        // Standing still, but where it usually races upward.
        let yellow = yellow_ball(Vec2::ZERO, Vec2::ZERO);
        let racing_upward = steering_by_habit(Vec2::ZERO, |_| Vec2::new(0.0, 1000.0));
        let path = predict_player(yellow, racing_upward, &ARENA);
        assert!(path.positions[STEPS - 1].y > 100.0, "{:?}", path.positions);
        // With no habit there, it stays put.
        let path = predict_player(
            yellow,
            steering_by_habit(Vec2::ZERO, |_| Vec2::ZERO),
            &ARENA,
        );
        assert_eq!(path.positions[STEPS - 1], Vec2::ZERO);
    }

    #[test]
    fn countering_it_expects_the_yellow_ball_to_keep_making_its_curve() {
        // Racing right along the middle, turning left (counterclockwise) at 2 radians a second.
        let yellow = yellow_ball(Vec2::ZERO, Vec2::new(1000.0, 0.0));
        let path = predict_player(yellow, steering_round_the_curve(Vec2::X, 2.0), &ARENA);
        let end = path.positions[STEPS - 1];
        assert!(end.y > 200.0, "ends at {end}");
        // Heading up by then: its steering turned 2.2 radians, and the ball lags a little behind.
        let heading = path.velocities[STEPS - 1].to_angle();
        assert!(heading > 1.3, "{:?}", path.velocities);
        // Not turning: straight on.
        let path = predict_player(yellow, steering_round_the_curve(Vec2::X, 0.0), &ARENA);
        assert!(
            path.positions[STEPS - 1].y.abs() < 1.0,
            "{:?}",
            path.positions
        );
    }

    #[test]
    fn a_yellow_ball_zooming_by_close_is_charged() {
        // The yellow ball races right along the middle; a red ball stands 200 px above its line,
        // too close to get ahead of it for a head-on hit.
        let yellow = yellow_ball(Vec2::new(-600.0, 0.0), Vec2::new(1200.0, 0.0));
        let plan = plan_with(
            Vec2::new(0.0, 200.0),
            yellow,
            Vec2::X,
            Surroundings::default(),
        );
        // It charges straight down at the yellow ball's line as it comes by, not off after it to
        // line up a better hit near the far wall.
        let Some(Move::Strike {
            head_for,
            straight_in: true,
        }) = plan
        else {
            panic!("{plan:?}");
        };
        assert!(head_for.x.abs() < 100.0, "heads for {head_for}");
        assert!(head_for.y < 60.0, "heads for {head_for}");
    }

    #[test]
    fn out_of_reach_it_lies_in_wait_on_the_players_route() {
        // The yellow ball is far away in the top right; it usually races right through the middle.
        let yellow = yellow_ball(Vec2::new(700.0, 400.0), Vec2::ZERO);
        let route = [RouteSection {
            middle: Vec2::ZERO,
            usual_velocity: Vec2::new(1000.0, 0.0),
            seconds_spent: 2.0,
        }];
        let around = Surroundings {
            route_sections: &route,
            ..default()
        };
        let plan = plan_with(Vec2::new(-700.0, -400.0), yellow, Vec2::ZERO, around);
        // Further along the route than the middle, so the yellow ball comes at it head-on.
        assert_eq!(
            plan,
            Some(Move::Ambush {
                spot: Vec2::new(RUN_UP_DISTANCE, 0.0)
            })
        );

        // Another thinking cap already waits there: nothing else to do but chase.
        let around = Surroundings {
            route_sections: &route,
            claimed_ambushes: &[Vec2::new(RUN_UP_DISTANCE, 0.0)],
            ..default()
        };
        let plan = plan_with(Vec2::new(-700.0, -400.0), yellow, Vec2::ZERO, around);
        assert!(matches!(plan, Some(Move::Pursue { .. })), "{plan:?}");
    }

    #[test]
    fn close_in_it_aims_where_the_player_usually_dodges() {
        // The yellow ball sits near the right wall; a red ball comes straight at it from the left.
        let yellow = yellow_ball(Vec2::new(600.0, 0.0), Vec2::ZERO);
        // The player usually swerves to the enemy's left: up, seen from this red ball.
        let around = Surroundings {
            dodge_side: 1.0,
            ..default()
        };
        let plan = plan_with(Vec2::new(480.0, 0.0), yellow, Vec2::ZERO, around).unwrap();
        assert!(plan.target().y > 30.0, "{plan:?}");
        assert!(
            matches!(
                plan,
                Move::Strike {
                    straight_in: true,
                    ..
                }
            ),
            "{plan:?}"
        );
    }

    #[test]
    fn it_punches_only_close_in_and_closing() {
        let yellow = yellow_ball(Vec2::ZERO, Vec2::ZERO);
        let coming_at_it = |x: f32| Mover {
            velocity: Vec2::new(-500.0, 0.0),
            ..red_ball_at(Vec2::new(x, 0.0))
        };
        assert!(is_ready_to_punch(&coming_at_it(100.0), &yellow));
        assert!(!is_ready_to_punch(&coming_at_it(400.0), &yellow));
        // Close, but moving away.
        let leaving = Mover {
            velocity: Vec2::new(500.0, 0.0),
            ..red_ball_at(Vec2::new(100.0, 0.0))
        };
        assert!(!is_ready_to_punch(&leaving, &yellow));
    }

    #[test]
    fn lying_in_wait_it_comes_to_rest_at_its_spot() {
        // At the spot and still: no thrust.
        assert_eq!(
            settle_at(Vec2::ZERO, Vec2::ZERO, Vec2::ZERO, 2640.0, 2.5),
            Vec2::ZERO
        );
        // Far away: full thrust toward it.
        let far = settle_at(Vec2::ZERO, Vec2::ZERO, Vec2::new(500.0, 0.0), 2640.0, 2.5);
        assert!(far.x > 0.99, "steering {far}");
        // A ball settling at its spot ends up there, nearly still.
        let path = predict_settling_at(red_ball_at(Vec2::ZERO), Vec2::new(150.0, 0.0));
        assert!(
            path[STEPS - 1].distance(Vec2::new(150.0, 0.0)) < 15.0,
            "{path:?}"
        );
    }

    #[test]
    fn regular_enemies_are_expected_to_charge() {
        // A red ball on the middle side of a yellow ball near the right wall charges straight at it.
        let path = predict_regular(
            red_ball_at(Vec2::ZERO),
            false,
            &[Vec2::new(600.0, 0.0); STEPS],
        );
        assert!(path[STEPS - 1].x > 300.0, "ends at {}", path[STEPS - 1]);
        assert!(path[STEPS - 1].y.abs() < 1.0, "ends at {}", path[STEPS - 1]);
        // Unless it's dazed: then it stays put.
        let dazed = predict_regular(
            red_ball_at(Vec2::ZERO),
            true,
            &[Vec2::new(600.0, 0.0); STEPS],
        );
        assert_eq!(dazed[STEPS - 1], Vec2::ZERO);
    }
}
