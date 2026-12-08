//! The thinking caps' punch: once one is close to the yellow ball and on its final run at it (see
//! `tactics.rs`), it commits. Its thruster works `PUNCH_THRUST` times as hard for `PUNCH_SECONDS`:
//! it lunges, and hits much harder. After that it needs `PUNCH_COOLDOWN_SECONDS` before the next.
//!
//! The extra thrust raises its own top speed too, so a punching ball is still in control (see
//! `physics::is_reeling`): its hit gets the usual kick, and a red one can still be smashed. And it's
//! all in: while punching it doesn't swerve from walls or other enemies (only from spikes and
//! gravity wells, see `chase_player`).

use std::time::Duration;

use bevy::prelude::*;

use crate::adversary;
use crate::physics::{PhysicsStep, Thruster};
use crate::tactics;

/// While punching, the thruster pushes this many times as hard as usual.
const PUNCH_THRUST: f32 = 2.0;
/// How long a punch lasts. A red ball punching from 900 px/s covers about 380 px in that time and
/// gets up to about 1500 px/s.
const PUNCH_SECONDS: f32 = 0.3;
/// After a punch, this long before the next one.
const PUNCH_COOLDOWN_SECONDS: f32 = 1.5;

pub struct PunchPlugin;

impl Plugin for PunchPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            drive_punches
                .after(tactics::plan_moves)
                .before(adversary::chase_player)
                .before(PhysicsStep),
        );
    }
}

/// A punch, from its start to the end of its cooldown.
#[derive(Component)]
pub struct Punch {
    since_start: Timer,
    /// The ball's usual thrust, to go back to.
    normal_acceleration: f32,
}

impl Punch {
    /// A punch by a ball whose thruster usually gives `normal_acceleration`.
    pub fn new(normal_acceleration: f32) -> Self {
        Punch {
            since_start: Timer::from_seconds(
                PUNCH_SECONDS + PUNCH_COOLDOWN_SECONDS,
                TimerMode::Once,
            ),
            normal_acceleration,
        }
    }

    /// Still lunging, not cooling down yet.
    pub fn is_thrusting(&self) -> bool {
        self.since_start.elapsed_secs() < PUNCH_SECONDS
    }

    /// How hard the ball's thruster pushes now.
    fn acceleration(&self) -> f32 {
        if self.is_thrusting() {
            self.normal_acceleration * PUNCH_THRUST
        } else {
            self.normal_acceleration
        }
    }

    fn advance(&mut self, delta: Duration) {
        self.since_start.tick(delta);
    }

    fn is_over(&self) -> bool {
        self.since_start.is_finished()
    }
}

/// The thruster of a punching ball works harder while the punch lasts, then goes back to normal.
/// After the cooldown, the punch is done.
fn drive_punches(
    time: Res<Time>,
    mut punches: Query<(Entity, &mut Punch, &mut Thruster)>,
    mut commands: Commands,
) {
    for (ball, mut punch, mut thruster) in &mut punches {
        punch.advance(time.delta());

        let acceleration = punch.acceleration();
        if thruster.max_acceleration != acceleration {
            thruster.max_acceleration = acceleration;
        }
        if punch.is_over() {
            commands.entity(ball).remove::<Punch>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_punch_doubles_the_thrust_briefly_then_cools_down() {
        let mut punch = Punch::new(2640.0);
        assert_eq!(punch.acceleration(), 5280.0);

        punch.advance(Duration::from_secs_f32(0.31));
        assert_eq!(punch.acceleration(), 2640.0);
        assert!(!punch.is_over());

        punch.advance(Duration::from_secs_f32(1.5));
        assert!(punch.is_over());
    }
}
