//! Levels: ten of them, each adding one new kind of trouble, from two red balls up to two
//! intense gravity wells, and enemies in thinking caps from level 5 on, more and more of them.
//!
//! A run starts at level 1 with `STARTING_LIVES` for the yellow ball. Every cleared level gives
//! `LIVES_PER_CLEARED_LEVEL` more, and the lives left carry over to the next level (powerups
//! don't: each level starts with a fresh, unpowered yellow ball). Losing the last life ends the
//! run, and so does clearing the last level: either way, the next run starts over from level 1.
//!
//! Each level opens with a short text explaining what's new (see `game.rs`). The spawning code in
//! the other plugins reads `Level::setup()` to know what to put on the field, and where.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::arena::Arena;
use crate::game::{GameState, Lives};
use crate::player::Player;
use crate::spikes::SpikesPlace;

/// The yellow ball's lives at the start of a run.
const STARTING_LIVES: u32 = 5;
/// Lives earned by clearing a level, on top of the ones left (the user asked for 3: it was 1, then 2,
/// then 3, briefly 5, and back to 3).
pub const LIVES_PER_CLEARED_LEVEL: u32 = 3;

/// What's on the field in one level.
pub struct LevelSetup {
    /// Where each red ball starts: as many red balls as spots.
    pub red_balls: &'static [Vec2],
    /// Where each green ball starts.
    pub green_balls: &'static [Vec2],
    /// Where each turquoise ball starts.
    pub turquoise_balls: &'static [Vec2],
    /// After the first wave of reinforcements, more come on a random timer, not only when the red
    /// balls are all gone (see `reinforcements.rs`).
    pub timed_waves: bool,
    /// After this many waves of red reinforcements, the waves bring green balls instead (see
    /// `reinforcements.rs`). `None`: they stay red. Green waves only come on the timer, so a
    /// level with them needs `timed_waves`.
    pub red_waves_before_green: Option<usize>,
    /// How fast the waits between waves run: 1.2 brings 20% more waves in the same time.
    pub wave_pace: f32,
    /// The share of enemies (0 to 1) in thinking caps (see `thinking_caps.rs`): of the level's own
    /// (rounded to whole balls), and the chance for each reinforcement.
    pub thinking_cap_share: f32,
    /// The red spiky star that costs any ball touching it a life (see `spikes.rs`). `None`: no shredder.
    pub red_shredder: Option<SpikesPlace>,
    /// The magenta spiky stars that also pull every ball in (see `spikes.rs`). Empty: no
    /// gravity wells.
    pub gravity_wells: &'static [WellSetup],
    /// Where the yellow ball starts: clear of the spikes and the gravity wells' worst pull.
    pub player_start: Vec2,
    /// Shown before the level starts: what's new, and how to deal with it.
    pub intro: &'static str,
}

/// How strong a level's gravity well is (see `spikes::GravityWell`), and where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WellSetup {
    pub gravity: f32,
    pub place: SpikesPlace,
}

/// Where the yellow ball starts on most levels: the left side, facing the enemies.
const PLAYER_START: Vec2 = Vec2::new(-300.0, 0.0);
/// Levels 8 to 10 have a gravity well in the bottom left corner, just 146 px below and left of the
/// usual start, barely outside yellow's point of no return: it would be dragged in at once. Up
/// here it's ~400 px from that well (pull ~310 px/s², a tenth of its thrust), as far as the usual
/// start was from level 8's well when it sat below the middle. Measured with no input: dragged in
/// after ~1 s from 300 px.
const CORNER_WELL_PLAYER_START: Vec2 = Vec2::new(-200.0, 250.0);

// Where the enemies start: on the right, facing the yellow ball on the left.
/// Red balls: two in front, then two further back and out. None sits on the yellow ball's line
/// (y = 0), so charging straight right doesn't trap one against a heavy ball behind it. Each
/// starts a little off its spot, at random (see `adversary::near`), so no two rounds line up alike.
const TWO_RED_BALLS: &[Vec2] = &[Vec2::new(300.0, 80.0), Vec2::new(300.0, -80.0)];
const FOUR_RED_BALLS: &[Vec2] = &[
    Vec2::new(300.0, 80.0),
    Vec2::new(300.0, -80.0),
    Vec2::new(420.0, 200.0),
    Vec2::new(420.0, -200.0),
];
/// A single green ball waits behind the red balls,
const ONE_GREEN_BALL: &[Vec2] = &[Vec2::new(600.0, 0.0)];
/// two flank them, above and below,
const TWO_GREEN_BALLS: &[Vec2] = &[Vec2::new(600.0, 300.0), Vec2::new(600.0, -300.0)];
/// and the turquoise ball takes the spot behind them that a single green ball would.
const ONE_TURQUOISE_BALL: &[Vec2] = &[Vec2::new(620.0, 0.0)];
const NONE: &[Vec2] = &[];

// Levels 9 and 10 turn level 8's shredder (top right) into a second gravity well, right where the enemies
// usually start: a red ball there would be dragged in at once. So they start in a band below it,
// red balls in front, heavy balls behind, each outside the pull it can comfortably hold against
// (see `adversary.rs`: red ~215 px, green ~300, turquoise ~390 from a well) in a 1600 × 900 arena.
// The red balls' straight paths to the yellow ball's start also pass at least 288 px from either
// well: from further right, the path ran ~200 px under the top right well, and in 2 of 3 test runs
// a red ball was lost in it within 3 s.
const TWO_WELLS_RED_BALLS: &[Vec2] = &[
    Vec2::new(150.0, -20.0),
    Vec2::new(0.0, -120.0),
    Vec2::new(140.0, -170.0),
    Vec2::new(330.0, -220.0),
];
const TWO_WELLS_GREEN_BALLS: &[Vec2] = &[Vec2::new(-80.0, -300.0), Vec2::new(440.0, -320.0)];
const TWO_WELLS_TURQUOISE_BALLS: &[Vec2] = &[Vec2::new(210.0, -345.0), Vec2::new(660.0, -300.0)];

/// From level 5 on, this many waves of red reinforcements come before the green ones (see
/// `reinforcements.rs`). Two more than the 3 it was (asked for by the user): each red wave is a
/// chance at powerups, and with too few the player was stuck facing the heavy balls unpowered.
const RED_WAVES_BEFORE_GREEN: usize = 5;

const USUAL_WAVE_PACE: f32 = 1.0;
/// The last five levels: waves come 20% more often (asked for by the user).
const LATE_WAVE_PACE: f32 = 1.2;

/// Level 7's gravity well: about 40% as strong as level 8's.
const MILD_GRAVITY: f32 = 2.0e7;
/// The gravity wells from level 8 on: felt everywhere, violent up close.
const INTENSE_GRAVITY: f32 = 5.0e7;

// Thinking caps (asked for by the user): a tenth of the enemies on level 5, rising evenly (our
// choice) to six in ten on levels 9 and 10. With 7 enemies on levels 5 to 8 and 8 on levels 9 and
// 10, that's 1, 2, 2, 3, 5 and 5 at the start.
const NO_THINKING_CAPS: f32 = 0.0;
/// Levels 9 and 10, "for now", the user said: level 10 had seven in ten, level 9 a little under six.
const TWO_WELLS_THINKING_CAP_SHARE: f32 = 0.6;

pub const LEVELS: [LevelSetup; 10] = [
    LevelSetup {
        red_balls: TWO_RED_BALLS,
        green_balls: NONE,
        turquoise_balls: NONE,
        timed_waves: false,
        red_waves_before_green: None,
        wave_pace: USUAL_WAVE_PACE,
        thinking_cap_share: NO_THINKING_CAPS,
        red_shredder: None,
        gravity_wells: &[],
        player_start: PLAYER_START,
        intro: "Level 1\n\
                Mash red balls to the walls, arrow keys to move.",
    },
    LevelSetup {
        red_balls: FOUR_RED_BALLS,
        green_balls: NONE,
        turquoise_balls: NONE,
        timed_waves: false,
        red_waves_before_green: None,
        wave_pace: USUAL_WAVE_PACE,
        thinking_cap_share: NO_THINKING_CAPS,
        red_shredder: None,
        gravity_wells: &[],
        player_start: PLAYER_START,
        intro: "Level 2\n\
                More adversaries, plus balls provide more mass and punch.",
    },
    LevelSetup {
        red_balls: FOUR_RED_BALLS,
        green_balls: ONE_GREEN_BALL,
        turquoise_balls: NONE,
        timed_waves: false,
        red_waves_before_green: None,
        wave_pace: USUAL_WAVE_PACE,
        thinking_cap_share: NO_THINKING_CAPS,
        red_shredder: None,
        gravity_wells: &[],
        player_start: PLAYER_START,
        intro: "Level 3\n\
                Beefy green one.",
    },
    LevelSetup {
        red_balls: FOUR_RED_BALLS,
        green_balls: TWO_GREEN_BALLS,
        turquoise_balls: NONE,
        timed_waves: true,
        red_waves_before_green: None,
        wave_pace: USUAL_WAVE_PACE,
        thinking_cap_share: NO_THINKING_CAPS,
        red_shredder: None,
        gravity_wells: &[],
        player_start: PLAYER_START,
        intro: "Level 4\n\
                Two green balls. When only heavy balls are left,\n\
                new red balls appear, and then keep coming:\n\
                knock them out for bonuses and bulk up.",
    },
    LevelSetup {
        red_balls: FOUR_RED_BALLS,
        green_balls: TWO_GREEN_BALLS,
        turquoise_balls: ONE_TURQUOISE_BALL,
        timed_waves: true,
        red_waves_before_green: Some(RED_WAVES_BEFORE_GREEN),
        wave_pace: USUAL_WAVE_PACE,
        thinking_cap_share: 0.1,
        red_shredder: None,
        gravity_wells: &[],
        player_start: PLAYER_START,
        intro: "Level 5\n\
                The turquoise ball: the biggest, heaviest and slowest of all.\n\
                Knock it out for a huge bonus.\n\
                After five waves of red reinforcements, green ones come.\n\
                Watch out for bright balls in thinking caps: they plan ahead\n\
                and work together. A hit only knocks the cap off.",
    },
    LevelSetup {
        red_balls: FOUR_RED_BALLS,
        green_balls: TWO_GREEN_BALLS,
        turquoise_balls: ONE_TURQUOISE_BALL,
        timed_waves: true,
        red_waves_before_green: Some(RED_WAVES_BEFORE_GREEN),
        wave_pace: LATE_WAVE_PACE,
        thinking_cap_share: 0.22,
        red_shredder: Some(SpikesPlace::AboveMiddle),
        gravity_wells: &[],
        player_start: PLAYER_START,
        intro: "Level 6\n\
                The red shredder takes a life from any ball that touches it.\n\
                Enemies steer clear of it, but a dazed ball can't: smash them in.\n\
                It spews enemies out in a random direction, and throws you back.",
    },
    LevelSetup {
        red_balls: FOUR_RED_BALLS,
        green_balls: TWO_GREEN_BALLS,
        turquoise_balls: ONE_TURQUOISE_BALL,
        timed_waves: true,
        red_waves_before_green: Some(RED_WAVES_BEFORE_GREEN),
        wave_pace: LATE_WAVE_PACE,
        thinking_cap_share: 0.34,
        red_shredder: Some(SpikesPlace::AboveMiddle),
        gravity_wells: &[WellSetup {
            gravity: MILD_GRAVITY,
            place: SpikesPlace::BelowMiddle,
        }],
        player_start: PLAYER_START,
        intro: "Level 7\n\
                The magenta gravity well pulls every ball in.\n\
                It spews them back out, but that costs a life.\n\
                Keep thrusting to stay clear. Dazed balls can't fight it.",
    },
    LevelSetup {
        red_balls: FOUR_RED_BALLS,
        green_balls: TWO_GREEN_BALLS,
        turquoise_balls: ONE_TURQUOISE_BALL,
        timed_waves: true,
        red_waves_before_green: Some(RED_WAVES_BEFORE_GREEN),
        wave_pace: LATE_WAVE_PACE,
        thinking_cap_share: 0.46,
        // In opposite corners: the well on yellow's side, the shredder on the enemies'.
        red_shredder: Some(SpikesPlace::TopRightCorner),
        gravity_wells: &[WellSetup {
            gravity: INTENSE_GRAVITY,
            place: SpikesPlace::BottomLeftCorner,
        }],
        player_start: CORNER_WELL_PLAYER_START,
        // Short lines: a long one would run over the shredder in the top right corner.
        intro: "Level 8\n\
                The gravity well got stronger.\n\
                The spikes moved into the corners.\n\
                Slip past them, if you're quick.",
    },
    LevelSetup {
        red_balls: TWO_WELLS_RED_BALLS,
        green_balls: TWO_WELLS_GREEN_BALLS,
        turquoise_balls: TWO_WELLS_TURQUOISE_BALLS,
        timed_waves: true,
        red_waves_before_green: Some(RED_WAVES_BEFORE_GREEN),
        wave_pace: LATE_WAVE_PACE,
        thinking_cap_share: TWO_WELLS_THINKING_CAP_SHARE,
        // Level 8's shredder, turned into a second gravity well.
        red_shredder: None,
        gravity_wells: &[
            WellSetup {
                gravity: INTENSE_GRAVITY,
                place: SpikesPlace::BottomLeftCorner,
            },
            WellSetup {
                gravity: INTENSE_GRAVITY,
                place: SpikesPlace::TopRightCorner,
            },
        ],
        player_start: CORNER_WELL_PLAYER_START,
        // Short lines: a long one would run over the well in the top right corner.
        intro: "Level 9\n\
                Both spikes are gravity wells now.\n\
                Two turquoise balls this time.",
    },
    // Level 9 again ("similar to the ninth", the user asked), just as many in thinking caps.
    LevelSetup {
        red_balls: TWO_WELLS_RED_BALLS,
        green_balls: TWO_WELLS_GREEN_BALLS,
        turquoise_balls: TWO_WELLS_TURQUOISE_BALLS,
        timed_waves: true,
        red_waves_before_green: Some(RED_WAVES_BEFORE_GREEN),
        wave_pace: LATE_WAVE_PACE,
        thinking_cap_share: TWO_WELLS_THINKING_CAP_SHARE,
        red_shredder: None,
        gravity_wells: &[
            WellSetup {
                gravity: INTENSE_GRAVITY,
                place: SpikesPlace::BottomLeftCorner,
            },
            WellSetup {
                gravity: INTENSE_GRAVITY,
                place: SpikesPlace::TopRightCorner,
            },
        ],
        player_start: CORNER_WELL_PLAYER_START,
        // Short lines: a long one would run over the well in the top right corner.
        intro: "Level 10\n\
                Most of them wear thinking caps.\n\
                The last level: good luck!",
    },
];

const HUD_FONT_SIZE: f32 = 24.0;
const HUD_COLOR: Color = Color::srgba(0.95, 0.95, 0.9, 0.6);
/// How far the HUD sits from the top left corner, in pixels.
const HUD_MARGIN: f32 = 16.0;
/// Above the balls, below the big messages.
const HUD_Z: f32 = 9.0;

pub struct LevelsPlugin;

impl Plugin for LevelsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Level>()
            .insert_resource(PlayerLives(STARTING_LIVES))
            .add_systems(Startup, spawn_hud)
            .add_systems(Update, update_hud)
            .add_systems(OnEnter(GameState::Won), award_extra_lives)
            .add_systems(OnExit(GameState::Won), go_to_next_level)
            .add_systems(OnExit(GameState::Lost), start_new_run);
    }
}

/// The level being played, counting from 1.
#[derive(Resource, Debug)]
pub struct Level(pub usize);

impl Default for Level {
    fn default() -> Self {
        Level(1)
    }
}

impl Level {
    pub fn setup(&self) -> &'static LevelSetup {
        &LEVELS[self.0 - 1]
    }

    pub fn is_last(&self) -> bool {
        self.0 == LEVELS.len()
    }
}

/// The yellow ball's lives between levels: what the next level's yellow ball starts with.
#[derive(Resource)]
pub struct PlayerLives(pub u32);

/// Clearing a level earns lives on top of the ones the yellow ball has left.
pub fn award_extra_lives(
    player: Query<&Lives, With<Player>>,
    mut player_lives: ResMut<PlayerLives>,
) {
    if let Ok(lives) = player.single() {
        player_lives.0 = lives.0 + LIVES_PER_CLEARED_LEVEL;
    }
}

/// On to the next level, or, after the last one, a new run from level 1.
fn go_to_next_level(mut level: ResMut<Level>, mut player_lives: ResMut<PlayerLives>) {
    if level.is_last() {
        *level = Level(1);
        player_lives.0 = STARTING_LIVES;
    } else {
        level.0 += 1;
    }
}

/// Out of lives: a new run from level 1.
fn start_new_run(mut level: ResMut<Level>, mut player_lives: ResMut<PlayerLives>) {
    *level = Level(1);
    player_lives.0 = STARTING_LIVES;
}

/// The level and lives, small in the top left corner.
#[derive(Component)]
struct Hud;

fn spawn_hud(mut commands: Commands) {
    commands.spawn((
        Hud,
        Text2d::default(),
        TextFont {
            font_size: FontSize::Px(HUD_FONT_SIZE),
            ..default()
        },
        TextColor(HUD_COLOR),
        Anchor::TOP_LEFT,
        Transform::from_xyz(0.0, 0.0, HUD_Z),
    ));
}

/// Keeps the HUD in the corner (the window may resize) and up to date. While a level is played it
/// shows the yellow ball's own lives; before and after, the ones it will start the next level with
/// (after a cleared level that includes the extra lives), and none after game over.
fn update_hud(
    arena: Res<Arena>,
    state: Res<State<GameState>>,
    level: Res<Level>,
    player_lives: Res<PlayerLives>,
    player: Query<&Lives, With<Player>>,
    hud: Single<(&mut Text2d, &mut Transform), With<Hud>>,
) {
    let (mut text, mut transform) = hud.into_inner();

    let lives = match (state.get(), player.single()) {
        (GameState::Playing, Ok(lives)) => lives.0,
        // Game over: none left (the next run's lives only count once it starts).
        (GameState::Lost, _) => 0,
        _ => player_lives.0,
    };
    let wanted_text = format!("Level {}    Lives {lives}", level.0);
    if text.0 != wanted_text {
        text.0 = wanted_text;
    }

    let corner =
        Vec2::new(-arena.half_size.x, arena.half_size.y) + Vec2::new(HUD_MARGIN, -HUD_MARGIN);
    if transform.translation.truncate() != corner {
        transform.translation = corner.extend(HUD_Z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The strength of each of a level's gravity wells.
    fn well_strengths(level: usize) -> Vec<f32> {
        Level(level)
            .setup()
            .gravity_wells
            .iter()
            .map(|well| well.gravity)
            .collect()
    }

    #[test]
    fn levels_count_from_one_and_the_last_is_ten() {
        assert_eq!(Level::default().0, 1);
        assert_eq!(Level(1).setup().red_balls.len(), 2);
        assert!(Level(10).is_last());
        assert!(!Level(9).is_last());
    }

    #[test]
    fn thinking_caps_come_from_level_5_on_more_and_more_of_them() {
        let share = |level| Level(level).setup().thinking_cap_share;
        assert_eq!(share(4), 0.0);
        assert_eq!(share(5), 0.1);
        assert_eq!(share(9), 0.6);
        for level in 5..9 {
            assert!(share(level + 1) > share(level), "level {level}");
        }
    }

    #[test]
    fn level_10_is_level_9_again() {
        let (level_9, level_10) = (Level(9).setup(), Level(10).setup());
        assert_eq!(level_10.thinking_cap_share, level_9.thinking_cap_share);
        assert_eq!(level_10.red_balls, level_9.red_balls);
        assert_eq!(level_10.green_balls, level_9.green_balls);
        assert_eq!(level_10.turquoise_balls, level_9.turquoise_balls);
        assert_eq!(level_10.gravity_wells, level_9.gravity_wells);
        assert_eq!(level_10.red_shredder, level_9.red_shredder);
    }

    #[test]
    fn gravity_wells_come_mild_then_intense() {
        assert_eq!(well_strengths(6), []);
        assert_eq!(well_strengths(7), [MILD_GRAVITY]);
        assert_eq!(well_strengths(8), [INTENSE_GRAVITY]);
        assert_eq!(well_strengths(9), [INTENSE_GRAVITY, INTENSE_GRAVITY]);
        assert_eq!(well_strengths(10), [INTENSE_GRAVITY, INTENSE_GRAVITY]);
    }

    #[test]
    fn level_8_moves_the_spikes_into_opposite_corners() {
        let places = |level| -> Vec<SpikesPlace> {
            Level(level)
                .setup()
                .gravity_wells
                .iter()
                .map(|well| well.place)
                .collect()
        };
        assert_eq!(places(7), [SpikesPlace::BelowMiddle]);
        assert_eq!(places(8), [SpikesPlace::BottomLeftCorner]);
        assert_eq!(
            Level(8).setup().red_shredder,
            Some(SpikesPlace::TopRightCorner)
        );
    }

    #[test]
    fn level_9_turns_the_shredder_into_a_second_well_and_brings_two_turquoise_balls() {
        let setup = Level(9).setup();
        assert_eq!(setup.red_shredder, None);
        assert_eq!(
            setup.gravity_wells[1].place,
            Level(8).setup().red_shredder.unwrap()
        );
        assert_eq!(setup.turquoise_balls.len(), 2);
    }

    #[test]
    fn green_waves_only_come_on_levels_with_timed_waves() {
        for (index, setup) in LEVELS.iter().enumerate() {
            if setup.red_waves_before_green.is_some() {
                assert!(setup.timed_waves, "level {}", index + 1);
            }
        }
    }
}
