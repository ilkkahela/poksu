# Poksu

A small fullscreen 2D Bevy game in eight levels. The player steers a yellow ball with acceleration
physics; red adversary balls and, from level 3, "heavy balls" (green, then a bigger turquoise one) try
to knock it into the screen edges. Yellow has 5 lives at the start of a run (one per wall hit) and
gains one per cleared level; each enemy dies on its second wall hit. Heavy balls are slow bruisers
that can't be smashed and beat a fresh yellow in a slow shove, but a fast hit jolts them away (much
harder while yellow is thrusting). When only heavy balls are left, new red balls materialize, so yellow
can power up. Red balls can't stand each other: when two collide they pop violently apart, and a red
ball that hits a heavy ball is flung away dazed while the heavy ball recoils (lure them together).
Heavy balls that bump pop apart too, but much less far.
Balls bounce off each other and the walls (no spin, no friction).
A hard hit from yellow smashes a red ball: extra knockback and a daze, so it can be driven into a wall.
A ball that loses a life bursts into particles; knocked-out enemies sometimes drop a powerup that makes
yellow heavier and bigger (green drops a stronger one, turquoise always drops a huge one). Two small spiky stars sit fixed above
and below the middle (in opposite corners on level 8) and knock out any enemy that touches them: a red "shredder" (it throws yellow back
like a wall, for one life), and a magenta one that is also a gravity well pulling every ball in
(inverse square: felt everywhere, violent up close; it punches yellow violently back out, for one life). Enemies steer around them, so the player has to smash them in. Clear times and near-miss messages keep you playing.

## Priorities

1. **Readable for humans above all.** Code should read like an explanation: descriptive names
   (`approach_speed`, `bounce_impulse`, `attack_point`), short single-purpose systems, and comments
   that say *why*, not what. Prefer clear over clever. Keep this style in every change.
2. **Smooth.** All motion must be frame-rate independent (scale by `time.delta_secs()`, use
   exponential decay `exp(-drag * dt)` for drag, never `1.0 - drag * dt`). Don't count frames for
   timing: the user's monitor runs at ~144 Hz, not 60.
3. **Performant.** Keep systems lean; avoid needless writes (e.g. `set_if_neq` on resources).

## Commands

```sh
cargo run              # play (debug build is smooth: dependencies are fully optimized)
cargo run --release    # fastest build
cargo test             # physics unit tests
cargo clippy --all-targets
```

- The first build compiles Bevy and takes ~20 minutes; later builds only recompile our code.
- Keep the build clean of warnings and clippy lints, and run `cargo fmt`.
- **Disk space is tight on this machine.** Each debug link writes a ~1.2 GB binary and old copies pile
  up in `target/debug`. A full disk shows up as `ld terminated with signal 7 [Bus error]` or a killed
  `cargo build`. Fix with `cargo clean -p poksu` (removes only our crate's output, keeps the compiled
  Bevy libraries, so the next build takes ~20 s instead of ~20 min). Check with `df -h /`.

## Versions

- Bevy **0.19.1**, only the `2d` feature (`default-features = false`). Text uses `Text2d` (no `ui` feature).
- Bevy 0.20 exists but needs Rust 1.97.1; the installed toolchain is 1.96.1. Don't upgrade Bevy
  without upgrading Rust first (and ask the user before changing their toolchain).
- `fastrand` 2 for random numbers (powerup drops): Bevy already depends on it, so it adds no build time.
- `Cargo.toml` sets `opt-level = 1` for our crate and `3` for dependencies in dev builds.

## Layout

Each module is one Bevy plugin, registered in `src/main.rs` (except `random.rs`, a plain helper).

| File | Responsibility |
|---|---|
| `src/main.rs` | Fullscreen window (borderless, primary monitor) and plugin list |
| `src/arena.rs` | Camera, background color, and the `Arena` resource (half the window size; walls follow resizes) |
| `src/physics.rs` | Generic motion for round `Body` entities: thrust, drag, ball-ball and wall bounces, `BodyHit` / `WallHit` messages. Unit tests. |
| `src/player.rs` | Yellow ball: tuning, spawning, keyboard/gamepad input → `Steering` |
| `src/adversary.rs` | `Adversary` (any enemy) + shared AI → `Steering`; red balls (`RedBall`): tuning, `red_ball(position)` + `red_ball_look(..)` bundles, popping apart on red-red hits |
| `src/heavy_balls.rs` | Green and turquoise balls (`HeavyBall`, an `Adversary`): per-kind tuning tables (`GREEN`, `TURQUOISE`), spawning, flinging red balls that hit them, heavy-heavy pops, normally distributed jitter |
| `src/game.rs` | `GameState` (GetReady / Playing / Won / Lost), `Lives`, recovery blink, level intro and end messages, Escape to quit |
| `src/levels.rs` | `LEVELS` table (`LevelSetup` per level: counts, spikes, well gravity, intro text), `Level` and `PlayerLives` resources, level/lives HUD |
| `src/face.rs` | Faces for balls: `Eyes::Googly` (player) and `Eyes::Beady` (adversary), built by an observer |
| `src/smash.rs` | Yellow's hard hits: smashing red (knockback, `Dazed`, dizzy stars) and jolting heavy balls (no daze). Sets the gizmo line width |
| `src/explosions.rs` | Particle explosion when a ball loses a life (`LifeLost`). Purely cosmetic |
| `src/powerups.rs` | `DropsPowerup` on enemies; floating powerups; yellow picks them up and gets heavier and bigger |
| `src/meteor_trail.rs` | `MeteorTrail`: fiery ember tail behind yellow while it's fast enough for a kicked hit. Purely cosmetic |
| `src/reinforcements.rs` | When only heavy balls are left, red balls materialize (grow in under a closing ring) |
| `src/spikes.rs` | `Spikes`: fixed spinning spiky stars (custom star mesh); touching one shreds an enemy (`Shredded`, all lives lost) and throws yellow back for one life. The magenta one is also a `GravityWell` |
| `src/random.rs` | `standard_normal()` (Box-Muller over `fastrand`), for normally distributed randomness. Unit test |

### Frame order (all in `Update`)

1. `fit_arena_to_window`, `steer_player`, `chase_player`, `pull_balls_into_gravity_wells`: run `.before(PhysicsStep)`
2. `PhysicsStep` (chained): `apply_thrust` → `accelerate` → `apply_drag` → `limit_speed` → `move_bodies`
   → `collide_bodies` → `collide_with_walls`
3. `.after(PhysicsStep)`: `place_face`, `wobble_pupils`, `pop_apart_when_red_balls_collide`, `fling_red_balls_off_heavy_ones` → `jitter_balls_bouncing_off_heavy_ones` → `pop_apart_when_heavy_balls_collide`,
   `smash_red_balls`, `jolt_heavy_balls`, `wear_off_daze`, `draw_dizzy_stars`, `explode_on_lost_life`, `move_particles`,
   `drop_powerups` → `float_powerups` → `collect_powerups` → `draw_powerup_rings`, and (only while `Playing`) `lose_lives` (in the `LoseLives` set) → `end_round_when_a_side_is_gone`
   `drop_embers` → `burn_out_embers`,
   `shred_balls_touching_spikes` (`.before(LoseLives)`), `spin_spikes`, `draw_gravity_well_rings`, `update_hud`,
   and `count_down_while_only_heavy_balls_are_left` → `call_in_reinforcements` → `materialize` → `draw_materializing_rings`

Anything that steers a body goes before `PhysicsStep`; anything that reacts to the final position goes after it.

## Physics model (`src/physics.rs`)

- `Body { radius, mass, drag, bounciness }`. Adding a `Body` automatically adds
  `Velocity`, `Acceleration` and `Transform` (required components).
- `Thruster { max_acceleration }` + `Steering` (length 0..1): controllers (input, AI) only ever write
  `Steering`; `apply_thrust` turns it into `Acceleration`. Anything that wants to show a ball's
  intent (like the googly pupils) reads `Steering`.
- Units: pixels, seconds. One world unit = one logical pixel (default `Camera2d`).
- No explicit top speed: it settles at `max_acceleration / drag`. An optional `SpeedLimit(px/s)`
  component hard-caps speed (`limit_speed`, in `PhysicsStep` after drag and before moving, so boosts
  added after last frame's physics are capped before they take effect). Red balls have 2500.
- **Reeling**: a body with a `Thruster` going faster than `REELING_MARGIN` (1.1) × its own top speed is
  still flying from an earlier hit (`is_reeling`). `BodyHit.under_control` is `false` if either ball was
  reeling just before contact. All violent extras require it: the kick here, and the smash, green
  jolt, red-red pop, heavy-heavy pop and red-heavy fling (each starts with `if !hit.under_control { continue; }`).
  Why: extras stacked on a ball that was already flying made a red caught between yellow and green
  ping-pong faster and faster (measured 15,000 px/s within 0.3 s). Keep this gate on any new extra.
- **No spin and no friction**: balls never rotate (`Transform.rotation` stays identity), and a contact
  only changes velocity along the contact normal. Spin, friction and spin trails were removed at the
  user's request; don't add them back unasked.
- **Every contact goes through `resolve_contact(a, b, normal, bounciness)`**, with each side
  described by a `ContactSide` (velocity, inverse mass). A wall is a `ContactSide::wall()`: zero
  inverse mass, so it never moves. The bounce is an impulse that reverses the approach speed, scaled by
  `1 + bounciness`. Skipped (returns `None`) if the sides are already separating; otherwise returns
  `Some(approach speed)`.
- Ball-ball: overlapping pairs are pushed apart (the lighter one moves more), then resolved with the
  average of both bodies' bounciness. Hits at `impact_speed ≥ MIN_KICK_SPEED` (350, same as a smash) then get
  `kick_apart`: an extra equal-and-opposite impulse of `BALL_HIT_KICK` (0.8) × impact speed, so balls
  separate at (bounciness + 0.8) × approach speed: faster than they came (deliberately violent; the
  user asked for it). Momentum is kept. Walls get no kick. The threshold keeps slow shoving calm
  (tested with the earlier mass-14 green: starting in contact, both thrusting: green slowly wins, ~30 px/s, no bouncing).
  A real ram (yellow and green charging from 300 px apart) gives one jolt; after that green is
  reeling (no more extras) and the bounce jitter sends them apart. Real hits send `BodyHit { a, b, normal, impact_speed }`
  (`normal` points from `a` to `b`), so gameplay code can react without the physics knowing about it.
- Walls: corners are two separate wall contacts. `collide_with_walls` sends at most one
  `WallHit { body }` message per body per frame, only for real hits (moving into the wall).
- Tests: only a body faster than its own top speed is reeling; sliding along a wall keeps sideways speed; moving away from a wall is not a hit; equal balls
  swap speeds in a perfect head-on bounce; collisions keep total momentum; kicked balls separate at
  (bounciness + kick) × approach speed and keep momentum.
  Keep these passing when changing the contact code.

## Player and adversaries

| | Player (`player.rs`) | Red ball (`adversary.rs`) | Green ball (`heavy_balls.rs`) | Turquoise ball (`heavy_balls.rs`) |
|---|---|---|---|---|
| Count | 1 | per level: 2 (level 1), else 4 | per level: 0, 1 (level 3), 2 (4+) | per level: 1 (5+) |
| Look | yellow, radius 18, `Eyes::Googly` | red, radius 12, `Eyes::Beady` (small solid black dot eyes, angry eyebrows) | green, radius 30, `Eyes::Beady` | turquoise, radius 40, `Eyes::Beady` |
| Mass | 3.6 (grows with powerups) | 0.83 | 16.8 | 28 |
| Acceleration / drag | 3500 / 2.5 (top speed 1400 px/s) | 2000 / 2.5 (top speed 800 px/s) | 850 / 2.5 (top speed 340 px/s) | 600 / 2.5 (top speed 240 px/s) |
| Bounciness | 0.75 | 0.9 | 0.5 | 0.4 |
| Lives | 5 per run, carried between levels, +1 per cleared level | 2 each | 2 each | 2 |
| Powerup drop | – | 30%, `Heavier` (×1.2 mass) | 40%, `MuchHeavier` (×1.5 mass) | 100%, `Huge` (×2 mass) |
| Jolt / recoil scale | – | – | 1.0 | 0.6 |
| Start | (-300, 0); level 8: (-200, 250) (`LevelSetup.player_start`) | first N of (300, ±80), (420, ±200) (none on y = 0) | one: (600, 0); two: (600, ±300) (`green_start_positions`) | (620, 0), behind the reds |

- Balance: the player is about 4.3× as heavy and 75% faster than each red ball, so it hits far
  harder (about 13× the kinetic energy at top speed). The green ball is the opposite: 4.7× as heavy
  as the player, so yellow bounces off it, and its thrust force (mass × acceleration = 14280) beats a
  fresh yellow's (12600) in a head-on shoving match; one small pickup (×1.2 → 15120) tips it.
  Tested with the earlier green (mass 14, acceleration 1000, force 14000): fresh yellow was pushed
  back ~30 px/s; after one `MuchHeavier` pickup (×1.5 → 18900) yellow drove green back ~100 px/s.
  The files hold independent numbers: retuning one does not change the others.
  Turquoise: force 28 × 600 = 16800, so yellow needs a big pickup (×1.5 → 18900) to out-push it.
- Marker components: every enemy has `Adversary` (AI, win condition, loss message count). Red ones
  also have `RedBall` (popping apart, being smashed); green and turquoise have `HeavyBall
  { knockback_scale }` (scales jolts and recoils; 1 green, 0.6 turquoise). Powerup drops are a
  `DropsPowerup` component on each enemy. Heavy balls differ only by their `HeavyBallKind` table:
  add a kind there (and to `KINDS`) rather than a new module.

- Player input: WASD / arrows plus every gamepad's left stick, summed and then **clamped** to length 1
  (not normalized), so diagonals aren't faster and a half-tilted stick gives half the push.
- Adversary AI (`chase_player`, shared by all enemies), every frame:
  1. `attack_point`: if it is on the arena-middle side of the player, charge the player (that pushes
     the player toward a wall); otherwise head for a spot `LINE_UP_DISTANCE` on the middle side first.
  2. `avoid_walls`: predict its position `LOOK_AHEAD_SECONDS` ahead; steer back in proportion to how
     far that goes past `WALL_SAFETY_MARGIN` from the walls.
  3. `avoid_spikes` (per `Spikes`): find the point of the path from now to `LOOK_AHEAD_SECONDS` ahead
     closest to the spikes (a fast ball's end point may already be past them). Inside
     keep-out distance + `SPIKE_SAFETY_MARGIN` (70) push (away + around) × danger × `SPIKE_AVOIDANCE`
     (1.5), where danger is 0 at the zone edge and 1 at the keep-out distance, and "around" is the
     perpendicular on the target's side. Why the sideways part: with the target right behind the
     spikes, pure push-away balances the pull and the ball stalls in front of them. Unit tests.
     Keep-out distance: `KILL_REACH + radius`; for a `GravityWell` at least
     `well.point_of_no_return(max_acceleration × WELL_THRUST_SHARE)` (0.5: where the pull takes half its
     thrust; at level 8: red ~220 px, green ~340, turquoise ~410). Why not the full-thrust point of no return:
     heavy balls kept there were knocked in by each other's pops (a green died in all 3 test runs).
  4. Wanted = (toward target + away from walls + around spikes), clamped to length 1. Then
     `hold_against_wells` = Σ away-from-well × `well.pull_at(distance)` / own `max_acceleration` (clamped to 1):
     exactly the thrust that cancels the pull. Steering = hold + wanted × (1 − |hold|). So a ball
     in control isn't dragged off course, only slowed near the well. Without it a green whose path to
     yellow passed 240 px from the well was pulled in. With no player, it just avoids walls and spikes.
  Measured (before the halving and the well; yellow parked just above the top spikes, so every attack
  line runs through them, 8 s): 1–2 enemies shredded with avoidance, 4–6 without. The remaining deaths come from shoves no steering
  beats (red pops and flings, heavy-heavy pops, wall bounces right next to the spikes). Dazed balls
  don't steer at all, so smashing a red into the spikes works; that's the intended skill.
- Red balls pop apart: `pop_apart_when_red_balls_collide` reads `BodyHit`; if both entities are
  red balls (`get_many_mut` on `With<RedBall>` succeeds; red-heavy hits are handled below), after the normal bounce each gets an extra `POP_SPEED`
  (1500 px/s) away from the other. This often throws one into a wall, which helps the player.
- Red hits a heavy ball: `fling_red_balls_off_heavy_ones` (in `heavy_balls.rs`) reads `BodyHit`; for a
  red-heavy pair, after the normal bounce the red ball gets `FLING_SPEED` (1800 px/s) away from the heavy
  one, its `Steering` cleared and `Dazed::default()` (so it can't steer back from the wall), and the heavy
  ball gets `RECOIL_SPEED` (600 px/s) × its `knockback_scale` the other way. Any red-green contact counts, however slow (but not while either is reeling).
- Bounce jitter: `jitter_balls_bouncing_off_heavy_ones` (after the fling) turns the velocity of any
  non-heavy ball that hits a heavy ball at ≥ `MIN_KICK_SPEED` by a random angle, normally distributed with standard deviation `JITTER_SPREAD`
  (0.2 rad ≈ 11°; `random_turn()`, `random::standard_normal()`); the user asked for it
  (first uniform ±20°, then normal). Why: the start positions put yellow, the front red and green on one line (y = 0), so
  charging right trapped the red in a 1D ping-pong (18 green-red bounces, and holding right won the
  round). With jitter: 1 bounce, the red squirts out sideways. Also breaks up yellow-green ram fights
  (one jolt, then they separate). Slow contacts (shoving) get no jitter.
- Heavy balls pop apart: `pop_apart_when_heavy_balls_collide` (any heavy-heavy contact while under
  control, like red-red) shoves both along the contact normal turned by `random_turn()`, each by
  `POP_IMPULSE` (8400) / its mass: green +500 px/s (coasts ~200 px), turquoise +300 px/s (~120 px),
  versus red's 1500 px/s. Equal and opposite, so momentum is kept. Asked for by the user: heavier
  means pushed less far. Measured: green at ~200 px/s into a resting turquoise → green back at ~480,
  turquoise shoved ~60 px. Greens chasing yellow side by side rear-end each other, and the front one
  gets popped forward (~800 px/s briefly).

## Rules (`src/game.rs`)

- `GameState`: `GetReady` (default: the level's intro text, `show_level_intro`) → `Playing` → `Won` / `Lost`
  → (Space, Enter or gamepad South: `go_on_pressed`) → `GetReady` of the next level (see Levels).
- `GetReady` waits for `go_on_pressed`, but only after `GET_READY_TIME` (1 s). That minimum has a
  technical reason too: right after launch the window is still 800×600 for a few frames before going
  fullscreen, and the `Arena` follows it. Balls spawned then would be squeezed against the small walls
  and lose lives. No balls exist during `GetReady` (the level's spikes do).
- Entering `Playing` spawns the balls (`spawn_player`, `spawn_adversaries` run `OnEnter(Playing)`).
  Exiting `Won` / `Lost` runs `clear_arena`, which despawns every `Body`.
- `lose_lives` reads `WallHit` (`Damage::OneLife`, ignored while `Recovering`) and `Shredded`
  (`Damage::AllLives`, even while `Recovering`); a ball already at 0 lives this frame is skipped so it
  can't explode twice. Balls with `Lives` lose a life.
  At zero they despawn. Otherwise an adversary's color is mixed `DAMAGE_DARKENING` (30%) of the way toward
  black (the yellow ball always stays yellow, at the user's request; its lives show in the HUD): clearly darker, still recognizably red (each ball has its own material for this). Don't use
  `Luminance::darker` here: it subtracts a fixed amount of lightness and turns red nearly black and it gets `Recovering`: blinks for `RECOVERY_TIME` (0.7 s) and can't lose
  another life meanwhile.
- Every lost life also sends `LifeLost { position, radius, color, knocked_out, drops_powerup }`
  (for the explosions and powerup drops).
- `end_round_when_a_side_is_gone`: no `Player` → `Lost`; no `Adversary` left (all red and heavy balls gone) → `Won`.
- Motivation: `show_win_message` (`.after(award_extra_life)`) shows the level's clear time (the
  round clock starts `OnEnter(Playing)`; the best-time record lines were removed at the user's request), the lives for the next level, or "You beat all 8 levels!" after level 8. `show_loss_message` ("Game over at level N") shows "So close!" when one
  enemy is left, otherwise "You knocked out N, M left." N is `KnockoutCount` (adversary knockouts this
  round, reset `OnEnter(Playing)`), counted rather than derived because reinforcements change the total.
- Messages are a `Text2d` with `DespawnOnExit(state)`, from `spawn_message(text, font_size, state)` (intros use the smaller `INTRO_FONT_SIZE`). Physics keeps running after the round ends,
  so the survivor can still roll around.
- Escape quits at any time (the game is fullscreen).

## Faces

- Built by an observer (`On<Add, Eyes>`), sized from the ball's
  `Body.radius`. All sizes in this file are fractions of the ball radius (or of the eye / pupil).
- Entity tree (each layer is `LAYER_STEP` above its parent in local z):
  ```
  Ball (Body, colored circle)                never rotates
  └── Face                                   slides on a spring
      ├── Googly: 2 × eye rim (dark circle)  mismatched sizes, see `GOOGLY_EYES`
      │           └── eye white
      │               └── Pupil              wobbles toward where the ball steers
      │                   └── glint          glossy highlight, moves with the pupil
      └── Beady:  2 × small solid black dot eye (no glint) and 2 × angry eyebrow (tilted rectangles)
  ```
- `place_face` slides each face toward its ball's direction of travel on a soft, bouncy spring
  (up to `FACE_MAX_SHIFT` × radius, reached at `SPEED_FOR_FULL_SHIFT`). At full speed the eyes bulge
  a little past the ball's edge on purpose. `Face.offset` is in screen pixels; balls never rotate,
  but a powered-up player is scaled, so the face's local translation is `offset / ball scale`.
- `wobble_pupils`: a spring per pupil (`PUPIL_STIFFNESS`, `PUPIL_DAMPING`) toward
  `ball's Steering × max_offset`. Sudden changes in the ball's velocity kick the pupils the other way
  (`PUPIL_INERTIA`), and pupils bounce off the rim of their eye (`PUPIL_RIM_BOUNCINESS`).
  Each `Pupil` stores its `ball` entity and that ball's previous velocity.
- Both the face and the pupils move with `spring_toward`, one step of a damped spring.

## Smash (`src/smash.rs`)

- The player's big move, and what makes one-on-one fights winnable: red balls steer away from walls,
  so they need to be knocked out of control. Only `RedBall`s are smashed: heavy balls are too big
  to daze, it gets jolted instead (below).
- `PlayerHit::find(hit, is_player)` sorts a `BodyHit` into player, other ball, and `away_from_player`.
- `smash_red_balls` reads `BodyHit`: a yellow-red hit with `impact_speed ≥ MIN_SMASH_SPEED` (350) gives the
  red ball `KNOCKBACK` (0.8) × impact speed extra velocity away from the player, clears its `Steering`,
  and inserts `Dazed::default()` (lasts `DAZE_TIME`, 1.2 s). Hitting a dazed ball again restarts the daze.
- `chase_player` skips `Dazed` balls (the `SteerableAdversary` filter), so they just glide.
- Tuned so a full-speed smash from mid-arena reaches the wall in the 1600×900 arena
  (measured before the ball-hit kick: knocked back at ~2300 px/s, hits the wall ~0.8 s later;
  with the kick, a 1400 px/s hit launches red at ~4050 px/s). Red drag (2.5) eats knockback fast:
  if you lower `KNOCKBACK` or `DAZE_TIME`, re-check that.
- `jolt_heavy_balls`: a yellow-heavy hit with `impact_speed ≥ MIN_SMASH_SPEED` gives the heavy ball
  (`HEAVY_JOLT` 0.3 + `HEAVY_JOLT_WHEN_THRUSTING` 0.7 × thrust_into_it) × `knockback_scale` × impact speed extra velocity away
  from the player, where thrust_into_it = player's `Steering · away_from_player`, clamped at 0 (0 coasting,
  1 full thrust straight at it). No daze. The speed threshold keeps slow shoving matches unchanged.
  Measured (earlier mass-14 green, fresh yellow; heavier green now flies off somewhat slower): coasting hit at 773 px/s → green flies off at ~470 px/s;
  full-thrust hit at 1400 px/s → ~1850 px/s (only the bounce, ~465, before the jolt existed).
- `draw_dizzy_stars`: three small gizmo dots orbit on a flat ellipse above a dazed ball's head.
  `set_star_line_width` sets the default gizmo group's line width to 3 px at `Startup`.

## Explosions (`src/explosions.rs`)

- Cosmetic only: `explode_on_lost_life` reads `LifeLost` and spawns `Particle` entities; nothing reads them back.
- Knockout: `KNOCKOUT_PARTICLES` (40), flying `KNOCKOUT_SPEED_BOOST` (1.4×) faster. A first lost life:
  `DAMAGE_PARTICLES` (14). Every other particle is a pale "spark" (ball color mixed toward white).
- No RNG: directions are evenly spaced and nudged; speed, size and lifetime come from `scattered(i, offset)`,
  golden-ratio steps that look random. The offset includes the game clock, so each explosion differs.
- Particles share one unit-circle mesh (`ParticleMesh`, made at `Startup`) scaled to their size, and two
  materials per explosion. `move_particles` applies exponential drag, bounces them off the arena edges
  (so debris from a wall hit sprays back in), shrinks them to nothing and despawns them when their timer ends.
- Hit-stop and screen shake were tried and removed at the user's request; don't add them back unasked.

## Powerups (`src/powerups.rs`)

- Enemies carry `DropsPowerup { chance, kind }` (set where they spawn); `lose_lives` copies
  it into `LifeLost.drops_powerup`. `drop_powerups`: on a knockout, roll `fastrand::f32() < chance`
  and spawn a `Powerup` where the ball died. First lost lives and the player never drop one.
- `PowerupKind` holds each kind's numbers: `Heavier` (red's: ×1.2 mass, radius 10, light blue),
  `MuchHeavier` (green's: ×1.5 mass, radius 14, violet) and `Huge` (turquoise's, always: ×2 mass,
  radius 20, pink).
- Enemies die at walls, so a new powerup is pushed toward the arena middle (`DRIFT_SPEED` 300 px/s),
  then slowly gravitates to the middle (the user asked for it): every `WANDER_INTERVAL` (0.5 s)
  `random_wander_velocity` picks a new target velocity: speed `GRAVITATE_SPEED` (40 px/s) × N(1,
  `SPEED_SPREAD` 0.5) (≥ 0), fading within `SETTLE_DISTANCE` (100 px) of the middle; heading toward
  the middle turned by N(0, `HEADING_SPREAD` 0.6 rad). `Powerup.velocity` eases toward it
  (`EASE_RATE` 2.5, exponential; this also slows the first push). Measured: from 614 px out it
  meanders in over ~20 s and then hovers within a few px of the middle. It bobs up and down
  (`BOB_HEIGHT`, `BOBS_PER_SECOND`); `Powerup.resting_place` is the wandering position, the bob is
  added on top in `Transform`. Several powerups end up stacked in the middle.
- Look: a core with a white "+", from unit-sized meshes in `PowerupLook` (made at `Startup`) scaled
  to the kind's radius (x and y only), at z −1 (under the balls), plus a fading gizmo ring.
- `collect_powerups`: the player touching one (center distance < both radii) multiplies its
  `Body.mass` by the boost (compounding), and grows it at constant density: `Body.radius` and
  `Transform.scale` (x, y) × √boost, so disc area tracks mass. The scale grows the face too.
  Heavier doesn't mean slower (thrust is acceleration, not force); it hits harder and shoves harder.
- Powerups are not `Body`s: balls pass over them. They last until the round ends; `clear_powerups`
  runs on exit from `Won` / `Lost`, like `clear_arena`. Mass and size reset with the new player each round.

## Meteor trail (`src/meteor_trail.rs`)

- Shows the player when a hit will be violent: while a ball with `MeteorTrail` (only yellow; reds
  cruise at up to 800 px/s and would always have one) goes ≥ `physics::MIN_KICK_SPEED` (350, also the
  smash threshold), `drop_embers` drops `Ember` mesh entities along the path covered since last frame,
  one every `EMBER_SPACING` (4) px of travel (distance-based, so frame-rate independent). Each lands up
  to `EMBER_SCATTER` × radius to the side and drifts sideways. Size grows from `MIN_EMBER_SIZE` (0.35) to
  `MAX_EMBER_SIZE` (0.7) × radius between 350 and `SPEED_FOR_FULL_TRAIL` (1200) px/s.
- `burn_out_embers`: over `EMBER_LIFETIME_SECONDS` (0.1; tail ~140 px at top speed) an ember shrinks
  to nothing and cools through `COOLING_COLORS` (orange tones cooling to dark red, alpha 0.8 → 0.4: the user asked for a
  thick, short, orangeish trail, after first asking for a subtler white-hot one) by swapping between 4 shared materials (`EmberLook`, made at `Startup`), only when the color stage changes.
  Embers sit at z −0.5, under the balls, so the newest are hidden behind the ball.
- History: replaced small white "sonic wave" arcs ahead of the ball, which replaced a white "POW" burst
  on kicked hits. The user wanted neither; don't add hit effects back unasked.

## Reinforcements (`src/reinforcements.rs`)

- Purpose: powerups only come from knocked-out enemies, and a fresh yellow struggles with heavy balls alone.
- `wave_cap(mass)` = `CAP_AT_START_MASS` (3) × mass / `player::MASS` (3.6), rounded, at least 1:
  3 fresh, 4 after ×1.2, 5 after ×1.5, 6 at double mass (unit test). Bigger player, bigger waves.
- `count_down_while_only_heavy_balls_are_left`: ticks the `Countdown` resource (`DELAY_SECONDS` 1.5) while
  every enemy (`Adversary` or `Materializing`) is a `HeavyBall`; resets it otherwise.
- `call_in_reinforcements` (`run_if(countdown_just_finished)`): spawns `fastrand::usize(1..=wave_cap(player mass))`
  `Materializing` entities with `red_ball_look` at random spots `WALL_CLEARANCE` (150) from the walls and,
  if possible (`SPOT_TRIES` 30), `BALL_CLEARANCE` (250) from every `Body`, the `Spikes` and each other. They have
  no `Body` yet (can't hit or be hit) and carry `DespawnOnExit(Playing)`.
- `materialize`: scale grows with ease-out over `MATERIALIZE_SECONDS` (0.8); `draw_materializing_rings`
  draws a gizmo ring closing from 5× radius onto the ball. When done, `Materializing` and
  `DespawnOnExit` are removed and `red_ball(position)` is inserted: a normal red ball (counts for the
  win, may drop a powerup). Clearing them while a heavy ball stands brings more, after another full delay.

## Debugging tips

- To test without a person playing: temporarily add systems to `main.rs` that press keys
  (`ButtonInput::<KeyCode>::press` in `PreUpdate` after `bevy::input::InputSystems`), set velocities,
  log state with `eprintln!`, and take screenshots with `Screenshot::primary_window()` +
  `.observe(save_to_disk(path))` at frame 90+ (earlier frames are black while shaders compile).
  Back up `main.rs` first and restore it afterwards.
- Check that `cargo build` actually succeeded (exit code) before running: a failed link leaves the
  old binary in place, and you'll be testing stale code.
- The game opens fullscreen on the user's screen; if a ball moves "by itself", check for real key presses first.
- Rarely, the app segfaults or hangs during graphics startup (before any game code runs). Rerunning works.
- Once, the window stayed 800×600 instead of going fullscreen (5 later launches were fine). If the
  arena looks small (`Arena.half_size` ≈ 333×250 instead of 800×450), that's what happened.
- Frame-based test scripts: trigger actions relative to entering `Playing`, not absolute frame numbers,
  because of the `GetReady` pause.

## Spikes (`src/spikes.rs`)

- Up to two `Spikes`, per level, each at a `SpikesPlace` (also a component on the spikes):
  `LevelSetup.red_shredder: Option<SpikesPlace>` and `.gravity_well: Option<WellSetup { gravity, place }>`.
  `AboveMiddle` (0, 220; the shredder on levels 6–7, moved down from 260 at the user's request) and
  `BelowMiddle` (0, −220; the well on level 7, moved up from −260 at the user's request): off the
  middle because powerups gather there. Level 8 (asked for by the user): the well in `BottomLeftCorner`, the
  shredder in `TopRightCorner`, each `CORNER_INSET` (375 px; 1.5 × the 250 first tried, at the user's
  request) from both walls: (∓425, ∓75) in the 1600×900 arena. Corners are computed from `Arena`, and
  `keep_spikes_in_place` (on `Arena` change) moves them with the walls. The gap leaves room for a skilled
  player to slip past (the user asked for it). Measured at the earlier 250 px inset: yellow at full speed
  along the bottom wall passed ~200 px from the well and was only nudged ~200 px/s upward; at 375 it can pass
  ~330 px out (pull ~460 px/s²). The well sits on yellow's side on purpose, and the shredder among the
  enemies' start positions (125 px from the nearest reds, 210 from turquoise: none died on it in a test run).
  The usual yellow start (−300, 0) would be only 146 px from the corner well (it's dragged in at once), so level 8
  starts yellow at `LEVEL_8_PLAYER_START` (−200, 250), ~400 px out, as far as the start was from the
  well below the middle: with no input it's pulled in after ~1.8 s (vs ~1.0 s from 300 px). The level 8 intro uses short
  lines: a long one ran over the shredder. Spawned `OnEnter(GetReady)` (so they show with the intro), removed on exit
  from `Won` / `Lost` (`remove_spikes`). Not a `Body`: nothing bounces off them, so after a round ends
  (no `lose_lives`) balls roll straight over them.
- Look: a 12-point star mesh (`star_mesh`: a triangle fan from the center; positions, normals and UVs,
  tips at `OUTER_RADIUS` 17, dips at `INNER_RADIUS` 10; halved at the user's request), with a darker
  core child on top. z −0.2, under the balls. `spin_spikes` turns them slowly (`SPIN_SPEED` 0.6 rad/s), purely for show.
- `shred_balls_touching_spikes`: a `Body` touches spikes when the stretch it moved this frame
  (`touch_on_path`: `closest_point_on_segment` from position − velocity × dt to position, not just the
  end point: near the well balls get fast enough to skip over the spikes between frames) comes closer
  than its radius + `KILL_REACH` (14, a bit inside the tips). Then:
  - enemies (any spikes): `Shredded { ball }`; `lose_lives` takes all its lives (explosion,
    knockout count, powerup drop as usual);
  - the yellow ball is never shredded (the user asked: no insta-kill). Both throw it back out to
    just clear of the spikes (`BACK_OUT_MARGIN` 1 px past touching: exactly at touching distance,
    the next frame's path check counted it as touching again through rounding and re-threw it in
    place, pinned for 0.4 s), on the side its path came closest from (`away_from_spikes`; straight
    through the middle: back the way it came). A real hit (moving in) sends `WallHit`, so
    `lose_lives` treats it exactly like a wall: one life, `Recovering` blink (touches
    meanwhile still throw it out but cost nothing).
    - red shredder: `bounce_off_spikes` bounces it with `physics::hit_wall` (made pub for this; its
      own bounciness, no kick).
    - gravity well (levels 7 and 8): `punch_out_of_well` sets its outward speed to
      `WELL_PUNCH_SPEED` (3000 px/s, however slowly it fell in) and keeps its sideways speed. A mere
      bounce would drop it straight back in (the pull at the spikes is ~49,000 px/s² on level 8).
      Simulated with pull and drag: coasting, it gets ~940 px out on level 8 (2000 px/s fell back in);
      only holding straight into the well for ~1 s drags it back.
  - Unit tests (asked for by the user): straight hit bounces back at bounciness × speed and backs
    out to just clear; passing 100 px clear is no touch; a one-frame skip over the spikes still
    touches and is thrown back; touching while moving away is no hit; a glancing hit keeps the
    sideways speed; the well punches a slow faller out at full speed, keeps sideways speed on a
    glancing touch, costs nothing when grazed on the way out, and a punched ball isn't touching
    next frame. Measured in game (shredder): 1400 px/s into it → 5 → 4 lives, thrown back; a second
    touch while blinking glanced off at no cost; a dazed red was still shredded. Measured (well,
    level 8, yellow given no input): pulled in after ~1.2 s, 5 → 4 lives, flung ~450 px out (to
    the wall, while still blinking) within 0.3 s.
- Gravity well (the magenta one also has `GravityWell`): `pull_balls_into_gravity_wells` (before
  `PhysicsStep`) adds `GravityWell::pull_at(distance)` × dt to every `Body`'s velocity, toward the well.
  Inverse square, everywhere on the field (the user asked for it to drag from everywhere and be
  violent close up): `GravityWell.gravity` / max(distance, `MIN_PULL_DISTANCE` 10)². Same for every
  mass, like gravity. The strength comes from the level: 2×10⁷ on level 7 (`MILD_GRAVITY`), 5×10⁷ on
  level 8 (`INTENSE_GRAVITY`). With 5×10⁷: 1000 px: 50 px/s²; 300 px: 560; 100 px: 5000; 30 px: 55,000.
  `GravityWell::point_of_no_return(thrust)` = √(gravity / thrust), where the pull equals the thrust
  (at 5×10⁷: yellow ~120 px, red ~160, green ~240, turquoise ~290). Unit tests (inverse square; pull at the point of no return).
  Measured: yellow with no input is pulled in from its start in ~2.2 s (level 8 with the well below the middle; ~1.2 s from the corner well). With yellow held
  in a corner for 10 s (4 runs) no enemy died in the well (after the AI changes above); dazed reds
  still fall in. `draw_gravity_well_rings` (the user asked for subtler rings that still show the inverse-square
  danger): contour rings of the pull, so they bunch up toward the well (radius =
  `point_of_no_return(player::ACCELERATION × pull share)`), with alpha ∝ pull (`RING_MAX_ALPHA` 0.3 at
  yellow's point of no return, ~120 px at level 8, ~76 at level 7, and inside it), in `RING_COLOR`, a
  shade darker than the magenta spikes (the user asked for darker). They span 6 doublings of the pull
  outside that point (outermost nearly invisible) and 2 inside, with `rings_per_pull_doubling()` =
  gravity / `GRAVITY_FOR_ONE_RING_PER_DOUBLING` (2×10⁷), at least 1: level 7 has 8 rings, level 8
  has 20 (the user asked for more rings on the deadlier well). They creep inward one doubling per
  `SECONDS_PER_RING_DOUBLING` (1.5) in every well; the outermost fades in and the innermost fades out,
  so nothing pops (the user asked for all of them to flow smoothly). There used to be a fixed ring at the
  point of no return, but it was removed because it flashed brighter every time a moving ring crossed it.
  Unit test: denser rings for a stronger well. Own gizmo group `WellRingGizmos`, 1.5 px lines.
  Replaced 3 bright rings falling from 450 px every 2 s, which the user found annoying.
  History: first a soft pull (500 px/s² max, gone at 350 px, below every thrust); the user wanted it stronger.
- Enemies avoid both (`avoid_spikes`, see Player and adversaries, measured before the halving and the
  well); new reinforcements spawn away from them.
- Powerups wander to the middle and can drift past spikes on the way; fetching one there is a risk.

## Levels (`src/levels.rs`)

- `LEVELS: [LevelSetup; 8]`, asked for by the user: 1: 2 reds. 2: 4 reds. 3: + 1 green. 4: 2 greens.
  5: + turquoise. 6: + red shredder. 7: + gravity well, `MILD_GRAVITY` (2×10⁷). 8: `INTENSE_GRAVITY`
  (5×10⁷), the setup the user called a good final level, with the well and shredder moved to opposite corners. Reds stay at 4 from level 2 on ("level 3 adds
  one green" read as cumulative); level 8 had 3 reds before levels existed. Each `LevelSetup.intro`
  explains what's new (levels 1–3 are the user's own short wording: "Mash red balls to the walls, arrow
  keys to move.", "More adversaries, plus balls provide more mass and punch.", "Beefy green one."); `show_level_intro` adds "Lives: N" and "Space: start".
- Spawners read `Res<Level>` and `level.setup()`: `spawn_adversaries` (first N `START_POSITIONS`),
  `spawn_heavy_balls` (`green_start_positions(count)`, turquoise), `spawn_spikes`, `spawn_player`
  (`Lives(PlayerLives)`, at `player_start`). Powerups don't carry over: every level spawns a fresh yellow.
- Lives: `PlayerLives` (starts at `STARTING_LIVES` 5; was 3 until the user asked for 5) is what the next level's yellow starts with.
  `award_extra_life` (`OnEnter(Won)`): the surviving yellow's `Lives` + 1. `go_to_next_level`
  (`OnExit(Won)`): level + 1, or after level 8 a new run (level 1, 5 lives). `start_new_run`
  (`OnExit(Lost)`): level 1, 5 lives. The red shredder and the gravity well's spikes each
  cost yellow one life, like a wall.
- There's no level select: the temporary number-key jump (keys 1–8 on the intro screen) was removed
  at the user's request. To test a level, see the test-script pitfalls below.
- HUD: "Level N    Lives K" top left (`Anchor::TOP_LEFT`, follows `Arena` resizes, writes only on
  change). K: the yellow's `Lives` while `Playing`, 0 after game over, otherwise `PlayerLives`.
- Tested by script, when runs still started with 3 lives (all 8 levels: counts, spikes, well strength, lives 3 → wall hit 2 → +1 per level,
  wrap to level 1 / 3 lives after level 8, game over → level 1 / 3 lives) and screenshots of the intros
  and messages. Test-script pitfalls: `ButtonInput::press` on a key that's still "pressed" isn't a
  new press: call `release` first, or later presses do nothing. To start a test at level N, setting
  `Level` even in `PreStartup` is too late for the first intro (the initial `OnEnter(GetReady)` runs
  first, so level 1's spikes spawn): also `NextState::set(GetReady)` once to re-enter it.
