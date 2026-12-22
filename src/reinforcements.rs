//! Reinforcements: when only heavy balls (green, turquoise) are left, new enemies materialize.
//!
//! The heavy balls are hard to beat with a fresh yellow ball, and powerups only come from
//! knocked-out enemies. So once the red balls are all gone and only heavy ones remain, after a
//! short pause a wave of new red balls grows into the arena. The waves build up: the first brings
//! at least one red ball, the second at least three, every later one at least four (`RED_WAVE_FLOORS`).
//! At most `CAP_AT_START_MASS` (4) for a fresh yellow ball, and the cap grows in step with the
//! yellow ball's mass (50% heavier, 50% more), so a powered-up player faces bigger waves. Each one grows in
//! under a ring that closes in on it. They fight like any red ball, and like any red ball they
//! may drop a powerup: a chance to bulk up before taking on the heavy balls. They count as enemies
//! too, so to win, knock them out as well. Clear them out while a heavy ball still stands, and more
//! will come.
//!
//! On levels with timed waves (see `levels.rs`), the waves don't wait for that after the first
//! one: the next also comes when a random timer runs out, red balls left or not. And on levels
//! with `red_waves_before_green`, once that many red waves have come, each wave brings a green
//! ball instead, on the timer only: no more easy powerups.
//!
//! The field never fills up, though. A wave only tops the red balls up to the wave cap, and brings
//! no green ball while `MAX_GREEN_REINFORCEMENTS` are still around. And waves only come while one
//! of the level's own heavy balls stands: knock those out, and only the stragglers are left. They
//! also stop once the yellow ball is as big as it gets: it has no use for more powerups.

use bevy::prelude::*;

use crate::adversary::{self, RedBall, red_ball, red_ball_look};
use crate::arena::Arena;
use crate::game::GameState;
use crate::heavy_balls::{self, HeavyBall, green_ball, green_ball_look};
use crate::levels::{Level, LevelSetup};
use crate::physics::{Body, PhysicsStep};
use crate::player::{self, Player};
use crate::spikes::Spikes;
use crate::thinking_caps::{ThinkingCap, gets_thinking_cap};

/// How long the heavy balls are left alone before red balls start to materialize, in seconds.
const DELAY_SECONDS: f32 = 1.5;
/// How many red balls a red wave brings at least: the first wave 1, the second 3, and every later
/// one 4 (asked for by the user: waves that build up; it was 1, 2, 3 until the user asked for a
/// third more). Never more than the cap, though: see `wave_size`.
const RED_WAVE_FLOORS: [usize; 3] = [1, 3, 4];
/// How many red balls materialize at a time at most, for a yellow ball at its starting mass (3
/// until the user asked for a third more). The cap grows in step with the yellow ball's mass: see
/// `wave_cap`.
const CAP_AT_START_MASS: f32 = 4.0;
/// After the first wave, on levels with timed waves, the next one comes after a random wait
/// between these two, in seconds (any length in between equally likely). Shorter on levels with a
/// faster `wave_pace`.
const MIN_WAVE_INTERVAL: f32 = 5.0;
const MAX_WAVE_INTERVAL: f32 = 10.0;
/// A green wave brings this many green balls,
const GREENS_PER_WAVE: usize = 1;
/// but never more green reinforcements on the field than this. A green ball is a lot of trouble:
/// without a cap they would pile up faster than the yellow ball can knock them out.
const MAX_GREEN_REINFORCEMENTS: usize = 2;
/// How long a new ball takes to materialize, in seconds. It can't be hit, and can't hit, until then.
const MATERIALIZE_SECONDS: f32 = 0.8;

/// New balls appear at least this many pixels from the walls,
const WALL_CLEARANCE: f32 = 150.0;
/// and, if there's room, at least this far from the player, the heavy balls, the spikes and each other.
const BALL_CLEARANCE: f32 = 250.0;
/// How many random spots to try before settling for one that's too close.
const SPOT_TRIES: usize = 30;

/// The ring around a materializing ball starts this many times the ball's radius away,
/// and closes in on it as it grows.
const RING_START_DISTANCE: f32 = 5.0;
/// A lighter shade of each ball's own color.
const RED_RING_COLOR: Color = Color::srgb(1.0, 0.45, 0.35);
const GREEN_RING_COLOR: Color = Color::srgb(0.5, 0.95, 0.55);

pub struct ReinforcementsPlugin;

impl Plugin for ReinforcementsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Waves>()
            .add_systems(OnEnter(GameState::Playing), start_counting_waves)
            .add_systems(
                Update,
                (
                    count_down_to_next_wave,
                    decide_on_wave.pipe(send_in_wave).run_if(wave_is_due),
                    materialize,
                    draw_materializing_rings,
                )
                    .chain()
                    .after(PhysicsStep)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

/// A ball that came as a reinforcement (or is still materializing as one), and which kind.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum Reinforcement {
    Red,
    Green,
}

impl Reinforcement {
    fn radius(self) -> f32 {
        match self {
            Reinforcement::Red => adversary::RADIUS,
            Reinforcement::Green => heavy_balls::GREEN_RADIUS,
        }
    }

    fn ring_color(self) -> Color {
        match self {
            Reinforcement::Red => RED_RING_COLOR,
            Reinforcement::Green => GREEN_RING_COLOR,
        }
    }
}

/// A ball still growing into the arena. When the timer runs out, it becomes a real ball of its
/// `Reinforcement` kind.
#[derive(Component)]
struct Materializing(Timer);

/// When the next wave comes, and how many came before it this round.
#[derive(Resource)]
struct Waves {
    /// How many waves have come this round.
    called: usize,
    /// Counts down from `DELAY_SECONDS` while the red balls are all gone.
    countdown_without_reds: Timer,
    /// From the first wave on, if the level has timed waves: counts down to the next wave, red
    /// balls left or not. Every wave starts it over, with a new random length.
    wave_timer: Timer,
}

impl Default for Waves {
    fn default() -> Self {
        Waves {
            called: 0,
            countdown_without_reds: Timer::from_seconds(DELAY_SECONDS, TimerMode::Once),
            wave_timer: random_wave_timer(),
        }
    }
}

/// A new round: no waves yet.
fn start_counting_waves(mut waves: ResMut<Waves>) {
    *waves = Waves::default();
}

/// A wave timer of random length, between `MIN_WAVE_INTERVAL` and `MAX_WAVE_INTERVAL`.
fn random_wave_timer() -> Timer {
    let seconds = MIN_WAVE_INTERVAL.lerp(MAX_WAVE_INTERVAL, fastrand::f32());
    Timer::from_seconds(seconds, TimerMode::Once)
}

/// The level's own heavy balls: not the ones that came as reinforcements.
type LevelsOwnHeavyBall = (With<HeavyBall>, Without<Reinforcement>);
/// Red balls in the arena, and any ball on its way in.
type RedOrArriving = Or<(With<RedBall>, With<Materializing>)>;

/// Runs the two waits for the next wave: the short one while the red balls are all gone (only
/// before a red wave: green waves come on the timer alone), and from the first wave on, the timer.
/// Both run at the level's `wave_pace`.
fn count_down_to_next_wave(
    time: Res<Time>,
    level: Res<Level>,
    arena: Res<Arena>,
    mut waves: ResMut<Waves>,
    player: Option<Single<&Body, With<Player>>>,
    levels_own_heavy_balls: Query<(), LevelsOwnHeavyBall>,
    reds_and_arriving: Query<(), RedOrArriving>,
) {
    // Reinforcements are there to help against the level's heavy balls: with those gone, no more.
    if levels_own_heavy_balls.is_empty() {
        return;
    }
    // They also bring powerups, which do nothing for a full-grown player: no more then, either.
    if player.is_some_and(|body| player::is_full_grown(&body, &arena)) {
        return;
    }

    let setup = level.setup();
    let time_passed = time.delta().mul_f32(setup.wave_pace);
    let next_is_red = next_wave_kind(waves.called, setup) == Reinforcement::Red;
    if next_is_red && reds_and_arriving.is_empty() {
        waves.countdown_without_reds.tick(time_passed);
    } else {
        // Start over: the next wait for reinforcements is a full one.
        waves.countdown_without_reds.reset();
    }

    if setup.timed_waves && waves.called > 0 {
        waves.wave_timer.tick(time_passed);
    }
}

fn wave_is_due(waves: Res<Waves>) -> bool {
    waves.countdown_without_reds.just_finished() || waves.wave_timer.just_finished()
}

/// Red, until the level's `red_waves_before_green` red waves have come; green after that.
fn next_wave_kind(waves_called: usize, setup: &LevelSetup) -> Reinforcement {
    match setup.red_waves_before_green {
        Some(red_waves) if waves_called >= red_waves => Reinforcement::Green,
        _ => Reinforcement::Red,
    }
}

type BallOrSpikes = Or<(With<Body>, With<Spikes>)>;

/// What a wave brings: this many balls of this kind.
struct Wave {
    kind: Reinforcement,
    count: usize,
}

/// A wave is due: what it brings, or `None` if the field already has enough of its kind. Either
/// way, the waits for the next one start over.
fn decide_on_wave(
    level: Res<Level>,
    mut waves: ResMut<Waves>,
    player: Option<Single<&Body, With<Player>>>,
    reinforcements: Query<&Reinforcement>,
) -> Option<Wave> {
    waves.countdown_without_reds.reset();
    waves.wave_timer = random_wave_timer();

    let kind = next_wave_kind(waves.called, level.setup());
    let already_here = reinforcements
        .iter()
        .filter(|&&other| other == kind)
        .count();
    let player_mass = player.map_or(player::MASS, |body| body.mass);
    let count = wave_size(kind, waves.called, player_mass, already_here);
    if count == 0 {
        // The field is full: no wave this time, and it doesn't count as one.
        return None;
    }

    waves.called += 1;
    Some(Wave { kind, count })
}

/// The wave's balls start to materialize, in free spots around the arena.
fn send_in_wave(
    In(wave): In<Option<Wave>>,
    arena: Res<Arena>,
    balls_and_spikes: Query<&Transform, BallOrSpikes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut commands: Commands,
) {
    let Some(Wave { kind, count }) = wave else {
        return;
    };

    // Spots to keep clear of: every ball already in the arena, the spikes, and each new ball
    // as it's placed.
    let mut taken: Vec<Vec2> = balls_and_spikes
        .iter()
        .map(|transform| transform.translation.truncate())
        .collect();

    for _ in 0..count {
        let spot = pick_free_spot(&arena, &taken);
        taken.push(spot);

        let mut newcomer = commands.spawn((
            kind,
            Materializing(Timer::from_seconds(MATERIALIZE_SECONDS, TimerMode::Once)),
            // Starts at zero size and grows.
            Transform::from_translation(spot.extend(0.0)).with_scale(Vec3::new(0.0, 0.0, 1.0)),
            // If the round ends first, it never arrives.
            DespawnOnExit(GameState::Playing),
        ));
        match kind {
            Reinforcement::Red => newcomer.insert(red_ball_look(&mut meshes, &mut materials)),
            Reinforcement::Green => newcomer.insert(green_ball_look(&mut meshes, &mut materials)),
        };
    }
}

/// How many balls the next wave of this `kind` brings, after `waves_called` waves, with
/// `already_here` of that kind already on the field (or on their way in): a random number of red
/// balls from the wave's floor (see `red_wave_floor`) up to the wave cap, or `GREENS_PER_WAVE`
/// green ones, but never more than the cap (red) or `MAX_GREEN_REINFORCEMENTS` (green) of that kind
/// on the field. Zero if it's full.
fn wave_size(
    kind: Reinforcement,
    waves_called: usize,
    player_mass: f32,
    already_here: usize,
) -> usize {
    let (wanted, most_on_field) = match kind {
        Reinforcement::Red => {
            let cap = wave_cap(player_mass);
            let floor = red_wave_floor(waves_called).min(cap);
            (fastrand::usize(floor..=cap), cap)
        }
        Reinforcement::Green => (GREENS_PER_WAVE, MAX_GREEN_REINFORCEMENTS),
    };
    wanted.min(most_on_field.saturating_sub(already_here))
}

/// The fewest red balls a wave brings after `waves_called` waves: see `RED_WAVE_FLOORS`. Red waves
/// come before any green one, so `waves_called` counts the red waves before this one.
fn red_wave_floor(waves_called: usize) -> usize {
    let last = RED_WAVE_FLOORS.len() - 1;
    RED_WAVE_FLOORS[waves_called.min(last)]
}

/// The most red balls one wave can bring: `CAP_AT_START_MASS` for a fresh yellow ball, growing in
/// proportion to its mass, rounded to the nearest whole ball. Never below one.
fn wave_cap(player_mass: f32) -> usize {
    let cap = CAP_AT_START_MASS * player_mass / player::MASS;
    (cap.round() as usize).max(1)
}

/// A random spot well inside the arena, away from all `taken` spots if one can be found.
fn pick_free_spot(arena: &Arena, taken: &[Vec2]) -> Vec2 {
    let limit = (arena.half_size - Vec2::splat(WALL_CLEARANCE)).max(Vec2::ZERO);
    let random_spot = || {
        Vec2::new(
            (-limit.x).lerp(limit.x, fastrand::f32()),
            (-limit.y).lerp(limit.y, fastrand::f32()),
        )
    };
    let is_free = |spot: &Vec2| {
        taken
            .iter()
            .all(|other| other.distance(*spot) >= BALL_CLEARANCE)
    };

    (0..SPOT_TRIES)
        .map(|_| random_spot())
        .find(is_free)
        .unwrap_or_else(random_spot)
}

fn materialize(
    time: Res<Time>,
    level: Res<Level>,
    mut balls: Query<(Entity, &mut Materializing, &Reinforcement, &mut Transform)>,
    mut commands: Commands,
) {
    for (entity, mut materializing, &kind, mut transform) in &mut balls {
        if materializing.0.tick(time.delta()).is_finished() {
            // Now it's a real ball, at full size. It stays when the round ends, like the others.
            let position = transform.translation.truncate();
            let mut ball = commands.entity(entity);
            ball.remove::<(Materializing, DespawnOnExit<GameState>)>();
            match kind {
                Reinforcement::Red => ball.insert(red_ball(position)),
                Reinforcement::Green => ball.insert(green_ball(position)),
            };
            // Some arrive in a thinking cap: they put it on as they land.
            if gets_thinking_cap(level.setup()) {
                ball.insert(ThinkingCap::default());
            }
            continue;
        }

        // Ease out: grows fast at first, then settles gently into full size.
        let progress = materializing.0.fraction();
        let size = 1.0 - (1.0 - progress).powi(3);
        transform.scale = Vec3::new(size, size, 1.0);
    }
}

fn draw_materializing_rings(
    balls: Query<(&Materializing, &Reinforcement, &Transform)>,
    mut gizmos: Gizmos,
) {
    for (materializing, kind, transform) in &balls {
        let progress = materializing.0.fraction();
        let ring_distance = RING_START_DISTANCE.lerp(1.0, progress) * kind.radius();

        gizmos.circle_2d(
            transform.translation.truncate(),
            ring_distance,
            kind.ring_color().with_alpha(progress),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::levels::LEVELS;

    #[test]
    fn wave_cap_grows_in_step_with_the_players_mass() {
        assert_eq!(wave_cap(player::MASS), 4);
        // 20% heavier: 4.8 rounds to 5. (Not 12.5% or 37.5%: exactly 4.5 or 5.5 rounds either
        // way, depending on the last bit of the float.)
        assert_eq!(wave_cap(player::MASS * 1.2), 5);
        // 60% heavier: 6.4 rounds to 6.
        assert_eq!(wave_cap(player::MASS * 1.6), 6);
        // Twice as heavy, twice as many.
        assert_eq!(wave_cap(player::MASS * 2.0), 8);
    }

    #[test]
    fn red_waves_top_the_red_balls_up_to_the_cap() {
        let red_wave = |waves_called, already_here| {
            wave_size(Reinforcement::Red, waves_called, player::MASS, already_here)
        };
        // Random sizes: try plenty.
        for _ in 0..100 {
            let size = red_wave(0, 0);
            assert!((1..=4).contains(&size), "size {size}");
            assert!(red_wave(0, 3) <= 1);
        }
        assert_eq!(red_wave(0, 4), 0);
        // The floor doesn't beat the cap: three red balls are still around, so the third wave
        // brings only one more.
        assert_eq!(red_wave(2, 3), 1);
    }

    #[test]
    fn red_waves_build_up_from_one_ball_to_four() {
        let red_wave = |waves_called| wave_size(Reinforcement::Red, waves_called, player::MASS, 0);
        // Random sizes: try plenty.
        for _ in 0..100 {
            let first = red_wave(0);
            let second = red_wave(1);
            assert!((1..=4).contains(&first), "first wave {first}");
            assert!((3..=4).contains(&second), "second wave {second}");
            assert_eq!(red_wave(2), 4);
            assert_eq!(red_wave(7), 4);
        }
        // A bigger yellow ball raises the cap, not the floor.
        let big_wave = wave_size(Reinforcement::Red, 2, player::MASS * 2.0, 0);
        assert!((4..=8).contains(&big_wave), "big wave {big_wave}");
    }

    #[test]
    fn green_waves_bring_one_ball_until_the_field_has_enough() {
        let green_wave =
            |already_here| wave_size(Reinforcement::Green, 3, player::MASS, already_here);
        assert_eq!(green_wave(0), 1);
        assert_eq!(green_wave(1), 1);
        assert_eq!(green_wave(2), 0);
    }

    #[test]
    fn waves_turn_green_after_the_levels_red_waves() {
        let level_4 = &LEVELS[3];
        let level_5 = &LEVELS[4];
        assert_eq!(next_wave_kind(10, level_4), Reinforcement::Red);
        // From level 5 on: five red waves, then green ones.
        assert_eq!(next_wave_kind(4, level_5), Reinforcement::Red);
        assert_eq!(next_wave_kind(5, level_5), Reinforcement::Green);
    }

    /// Runs the waits for 9 seconds, one second a frame, in a round where the first wave has come
    /// and the next is a long way off. Returns how much of the wait for it has passed, in seconds.
    fn wait_passed_after_9_seconds(level: usize, player_radius: f32) -> f32 {
        let mut world = World::new();
        world.insert_resource(Time::<()>::default());
        world.insert_resource(Level(level));
        world.insert_resource(Arena {
            half_size: Vec2::new(800.0, 450.0),
        });
        world.insert_resource(Waves {
            called: 1,
            wave_timer: Timer::from_seconds(20.0, TimerMode::Once),
            ..default()
        });
        world.spawn((
            Player,
            Body {
                radius: player_radius,
                mass: player::MASS,
                drag: player::DRAG,
                bounciness: 0.0,
            },
        ));
        world.spawn(green_ball(Vec2::ZERO));

        let mut schedule = Schedule::default();
        schedule.add_systems(count_down_to_next_wave);
        for _ in 0..9 {
            world
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs(1));
            schedule.run(&mut world);
        }
        world.resource::<Waves>().wave_timer.elapsed_secs()
    }

    #[test]
    fn waves_come_20_percent_more_often_on_the_last_five_levels() {
        for level in 4..=5 {
            assert!((wait_passed_after_9_seconds(level, 18.0) - 9.0).abs() < 1e-3);
        }
        for level in 6..=10 {
            assert!((wait_passed_after_9_seconds(level, 18.0) - 9.0 * 1.2).abs() < 1e-3);
        }
    }

    #[test]
    fn no_more_waves_once_the_player_is_full_grown() {
        // A quarter of the 900 pixels of height: 225 across.
        assert_eq!(wait_passed_after_9_seconds(6, 112.5), 0.0);
        assert!(wait_passed_after_9_seconds(6, 112.0) > 0.0);
    }
}
