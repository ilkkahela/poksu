//! The rules: balls lose a life when they hit a wall, and a round (one level, see `levels.rs`)
//! ends when one side is gone.
//!
//! - The player starts a run with 5 lives, and carries what's left from level to level, plus three
//!   for every cleared level. Out of lives: game over, and the next run starts at level 1.
//! - Each adversary (red, green and turquoise balls) has 2 lives: the first hit only darkens it,
//!   the second finishes it. One in a thinking cap takes a hit more: the first only knocks the
//!   cap off (see `thinking_caps.rs`). When all adversaries are gone, the level is cleared.
//! - After a wall hit that isn't fatal, the ball blinks for a moment, and further wall hits don't count.
//! - Touching spikes (see `spikes.rs`) knocks an adversary out at once, blinking or not. The player
//!   is thrown back out instead, for one life, like a wall hit.
//! - Each level starts with a text explaining what's new in it. The balls appear when you press
//!   Space (or Enter, or the gamepad's bottom button).
//! - Clearing a level shows how long it took.
//! - Game over shows how many adversaries you knocked out first, so a near miss feels like progress.
//! - When the round is over, press Space (or Enter, or the gamepad's bottom button) to go on.
//! - Escape quits at any time.

use std::time::Duration;

use bevy::prelude::*;

use crate::adversary::Adversary;
use crate::levels::{LEVELS, LIVES_PER_CLEARED_LEVEL, Level, PlayerLives, award_extra_lives};
use crate::physics::{Body, PhysicsStep, WallHit};
use crate::player::Player;
use crate::powerups::DropsPowerup;
use crate::spikes::Shredded;
use crate::thinking_caps::ThinkingCap;

/// The level's intro text stays up at least this long before a key press starts the level.
/// Besides keeping a key held from the last round from skipping it, it gives the window time to
/// finish going fullscreen: during the first moments after launch the window is still small,
/// and balls spawned then would be squeezed against walls that are about to move.
const GET_READY_TIME: Duration = Duration::from_secs(1);

/// After losing a life (to a wall or either spikes), the yellow ball can't lose another for this long.
const PLAYER_RECOVERY_TIME: Duration = Duration::from_millis(1600);
/// Enemies recover much quicker than yellow, and without blinking (the user asked for both).
const ADVERSARY_RECOVERY_TIME: Duration = Duration::from_millis(400);
const BLINKS_PER_SECOND: f32 = 8.0;
/// Each time an adversary loses a life, its color moves this fraction of the way toward black.
/// 0.3 keeps a red ball clearly red, just darker.
const DAMAGE_DARKENING: f32 = 0.3;

const MESSAGE_FONT_SIZE: f32 = 48.0;
/// Level intros have more lines, so they're a bit smaller.
const INTRO_FONT_SIZE: f32 = 34.0;
const MESSAGE_COLOR: Color = Color::srgb(0.95, 0.95, 0.9);
/// Messages are drawn above everything else.
const MESSAGE_Z: f32 = 10.0;

pub struct GamePlugin;

/// Where balls lose lives. Anything that deals damage (by sending `WallHit` or `Shredded`) runs
/// before it, so the damage counts in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct LoseLives;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .add_message::<LifeLost>()
            .init_resource::<KnockoutCount>()
            .add_systems(
                OnEnter(GameState::Playing),
                (start_round_clock, reset_knockout_count),
            )
            .add_systems(
                Update,
                (lose_lives.in_set(LoseLives), end_round_when_a_side_is_gone)
                    .chain()
                    .after(PhysicsStep)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Update, (recover_from_hits, quit_on_escape))
            .add_systems(OnEnter(GameState::GetReady), start_get_ready_timer)
            .add_systems(
                Update,
                start_round_when_ready.run_if(in_state(GameState::GetReady)),
            )
            .add_systems(
                Update,
                play_again_on_key
                    .run_if(in_state(GameState::Won).or_else(in_state(GameState::Lost))),
            )
            .add_systems(OnEnter(GameState::GetReady), show_level_intro)
            .add_systems(
                OnEnter(GameState::Won),
                show_win_message.after(award_extra_lives),
            )
            .add_systems(OnEnter(GameState::Lost), show_loss_message)
            .add_systems(OnExit(GameState::Won), clear_arena)
            .add_systems(OnExit(GameState::Lost), clear_arena);
    }
}

/// A round goes `GetReady` (the level's intro) → `Playing` → `Won` or `Lost`, and Space goes back
/// to `GetReady` for the next level (or level 1 after a loss: see `levels.rs`).
/// Entering `Playing` spawns the balls: the player and adversary plugins do that.
#[derive(States, Default, Debug, Clone, PartialEq, Eq, Hash)]
pub enum GameState {
    #[default]
    GetReady,
    Playing,
    Won,
    Lost,
}

/// How many wall hits a ball can take. At zero it's gone.
#[derive(Component)]
pub struct Lives(pub u32);

/// Sent when a ball loses a life (against a wall or on spikes), or its thinking cap, so it can
/// explode (see `explosions.rs`).
#[derive(Message)]
pub struct LifeLost {
    pub position: Vec2,
    pub radius: f32,
    /// The ball's color just before the hit.
    pub color: Color,
    /// `true` if that was its last life.
    pub knocked_out: bool,
    /// What powerup the ball may leave behind when knocked out, if any (see `powerups.rs`).
    pub drops_powerup: Option<DropsPowerup>,
}

/// When the current round started, in game-clock seconds.
#[derive(Resource)]
struct RoundStartSeconds(f32);

/// How many adversaries the player has knocked out this round. Counted rather than worked out
/// from how many are left, because more red balls can arrive mid-round (see `reinforcements.rs`).
#[derive(Resource, Default)]
struct KnockoutCount(u32);

/// Counts down the least time the level intro stays up.
#[derive(Resource)]
struct GetReadyTimer(Timer);

/// A ball that was just hit: it can't lose another life until the timer runs out. The yellow
/// ball blinks meanwhile; enemies don't.
#[derive(Component)]
struct Recovering {
    timer: Timer,
    blinks: bool,
}

impl Recovering {
    fn after_hit(is_adversary: bool) -> Self {
        let (recovery_time, blinks) = if is_adversary {
            (ADVERSARY_RECOVERY_TIME, false)
        } else {
            (PLAYER_RECOVERY_TIME, true)
        };
        Self {
            timer: Timer::new(recovery_time, TimerMode::Once),
            blinks,
        }
    }
}

/// What losing a life needs to know about a ball: its lives, where and how big it is (for the
/// explosion), its material (to darken an adversary), what powerup it may drop, whether it's an
/// adversary (to count knockouts), whether it's still recovering from a wall hit, and whether it
/// wears a thinking cap (that takes the hit instead).
type DamageableBall = (
    &'static mut Lives,
    &'static Transform,
    &'static Body,
    &'static MeshMaterial2d<ColorMaterial>,
    Option<&'static DropsPowerup>,
    Has<Adversary>,
    Has<Recovering>,
    Has<ThinkingCap>,
);

/// How much a hit takes.
enum Damage {
    /// A wall hit: one life, and none while the ball is still recovering from the last one.
    OneLife,
    /// Spikes: every life, recovering or not.
    AllLives,
}

/// Wall hits and spikes take lives. A ball that runs out is knocked out: it's removed, and
/// `LifeLost` tells the explosions and powerups about it.
fn lose_lives(
    mut wall_hits: MessageReader<WallHit>,
    mut shredded: MessageReader<Shredded>,
    mut balls: Query<DamageableBall>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut lost_lives: MessageWriter<LifeLost>,
    mut knockouts: ResMut<KnockoutCount>,
    mut commands: Commands,
) {
    let wall_damage = wall_hits.read().map(|hit| (hit.body, Damage::OneLife));
    let spike_damage = shredded.read().map(|shred| (shred.ball, Damage::AllLives));

    for (ball, damage) in wall_damage.chain(spike_damage) {
        // Balls without lives don't take damage.
        let Ok((
            mut lives,
            transform,
            body,
            material,
            drops_powerup,
            is_adversary,
            recovering,
            wears_thinking_cap,
        )) = balls.get_mut(ball)
        else {
            continue;
        };

        // Already knocked out earlier this frame (say, by a wall and spikes at once): it's
        // removed at the end of the frame, and must not explode twice.
        if lives.0 == 0 {
            continue;
        }

        match damage {
            Damage::OneLife if recovering => continue,
            // The thinking cap takes the hit: it's knocked off, and the ball keeps its lives.
            Damage::OneLife if wears_thinking_cap => {}
            Damage::OneLife => lives.0 -= 1,
            Damage::AllLives => lives.0 = 0,
        }

        let color = materials
            .get(&material.0)
            .map_or(Color::WHITE, |material| material.color);
        lost_lives.write(LifeLost {
            position: transform.translation.truncate(),
            radius: body.radius,
            color,
            knocked_out: lives.0 == 0,
            drops_powerup: drops_powerup.copied(),
        });

        if lives.0 == 0 {
            if is_adversary {
                knockouts.0 += 1;
            }
            commands.entity(ball).despawn();
            continue;
        }

        // Survived: an adversary looks a bit battered. The yellow ball always stays yellow (the
        // user asked for it): its lives are in the HUD, and it blinks while it recovers.
        if wears_thinking_cap {
            // Not battered yet: it's a regular ball now, in its regular color (see `thinking_caps.rs`).
            commands.entity(ball).remove::<ThinkingCap>();
        } else if is_adversary && let Some(mut material) = materials.get_mut(&material.0) {
            material.color = material.color.mix(&Color::BLACK, DAMAGE_DARKENING);
        }
        commands
            .entity(ball)
            .insert(Recovering::after_hit(is_adversary));
    }
}

fn end_round_when_a_side_is_gone(
    players: Query<(), With<Player>>,
    adversaries: Query<(), With<Adversary>>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if players.is_empty() {
        next_state.set(GameState::Lost);
    } else if adversaries.is_empty() {
        next_state.set(GameState::Won);
    }
}

fn recover_from_hits(
    time: Res<Time>,
    mut balls: Query<(Entity, &mut Recovering, &mut Visibility)>,
    mut commands: Commands,
) {
    for (entity, mut recovering, mut visibility) in &mut balls {
        recovering.timer.tick(time.delta());

        if recovering.timer.is_finished() {
            if recovering.blinks {
                *visibility = Visibility::Inherited;
            }
            commands.entity(entity).remove::<Recovering>();
            continue;
        }

        if !recovering.blinks {
            continue;
        }

        // Alternate between shown and hidden, BLINKS_PER_SECOND times a second.
        let blink_phase = (recovering.timer.elapsed_secs() * BLINKS_PER_SECOND * 2.0) as u32;
        *visibility = if blink_phase.is_multiple_of(2) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

fn start_get_ready_timer(mut commands: Commands) {
    commands.insert_resource(GetReadyTimer(Timer::new(GET_READY_TIME, TimerMode::Once)));
}

fn start_round_when_ready(
    time: Res<Time>,
    mut timer: ResMut<GetReadyTimer>,
    keyboard: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    timer.0.tick(time.delta());

    if timer.0.is_finished() && go_on_pressed(&keyboard, &gamepads) {
        next_state.set(GameState::Playing);
    }
}

fn reset_knockout_count(mut knockouts: ResMut<KnockoutCount>) {
    knockouts.0 = 0;
}

fn start_round_clock(time: Res<Time>, mut commands: Commands) {
    commands.insert_resource(RoundStartSeconds(time.elapsed_secs()));
}

/// What's new in this level, and how many lives you have for it.
fn show_level_intro(level: Res<Level>, player_lives: Res<PlayerLives>, mut commands: Commands) {
    let text = format!(
        "{}\n\nLives: {}\nSpace: start",
        level.setup().intro,
        player_lives.0
    );
    spawn_message(&mut commands, text, INTRO_FONT_SIZE, &GameState::GetReady);
}

/// Show `text` in the middle of the screen until the game leaves `state`.
fn spawn_message(commands: &mut Commands, text: String, font_size: f32, state: &GameState) {
    commands.spawn((
        Text2d::new(text),
        TextFont {
            font_size: FontSize::Px(font_size),
            ..default()
        },
        TextColor(MESSAGE_COLOR),
        TextLayout::justify(Justify::Center),
        Transform::from_xyz(0.0, 0.0, MESSAGE_Z),
        DespawnOnExit(state.clone()),
    ));
}

/// "Level cleared", with the time it took. Runs after the extra lives are awarded, so it can show them.
fn show_win_message(
    time: Res<Time>,
    round_start: Res<RoundStartSeconds>,
    level: Res<Level>,
    player_lives: Res<PlayerLives>,
    mut commands: Commands,
) {
    let seconds = time.elapsed_secs() - round_start.0;

    let text = if level.is_last() {
        format!(
            "You beat all {} levels!\nLevel {} cleared in {seconds:.1} s.\n\
             Space: play again from level 1    Esc: quit",
            LEVELS.len(),
            level.0
        )
    } else {
        format!(
            "Level {} cleared in {seconds:.1} s!\n\
             +{LIVES_PER_CLEARED_LEVEL} lives, now {}\nSpace: level {}    Esc: quit",
            level.0,
            player_lives.0,
            level.0 + 1
        )
    };
    spawn_message(&mut commands, text, MESSAGE_FONT_SIZE, &GameState::Won);
}

/// "Game over", with how far you got. Seeing how close you came makes you want to try again.
fn show_loss_message(
    adversaries: Query<(), With<Adversary>>,
    knockouts: Res<KnockoutCount>,
    level: Res<Level>,
    mut commands: Commands,
) {
    let how_far = match adversaries.iter().count() {
        0 => "But you took the last one down with you!".to_string(),
        1 => "Only one left. So close!".to_string(),
        left => format!("You knocked out {}, {left} left.", knockouts.0),
    };

    let text = format!(
        "Game over at level {}!\n{how_far}\nSpace: start again from level 1    Esc: quit",
        level.0
    );
    spawn_message(&mut commands, text, MESSAGE_FONT_SIZE, &GameState::Lost);
}

fn play_again_on_key(
    keyboard: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if go_on_pressed(&keyboard, &gamepads) {
        next_state.set(GameState::GetReady);
    }
}

/// Space, Enter, or any gamepad's bottom button, pressed just now.
fn go_on_pressed(keyboard: &ButtonInput<KeyCode>, gamepads: &Query<&Gamepad>) -> bool {
    let key_pressed = keyboard.any_just_pressed([KeyCode::Space, KeyCode::Enter]);
    let button_pressed = gamepads
        .iter()
        .any(|gamepad| gamepad.just_pressed(GamepadButton::South));

    key_pressed || button_pressed
}

/// Remove the balls left over from the last round, so the next one starts fresh.
fn clear_arena(balls: Query<Entity, With<Body>>, mut commands: Commands) {
    for ball in &balls {
        commands.entity(ball).despawn();
    }
}

fn quit_on_escape(keyboard: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keyboard.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}
