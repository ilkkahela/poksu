//! Poksu: a yellow ball against red, green and turquoise ones: each side tries to knock the other
//! into the walls. Nine levels, each adding something new, up to two intense gravity wells.
//!
//! Controls: WASD / arrow keys, or a gamepad's left stick. Space starts a level and goes on after
//! one, Escape quits.
//!
//! The code is split into small plugins:
//! - `arena`     – the camera and the walls (the screen edges)
//! - `physics`   – generic motion: thrust, drag, velocity, and bouncing off walls and each other
//! - `player`    – the yellow ball and how input steers it
//! - `adversary` – how enemy balls hunt the player, and the small red balls
//! - `heavy_balls` – the green and turquoise balls: heavy, slow, and can't be smashed
//! - `game`      – lives, winning, losing and starting over
//! - `levels`    – the nine levels: what each one has and where, its intro text, lives between levels
//! - `face`      – silly faces that slide toward where a ball is going
//! - `smash`     – hard hits from the yellow ball knock red balls back and daze them
//! - `spikes`    – spiky stars fixed in place that knock out any ball touching them
//! - `explosions` – a ball that loses a life bursts into particles
//! - `meteor_trail` – a fiery tail behind the yellow ball when it's fast enough for a violent hit
//! - `powerups`  – knocked-out enemies sometimes drop a powerup that makes the yellow ball heavier
//! - `reinforcements` – when only heavy balls are left, new red (later green) balls materialize

mod adversary;
mod arena;
mod explosions;
mod face;
mod game;
mod heavy_balls;
mod levels;
mod meteor_trail;
mod physics;
mod player;
mod powerups;
mod random;
mod reinforcements;
mod smash;
mod spikes;

use bevy::prelude::*;
use bevy::window::{MonitorSelection, WindowMode};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Poksu".into(),
                mode: WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
                ..default()
            }),
            ..default()
        }))
        .add_plugins((
            arena::ArenaPlugin,
            physics::PhysicsPlugin,
            player::PlayerPlugin,
            adversary::AdversaryPlugin,
            heavy_balls::HeavyBallsPlugin,
            game::GamePlugin,
            levels::LevelsPlugin,
            face::FacePlugin,
            smash::SmashPlugin,
            spikes::SpikesPlugin,
            explosions::ExplosionsPlugin,
            meteor_trail::MeteorTrailPlugin,
            powerups::PowerupsPlugin,
            reinforcements::ReinforcementsPlugin,
        ))
        .run();
}
