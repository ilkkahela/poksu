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
//!    that knocks the player right off its course. Slanted, if that bounces the yellow ball toward
//!    its nearest danger (a wall or spikes). Otherwise (and when the player is heading into danger
//!    anyway), it hits from the side away from that danger, to drive the player into it. And when
//!    the yellow ball comes zooming by close, so there's no time for any of that, it charges it
//!    straight from where it is.
//!
//!    But first: when the yellow ball is charging at this very ball, it meets it head-on. It
//!    lines up just beside the yellow ball's path, so the hit slants and bounces the yellow ball
//!    toward its nearest danger, and charges at it along the path.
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
//! 7. On guard duty (see `guards.rs`), it doesn't hunt the yellow ball: it stands between the
//!    yellow ball and the powerup it guards, a little way out from the powerup, sliding round to
//!    stay in the way. It still meets a yellow ball that charges at it (step 3), and when the
//!    yellow ball comes close to the powerup, it strikes, to throw it away from the powerup
//!    (instead of toward its danger).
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
use crate::powerups::Powerup;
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
/// A head-on hit can come in at a slant, so the bounce throws the yellow ball sideways, toward its
/// nearest danger (the user asked for the bounce to be at the player's inconvenience). The slants
/// tried, in radians away from straight back the way it came: up to about 50°. Any more and the
/// hit gets too glancing to count on: at 50° the balls' centers pass about 23 px apart (red and
/// yellow), less than a red ball's diameter.
const HEAD_ON_SLANTS: [f32; 7] = [0.0, 0.3, -0.3, 0.6, -0.6, 0.9, -0.9];
/// The yellow ball is charging at a thinking cap when its path runs into it, or nearly: within this
/// many pixels of touching (the player may aim a little off). Then it comes out to meet it.
const AIMED_AT_MARGIN: f32 = 40.0;
/// Meeting a charge, a thinking cap slides across to the right distance beside the yellow ball's
/// path like a critically damped spring (see `line_up_and_charge`), quick enough to settle within
/// the time left: its frequency (radians per second) is this many over the seconds left (at 5,
/// it's within 5% by then),
const LINE_UP_QUICKNESS: f32 = 5.0;
/// but at most this: any quicker and it would overshoot from one frame to the next.
const MAX_LINE_UP_FREQUENCY: f32 = 30.0;
/// Lined up this close (pixels), it's lined up: each pixel is about 3° of slant at the most.
const SLANT_TOLERANCE: f32 = 5.0;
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

/// A guard (see `guards.rs`) stands this many pixels (center to center) out from its powerup,
/// toward the yellow ball: in its way, and with the inside track as the yellow ball goes round.
const GUARD_DISTANCE: f32 = 120.0;
/// As the yellow ball goes round the powerup, the post leads it round by this many seconds: a ball
/// easing toward a moving spot (see `settle_at`) trails it by 2 / `SETTLE_FREQUENCY` seconds.
const GUARD_LEAD_SECONDS: f32 = 2.0 / SETTLE_FREQUENCY;
/// But by this much at most (radians, about 45°): close to the powerup, the yellow ball's way round
/// it is fast, and can change any moment.
const MAX_GUARD_LEAD: f32 = 0.8;
/// When the yellow ball will come this close to the powerup (pixels, center to center), the guard
/// goes out to strike it.
const GUARD_ZONE: f32 = 250.0;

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

/// Where the yellow ball will be, and how fast it will go, at the end of each step (and now).
struct PlayerForecast {
    positions: Path,
    velocities: Path,
    position_now: Vec2,
    velocity_now: Vec2,
}

impl PlayerForecast {
    /// Where the yellow ball will be `seconds` from now (within the plan), and how fast it will
    /// go: in between the ends of the steps, along a straight line.
    fn at(&self, seconds: f32) -> (Vec2, Vec2) {
        let step = step_at(seconds);
        let (position_before, velocity_before) = match step {
            0 => (self.position_now, self.velocity_now),
            _ => (self.positions[step - 1], self.velocities[step - 1]),
        };
        let into_the_step = (seconds / STEP_SECONDS - step as f32).clamp(0.0, 1.0);
        (
            position_before.lerp(self.positions[step], into_the_step),
            velocity_before.lerp(self.velocities[step], into_the_step),
        )
    }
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
        position_now: player.position,
        velocity_now: player.velocity,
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

/// Which way is away from `point`, at each step of `path`.
fn away_from(point: Vec2, path: &Path) -> Path {
    path.map(|position| (position - point).normalize_or_zero())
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
    /// On guard duty: stand at `post`, in the yellow ball's way to the powerup.
    Guard { post: Vec2 },
}

impl Move {
    fn target(self) -> Vec2 {
        match self {
            Move::Strike { head_for, .. } | Move::Pursue { head_for } => head_for,
            Move::Ambush { spot } => spot,
            Move::Guard { post } => post,
        }
    }

    /// Come to rest at the target (see `settle_at`), instead of rushing at it.
    fn waits(self) -> bool {
        matches!(self, Move::Ambush { .. } | Move::Guard { .. })
    }
}

/// One thinking cap making its plan, and everything it keeps in mind.
struct Planner<'a> {
    me: Mover,
    player_radius: f32,
    player: &'a PlayerForecast,
    /// Which way a hit should throw the yellow ball, at each step of its path: toward its nearest
    /// danger, or on guard duty, away from the powerup.
    throw_toward: &'a Path,
    /// Spikes, and how close (center to center) this ball lets itself come to each.
    no_go_zones: Vec<(Vec2, f32)>,
    arena: &'a Arena,
    /// Where the other enemies will be.
    others: &'a [Forecast],
    /// The player's usual routes (see `PlayerHabits`),
    route_sections: &'a [RouteSection],
    /// and where other thinking caps already lie in wait, on them or on guard.
    claimed_ambushes: &'a [Vec2],
    /// Which way the player usually dodges (see `PlayerHabits::dodge_side`).
    dodge_side: f32,
    /// Where the powerup it guards is, if it's on guard duty (see `guards.rs`).
    guarding: Option<Vec2>,
}

impl Planner<'_> {
    /// What to do now. If the yellow ball is charging at this ball, meet it. On guard duty, guard
    /// the powerup. Otherwise go for the earliest strike it can make in time, the best way it can
    /// make then. If it can't make any within the plan, lie in wait on the player's route, or else
    /// head for where the player will be by then. `None` if no strike is safe and free.
    fn plan(&self) -> Option<Move> {
        let meeting = self
            .charge_at_me()
            .and_then(|step| self.meet_the_charge(step));
        if meeting.is_some() {
            return meeting;
        }

        if let Some(guarding) = self.guarding.and_then(|powerup| self.guard(powerup)) {
            return Some(guarding);
        }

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

    /// Guard the powerup at `powerup`: when the yellow ball comes for it (within `GUARD_ZONE` of
    /// it), strike it there, the earliest it can (see `guarding_strike`). Otherwise stand at its
    /// post, in the yellow ball's way. `None` if the post isn't safe: then it plans as usual.
    fn guard(&self, powerup: Vec2) -> Option<Move> {
        let strike = (0..STEPS)
            .filter(|&step| self.player.positions[step].distance(powerup) <= GUARD_ZONE)
            .find_map(|step| self.guarding_strike(step));
        if strike.is_some() {
            return strike;
        }

        let post = self.guard_post(powerup);
        self.is_safe(post).then_some(Move::Guard { post })
    }

    /// A guard hits the yellow ball one way only: straight from the powerup's side, to throw it
    /// straight away from it (see `throw_toward`). It never goes round the yellow ball to line up:
    /// that would leave the powerup open. This strike at the end of `step`, if it's safe and free,
    /// and it can get there in time straight in.
    fn guarding_strike(&self, step: usize) -> Option<Move> {
        let approach = self.throw_toward[step];
        let strike = Strike {
            contact: self.player.positions[step] - approach * self.touching_distance(),
            approach,
            line_up_distance: 0.0,
        };
        let route = self.route_to(&strike);
        let can_make_it = route.straight_in
            && self.is_safe(strike.contact)
            && !self.is_taken(strike.contact, step)
            && self.can_cover(&route, seconds_to_end_of(step));
        can_make_it.then_some(Move::Strike {
            head_for: route.head_for,
            straight_in: true,
        })
    }

    /// Where to stand guard over the powerup at `powerup`: `GUARD_DISTANCE` out from it toward the
    /// yellow ball (halfway, if it's closer than twice that), so it's in its way. Clear of the walls.
    ///
    /// As the yellow ball goes round the powerup, the post goes round ahead of it, by as far as it
    /// will go round in `GUARD_LEAD_SECONDS` (at most `MAX_GUARD_LEAD`): the guard eases toward its
    /// post, and would trail behind otherwise. Only round: where the yellow ball will be further on
    /// along its path could be past the powerup, and the post on the wrong side.
    fn guard_post(&self, powerup: Vec2) -> Vec2 {
        let from_powerup = self.player.position_now - powerup;
        // Radians per second, counterclockwise.
        let going_round = from_powerup.perp_dot(self.player.velocity_now)
            / from_powerup.length_squared().max(1.0);
        let lead = (going_round * GUARD_LEAD_SECONDS).clamp(-MAX_GUARD_LEAD, MAX_GUARD_LEAD);
        let toward_player = Rot2::radians(lead) * from_powerup.normalize_or_zero();
        let distance = (from_powerup.length() / 2.0).min(GUARD_DISTANCE);

        let inside = self.arena.half_size - Vec2::splat(self.me.radius + WALL_CLEARANCE);
        (powerup + toward_player * distance).clamp(-inside, inside)
    }

    /// Every safe, free way to hit the yellow ball at the end of `step`, best first: head-on when
    /// it's zooming (slanted to throw it the way it should go, see `head_on_slants` and
    /// `throw_toward`), then throwing it as straight that way as possible, and last, when it's
    /// zooming by soon (`CHARGE_WITHIN_SECONDS`), a charge straight from where this ball is.
    fn strikes_at(&self, step: usize) -> impl Iterator<Item = Strike> + '_ {
        let player_at = self.player.positions[step];
        let velocity = self.player.velocities[step];
        let throw_toward = self.throw_toward[step];
        let touching_distance = self.touching_distance();

        let heading = velocity.normalize_or_zero();
        let zooming = velocity.length() >= ZOOMING_SPEED;
        // Already going that way: a hit from behind drives it on.
        let heading_that_way = heading.dot(throw_toward) >= INTO_DANGER;
        let head_on = (zooming && !heading_that_way)
            .then(|| self.head_on_slants(velocity, throw_toward))
            .into_iter()
            .flatten()
            .map(move |slant| (slant * -heading, RUN_UP_DISTANCE));
        let that_way = APPROACH_TURNS.into_iter().map(move |turn| {
            let approach = Rot2::radians(turn) * throw_toward;
            (approach, adversary::LINE_UP_DISTANCE)
        });
        // Coming straight from here, it's always behind the contact spot: no lining up.
        let charge = (zooming && seconds_to_end_of(step) <= CHARGE_WITHIN_SECONDS)
            .then(|| ((player_at - self.me.position).normalize_or_zero(), 0.0));

        head_on
            .into_iter()
            .chain(that_way)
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

    /// How far apart this ball's center and the yellow ball's are when they touch.
    fn touching_distance(&self) -> f32 {
        self.me.radius + self.player_radius
    }

    /// The ways to slant a head-on hit on the yellow ball going at `velocity` (see
    /// `HEAD_ON_SLANTS`), best first: the ones that throw it hardest toward `throw_toward` (its
    /// nearest danger, or away from a guarded powerup), down to straight on. Slants that would throw
    /// it the other way don't count.
    ///
    /// A hit pushes the yellow ball along the line through both centers (the push: see
    /// `Strike::approach`), the harder the faster the two close in along it. Straight on, that's
    /// straight back the way it came. A slanted hit closes in a little slower, but throws it
    /// sideways: when its nearest danger is to the side, that's what hurts.
    fn head_on_slants(&self, velocity: Vec2, throw_toward: Vec2) -> impl Iterator<Item = Rot2> {
        let straight_back = -velocity.normalize_or_zero();
        // This ball comes in about as fast as it goes now.
        let my_speed = self.me.velocity.length();
        let thrown_that_way_by = |slant: Rot2| {
            let push = slant * straight_back;
            let closing_speed = my_speed - velocity.dot(push);
            closing_speed * push.dot(throw_toward)
        };

        let straight_on = thrown_that_way_by(Rot2::IDENTITY);
        let mut slants = HEAD_ON_SLANTS.map(|radians| {
            let slant = Rot2::radians(radians);
            (thrown_that_way_by(slant), slant)
        });
        slants.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        slants
            .into_iter()
            .take_while(move |&(how_hard, _)| how_hard >= straight_on)
            .map(|(_, slant)| slant)
    }

    /// Is the yellow ball charging at this ball? Then this is the planning step in which it runs
    /// into it: zooming at it, on a path that runs into it where it is now, or nearly (see
    /// `AIMED_AT_MARGIN`).
    fn charge_at_me(&self) -> Option<usize> {
        let reach = self.touching_distance() + AIMED_AT_MARGIN;
        let mut from = self.player.position_now;
        for step in 0..STEPS {
            let to = self.player.positions[step];
            let closest = closest_point_on_segment(from, to, self.me.position);
            if closest.distance(self.me.position) <= reach {
                let velocity = self.player.velocities[step];
                let coming_at_me = (self.me.position - from).dot(velocity) > 0.0;
                return (coming_at_me && velocity.length() >= ZOOMING_SPEED).then_some(step);
            }
            from = to;
        }
        None
    }

    /// Meet the yellow ball that's charging at this ball, getting here around planning step `step`:
    /// line up beside its path and charge at it along the path. How far beside decides how the hit
    /// slants (see `head_on_slants`): it lines up for the best slant it can still make in time.
    /// Where along the path they meet hardly matters, the yellow ball comes to it anyway. `None`
    /// if there's no safe, free way to meet it, or no time to get in its way.
    fn meet_the_charge(&self, step: usize) -> Option<Move> {
        let velocity = self.player.velocities[step];
        let heading = velocity.normalize();
        // To the yellow ball's left, as it goes.
        let across = heading.perp();
        let touching_distance = self.touching_distance();

        // When they'll meet, closing in along its path.
        let ahead_of_it = (self.me.position - self.player.position_now).dot(heading);
        let closing_speed = (self.player.velocity_now - self.me.velocity).dot(heading);
        let seconds_left = ((ahead_of_it - touching_distance) / closing_speed.max(1.0))
            .clamp(0.0, STEPS as f32 * STEP_SECONDS);
        let (player_then, _) = self.player.at(seconds_left);
        let step_then = step_at(seconds_left);
        // How far to the left of its path this ball is.
        let beside = (self.me.position - player_then).dot(across);

        let can_line_up = |wanted_beside: f32| {
            let still_to_go = wanted_beside - beside;
            let toward = across * still_to_go.signum();
            let full_thrust_across = self
                .me
                .advanced(toward * self.me.max_acceleration, seconds_left);
            // Half of what full thrust would cover: it has to brake again, too.
            let reach = (full_thrust_across.position - self.me.position).dot(toward) / 2.0;
            still_to_go.abs() <= reach.max(SLANT_TOLERANCE)
        };
        // For each slant: where this ball has to be when they touch (just ahead of the yellow ball,
        // turned by the slant), and how far beside its path that is. That's on the side opposite
        // the way the hit throws the yellow ball.
        let lined_up = self
            .head_on_slants(velocity, self.throw_toward[step_then])
            .map(|slant| player_then + slant * heading * touching_distance)
            .filter(|&contact| self.is_safe(contact) && !self.is_taken(contact, step_then))
            .map(|contact| (contact - player_then).dot(across))
            .find(|&wanted_beside| can_line_up(wanted_beside));
        // No time to line up for any of them: if it's in the way anyway, hold that line.
        let in_its_way = beside.abs() < touching_distance;
        let wanted_beside = lined_up.or(in_its_way.then_some(beside))?;

        let steering = self.line_up_and_charge(beside, wanted_beside, heading, seconds_left);
        Some(Move::Strike {
            // Somewhere far enough that way.
            head_for: self.me.position + steering * ahead_of_it.max(touching_distance),
            straight_in: true,
        })
    }

    /// Steering to slide across to `wanted_beside` the yellow ball's path (from `beside` it now,
    /// to its left; `heading` is the yellow ball's), easing in like a critically damped spring
    /// quick enough to be there in `seconds_left` (as in `settle_at`), and with the rest of its
    /// thrust, charge at it along the path.
    fn line_up_and_charge(
        &self,
        beside: f32,
        wanted_beside: f32,
        heading: Vec2,
        seconds_left: f32,
    ) -> Vec2 {
        let across = heading.perp();
        let frequency =
            (LINE_UP_QUICKNESS / seconds_left).clamp(SETTLE_FREQUENCY, MAX_LINE_UP_FREQUENCY);
        let sideways_speed = self.me.velocity.dot(across);
        let spring = (wanted_beside - beside) * frequency.powi(2);
        let damping = -sideways_speed * 2.0 * frequency;
        // Drag slows it down sideways too, and its thrust has to make up for that.
        let wanted_acceleration = spring + damping + sideways_speed * self.me.drag;
        let sideways = (wanted_acceleration / self.me.max_acceleration).clamp(-1.0, 1.0);
        across * sideways - heading * (1.0 - sideways.powi(2)).sqrt()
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
        let closest = closest_point_on_segment(self.me.position, point, self.player.position_now);
        let offset = closest - self.player.position_now;
        if offset.length() >= clearance {
            return point;
        }

        // Right through its middle: pass it on the left.
        let side = offset
            .try_normalize()
            .unwrap_or_else(|| (point - self.me.position).perp().normalize_or(Vec2::Y));
        self.player.position_now + side * clearance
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

/// The planning step that the moment `seconds` from now falls in (the last one, if it's later).
fn step_at(seconds: f32) -> usize {
    ((seconds / STEP_SECONDS).ceil() as usize).clamp(1, STEPS) - 1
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
    powerups: Query<&Powerup>,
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
        // On guard duty (see `guards.rs`), a hit should throw the yellow ball away from the
        // powerup; otherwise toward its nearest danger.
        let guarding = thinking_caps
            .get(entity)
            .ok()
            .and_then(|thinking_cap| powerups.get(thinking_cap.guards?).ok())
            .map(|powerup| powerup.resting_place);
        let throw_toward = match guarding {
            Some(powerup) => away_from(powerup, &reading.forecast.positions),
            None => reading.toward_danger,
        };
        let plan = Planner {
            me,
            player_radius: yellow.radius,
            player: &reading.forecast,
            throw_toward: &throw_toward,
            no_go_zones,
            arena: &arena,
            others: &forecasts,
            route_sections: &reading.route_sections,
            claimed_ambushes: &claimed_ambushes,
            dodge_side: habits.dodge_side,
            guarding,
        }
        .plan();

        // What it's up to, for the ones planning after it.
        let path = match plan {
            // A guard's post is taken too: no one else lies in wait right there.
            Some(Move::Ambush { spot } | Move::Guard { post: spot }) => {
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
            thinking_cap.waits = plan.is_some_and(Move::waits);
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
            max_acceleration: 3194.4,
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
    /// habits, other thinking caps' ambushes, and the powerup it guards, if any.
    #[derive(Default)]
    struct Surroundings<'a> {
        others: &'a [Forecast],
        usual_velocity: Vec2,
        route_sections: &'a [RouteSection],
        claimed_ambushes: &'a [Vec2],
        dodge_side: f32,
        guarding: Option<Vec2>,
    }

    /// The plan of a red ball standing at `me`, with the yellow ball as given, steering
    /// `steering`, on an arena without spikes.
    fn plan_with(me: Vec2, yellow: Mover, steering: Vec2, around: Surroundings) -> Option<Move> {
        plan_for(red_ball_at(me), yellow, steering, around)
    }

    /// The plan of the ball `me`, as `plan_with` (but it may be moving).
    fn plan_for(me: Mover, yellow: Mover, steering: Vec2, around: Surroundings) -> Option<Move> {
        let steering_at = steering_by_habit(steering, |_| around.usual_velocity);
        let player = predict_player(yellow, steering_at, &ARENA);
        let throw_toward = match around.guarding {
            Some(powerup) => away_from(powerup, &player.positions),
            None => player
                .positions
                .map(|position| toward_nearest_danger(position, &ARENA, &[])),
        };
        Planner {
            me,
            player_radius: PLAYER_RADIUS,
            player: &player,
            throw_toward: &throw_toward,
            no_go_zones: Vec::new(),
            arena: &ARENA,
            others: around.others,
            route_sections: around.route_sections,
            claimed_ambushes: around.claimed_ambushes,
            dodge_side: around.dodge_side,
            guarding: around.guarding,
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
        // The yellow ball races right along the middle; a red ball waits ahead of it, off its line,
        // far enough ahead to get in its way.
        let yellow = yellow_ball(Vec2::new(-600.0, 0.0), Vec2::new(1000.0, 0.0));
        let target = target(Vec2::new(300.0, 100.0), yellow, Vec2::X);
        // It goes for a spot in front of the yellow ball to hit it head-on: straight on, or with the
        // gentlest slant of `HEAD_ON_SLANTS` (0.3 rad: about 9 pixels off the yellow ball's line).
        assert!(target.y.abs() < 10.0, "target {target}");
        assert!(target.x > -300.0 && target.x < 300.0, "target {target}");
    }

    #[test]
    fn a_head_on_hit_is_slanted_to_bounce_the_yellow_ball_toward_its_danger() {
        // A red ball coming at the yellow ball at 500 px/s (only its speed counts here).
        let player = predict_player(
            yellow_ball(Vec2::ZERO, Vec2::ZERO),
            |_, _| Vec2::ZERO,
            &ARENA,
        );
        let planner = Planner {
            me: Mover {
                velocity: Vec2::new(-500.0, 0.0),
                ..red_ball_at(Vec2::new(300.0, 0.0))
            },
            player_radius: PLAYER_RADIUS,
            player: &player,
            throw_toward: &[Vec2::ZERO; STEPS],
            no_go_zones: Vec::new(),
            arena: &ARENA,
            others: &[],
            route_sections: &[],
            claimed_ambushes: &[],
            dodge_side: 0.0,
            guarding: None,
        };
        let zooming_right = Vec2::new(1500.0, 0.0);
        let pushes = |toward_danger: Vec2| -> Vec<Vec2> {
            planner
                .head_on_slants(zooming_right, toward_danger)
                .map(|slant| slant * Vec2::NEG_X)
                .collect()
        };

        // Its danger is behind it: straight back is best, every slant pushes it there less.
        assert_eq!(pushes(Vec2::NEG_X), [Vec2::NEG_X]);
        // Its danger is above it: slanted to throw it up, and never down.
        let up = pushes(Vec2::Y);
        assert!(up[0].y > 0.7 && up[0].x < 0.0, "{up:?}");
        assert!(up.iter().all(|push| push.y >= 0.0), "{up:?}");
        assert_eq!(up.last(), Some(&Vec2::NEG_X));
    }

    #[test]
    fn a_yellow_ball_charging_at_it_is_met_head_on_at_a_slant() {
        // The yellow ball zooms right, 150 px above the bottom wall (its nearest danger), straight
        // at a red ball standing 400 px ahead. The red ball follows its plan, frame by frame.
        let mut yellow = yellow_ball(Vec2::new(-300.0, -300.0), Vec2::new(1500.0, 0.0));
        let mut me = red_ball_at(Vec2::new(100.0, -300.0));
        let frame_seconds = 1.0 / 144.0;
        while me.position.distance(yellow.position) > me.radius + PLAYER_RADIUS {
            let plan = plan_for(me, yellow, Vec2::X, Surroundings::default());
            let Some(Move::Strike {
                head_for,
                straight_in: true,
            }) = plan
            else {
                panic!("{plan:?}");
            };
            // Never backing off.
            assert!(head_for.x <= me.position.x + 1e-3, "heads for {head_for}");
            me = me.advanced(me.thrust_toward(head_for), frame_seconds);
            yellow = yellow.advanced(Vec2::X * yellow.max_acceleration, frame_seconds);
        }

        // It meets it coming at it,
        assert!(me.velocity.x < -300.0, "{me:?}");
        // from just above its path: the hit pushes the yellow ball down toward the wall, slanted
        // by at least 30°.
        let push = (yellow.position - me.position).normalize();
        assert!(push.x < 0.0 && push.y < -0.5, "push {push}");
    }

    #[test]
    fn a_yellow_ball_charging_at_it_from_close_by_is_met_straight_on() {
        // Too close to step aside for a slant: it lunges straight at it.
        let yellow = yellow_ball(Vec2::new(-100.0, -300.0), Vec2::new(1500.0, 0.0));
        let plan = plan_with(
            Vec2::new(0.0, -300.0),
            yellow,
            Vec2::X,
            Surroundings::default(),
        );
        let Some(Move::Strike {
            head_for,
            straight_in: true,
        }) = plan
        else {
            panic!("{plan:?}");
        };
        assert!(head_for.x < 0.0, "heads for {head_for}");
    }

    #[test]
    fn between_the_planning_steps_the_yellow_ball_moves_along_a_straight_line() {
        let yellow = yellow_ball(Vec2::ZERO, Vec2::new(1000.0, 0.0));
        let forecast = predict_player(yellow, |_, _| Vec2::X, &ARENA);
        assert_eq!(forecast.at(0.0), (Vec2::ZERO, Vec2::new(1000.0, 0.0)));
        assert_eq!(forecast.at(0.2).0, forecast.positions[1]);
        let (halfway, _) = forecast.at(0.25);
        assert!(
            halfway.distance(forecast.positions[1].midpoint(forecast.positions[2])) < 1e-3,
            "{halfway}"
        );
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
    fn a_guard_stands_in_the_yellow_balls_way_to_its_powerup() {
        // The yellow ball sits far to the left of the powerup; the guard is off to the right.
        let yellow = yellow_ball(Vec2::new(-600.0, 0.0), Vec2::ZERO);
        let around = Surroundings {
            guarding: Some(Vec2::ZERO),
            ..default()
        };
        let plan = plan_with(Vec2::new(200.0, 100.0), yellow, Vec2::ZERO, around);
        // Not off to strike it (any other thinking cap would): between it and the powerup.
        assert_eq!(
            plan,
            Some(Move::Guard {
                post: Vec2::new(-GUARD_DISTANCE, 0.0)
            })
        );
    }

    #[test]
    fn a_guards_post_leads_the_yellow_ball_round_the_powerup_but_never_past_it() {
        let post_with_yellow_ball = |yellow: Mover| {
            let player = predict_player(yellow, |_, _| Vec2::ZERO, &ARENA);
            let throw_toward = away_from(Vec2::ZERO, &player.positions);
            Planner {
                me: red_ball_at(Vec2::new(300.0, 300.0)),
                player_radius: PLAYER_RADIUS,
                player: &player,
                throw_toward: &throw_toward,
                no_go_zones: Vec::new(),
                arena: &ARENA,
                others: &[],
                route_sections: &[],
                claimed_ambushes: &[],
                dodge_side: 0.0,
                guarding: Some(Vec2::ZERO),
            }
            .guard_post(Vec2::ZERO)
        };

        // Left of the powerup, going up round it: the post is round ahead of it, up the left side.
        let post =
            post_with_yellow_ball(yellow_ball(Vec2::new(-300.0, 0.0), Vec2::new(0.0, 600.0)));
        assert!(post.x < 0.0 && post.y > 50.0, "post {post}");
        assert!((post.length() - GUARD_DISTANCE).abs() < 0.1, "post {post}");
        // Racing straight at the powerup: it stays on the yellow ball's side, though the yellow ball
        // will soon be past it.
        let post =
            post_with_yellow_ball(yellow_ball(Vec2::new(-300.0, 0.0), Vec2::new(1500.0, 0.0)));
        assert!(
            post.distance(Vec2::new(-GUARD_DISTANCE, 0.0)) < 0.1,
            "post {post}"
        );
    }

    #[test]
    fn a_guard_lets_a_yellow_ball_race_by_clear_of_its_powerup() {
        // Zooming right 300 px below the powerup, past the guard: no charge at it, no chase.
        let yellow = yellow_ball(Vec2::new(-600.0, -300.0), Vec2::new(1200.0, 0.0));
        let around = Surroundings {
            guarding: Some(Vec2::ZERO),
            ..default()
        };
        let plan = plan_with(Vec2::new(0.0, -120.0), yellow, Vec2::X, around);
        assert!(matches!(plan, Some(Move::Guard { .. })), "{plan:?}");
    }

    #[test]
    fn a_guard_strikes_the_yellow_ball_away_from_its_powerup() {
        // The yellow ball is 200 px below the powerup. Its nearest danger is the top wall, beyond the
        // powerup: any other thinking cap would hit it up, onto the powerup.
        let yellow = yellow_ball(Vec2::new(0.0, 100.0), Vec2::ZERO);
        let around = Surroundings {
            guarding: Some(Vec2::new(0.0, 300.0)),
            ..default()
        };
        let plan = plan_with(Vec2::new(0.0, 250.0), yellow, Vec2::ZERO, around);
        // The guard comes straight down at it from the powerup's side, to knock it down, away.
        let Some(Move::Strike {
            head_for,
            straight_in: true,
        }) = plan
        else {
            panic!("{plan:?}");
        };
        assert!(
            head_for.distance(Vec2::new(0.0, 100.0 + 30.0)) < 1.0,
            "heads for {head_for}"
        );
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
