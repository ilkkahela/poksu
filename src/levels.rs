//! Levels: eight of them, each adding one new kind of trouble, from two red balls up to an
//! intense gravity well.
//!
//! A run starts at level 1 with `STARTING_LIVES` for the yellow ball. Every cleared level gives
//! one more life, and the lives left carry over to the next level (powerups don't: each level
//! starts with a fresh, unpowered yellow ball). Losing the last life ends the run, and so does
//! clearing level 8: either way, the next run starts over from level 1.
//!
//! Each level opens with a short text explaining what's new (see `game.rs`). The spawning code in
//! the other plugins reads `Level::setup()` to know what to put on the field.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::arena::Arena;
use crate::game::{GameState, Lives};
use crate::player::Player;
use crate::spikes::SpikesPlace;

/// The yellow ball's lives at the start of a run.
const STARTING_LIVES: u32 = 5;

/// What's on the field in one level.
pub struct LevelSetup {
    pub red_balls: usize,
    pub green_balls: usize,
    pub turquoise_ball: bool,
    /// The red spiky star that shreds any enemy touching it (see `spikes.rs`). `None`: no shredder.
    pub red_shredder: Option<SpikesPlace>,
    /// The magenta spiky star that also pulls every ball in (see `spikes.rs`). `None`: no
    /// gravity well.
    pub gravity_well: Option<WellSetup>,
    /// Where the yellow ball starts: clear of the spikes and the gravity well's worst pull.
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
/// Level 8's gravity well sits just 146 px below and left of the usual start, barely outside
/// yellow's point of no return: it would be dragged in at once. Up here it's ~400 px from the
/// well (pull ~310 px/s², a tenth of its thrust), as far as the usual start was from level 8's
/// well when it sat below the middle. Measured with no input: dragged in after ~1 s from 300 px.
const LEVEL_8_PLAYER_START: Vec2 = Vec2::new(-200.0, 250.0);

/// Level 7's gravity well: about 40% as strong as level 8's.
const MILD_GRAVITY: f32 = 2.0e7;
/// Level 8's gravity well: felt everywhere, violent up close.
const INTENSE_GRAVITY: f32 = 5.0e7;

pub const LEVELS: [LevelSetup; 8] = [
    LevelSetup {
        red_balls: 2,
        green_balls: 0,
        turquoise_ball: false,
        red_shredder: None,
        gravity_well: None,
        player_start: PLAYER_START,
        intro: "Level 1\n\
                Mash red balls to the walls, arrow keys to move.",
    },
    LevelSetup {
        red_balls: 4,
        green_balls: 0,
        turquoise_ball: false,
        red_shredder: None,
        gravity_well: None,
        player_start: PLAYER_START,
        intro: "Level 2\n\
                More adversaries, plus balls provide more mass and punch.",
    },
    LevelSetup {
        red_balls: 4,
        green_balls: 1,
        turquoise_ball: false,
        red_shredder: None,
        gravity_well: None,
        player_start: PLAYER_START,
        intro: "Level 3\n\
                Beefy green one.",
    },
    LevelSetup {
        red_balls: 4,
        green_balls: 2,
        turquoise_ball: false,
        red_shredder: None,
        gravity_well: None,
        player_start: PLAYER_START,
        intro: "Level 4\n\
                Two green balls. When only heavy balls are left,\n\
                new red balls appear: knock them out for bonuses and bulk up.",
    },
    LevelSetup {
        red_balls: 4,
        green_balls: 2,
        turquoise_ball: true,
        red_shredder: None,
        gravity_well: None,
        player_start: PLAYER_START,
        intro: "Level 5\n\
                The turquoise ball: the biggest, heaviest and slowest of all.\n\
                Knock it out for a huge bonus.",
    },
    LevelSetup {
        red_balls: 4,
        green_balls: 2,
        turquoise_ball: true,
        red_shredder: Some(SpikesPlace::AboveMiddle),
        gravity_well: None,
        player_start: PLAYER_START,
        intro: "Level 6\n\
                The red shredder knocks out any enemy that touches it.\n\
                Enemies steer clear of it, but a dazed ball can't: smash them in.\n\
                It throws you back like a wall does, and that costs a life.",
    },
    LevelSetup {
        red_balls: 4,
        green_balls: 2,
        turquoise_ball: true,
        red_shredder: Some(SpikesPlace::AboveMiddle),
        gravity_well: Some(WellSetup {
            gravity: MILD_GRAVITY,
            place: SpikesPlace::BelowMiddle,
        }),
        player_start: PLAYER_START,
        intro: "Level 7\n\
                The magenta gravity well pulls every ball in and shreds enemies.\n\
                It punches you back out, but that costs a life.\n\
                Keep thrusting to stay clear. Dazed balls can't fight it.",
    },
    LevelSetup {
        red_balls: 4,
        green_balls: 2,
        turquoise_ball: true,
        // In opposite corners: the well on yellow's side, the shredder on the enemies'.
        red_shredder: Some(SpikesPlace::TopRightCorner),
        gravity_well: Some(WellSetup {
            gravity: INTENSE_GRAVITY,
            place: SpikesPlace::BottomLeftCorner,
        }),
        player_start: LEVEL_8_PLAYER_START,
        // Short lines: a long one would run over the shredder in the top right corner.
        intro: "Level 8\n\
                The gravity well got stronger.\n\
                The spikes moved into the corners.\n\
                Slip past them, if you're quick.",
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
            .add_systems(OnEnter(GameState::Won), award_extra_life)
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

/// Clearing a level earns a life on top of the ones the yellow ball has left.
pub fn award_extra_life(
    player: Query<&Lives, With<Player>>,
    mut player_lives: ResMut<PlayerLives>,
) {
    if let Ok(lives) = player.single() {
        player_lives.0 = lives.0 + 1;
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
/// (after a cleared level that includes the extra life), and none after game over.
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

    #[test]
    fn levels_count_from_one_and_the_last_is_eight() {
        assert_eq!(Level::default().0, 1);
        assert_eq!(Level(1).setup().red_balls, 2);
        assert!(Level(8).is_last());
        assert!(!Level(7).is_last());
    }

    #[test]
    fn the_last_two_levels_have_a_mild_then_an_intense_gravity_well() {
        let well_strength = |level| {
            Level(level)
                .setup()
                .gravity_well
                .as_ref()
                .map(|w| w.gravity)
        };
        assert_eq!(well_strength(8), Some(INTENSE_GRAVITY));
        assert_eq!(well_strength(7), Some(MILD_GRAVITY));
        assert_eq!(well_strength(6), None);
    }

    #[test]
    fn the_last_level_moves_the_spikes_into_opposite_corners() {
        let place = |level| Level(level).setup().gravity_well.map(|w| w.place);
        assert_eq!(place(7), Some(SpikesPlace::BelowMiddle));
        assert_eq!(place(8), Some(SpikesPlace::BottomLeftCorner));
        assert_eq!(
            Level(8).setup().red_shredder,
            Some(SpikesPlace::TopRightCorner)
        );
    }
}
