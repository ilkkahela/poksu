# Poksu

A small fullscreen 2D Bevy game in ten levels. The player steers a yellow ball with acceleration
physics; red adversary balls and, from level 3, "heavy balls" (green, then bigger turquoise ones) try
to knock it into the screen edges. Yellow has 5 lives at the start of a run (one per wall hit) and
gains three per cleared level; each enemy dies on its second wall hit (third in a thinking cap). Heavy balls are slow bruisers
that can't be smashed and beat a fresh yellow in a slow shove, but a fast hit jolts them away (much
harder while yellow is thrusting). When only heavy balls are left, new red balls materialize, so yellow
can power up; from level 4 more waves follow on a random timer, and from level 5 they turn green after five. Red balls can't stand each other: when two collide they pop violently apart, and a red
ball that hits a heavy ball is flung away dazed while the heavy ball recoils (lure them together).
Heavy balls that bump pop apart too, but much less far.
Balls bounce off each other and the walls (no spin, no friction).
A hard hit from yellow smashes a red ball: extra knockback and a daze, so it can be driven into a wall.
A ball that loses a life bursts into particles; knocked-out enemies sometimes drop a powerup that makes
yellow heavier and bigger (green drops a stronger one, turquoise always drops a huge one). Two small spiky stars sit fixed above
and below the middle (in opposite corners on levels 8 and 9) and cost any ball that touches them a life (enemies are spewed out in a random direction): a red "shredder" (it throws yellow back
like a wall, for one life), and a magenta one that is also a gravity well pulling every ball in (on level 9 both are wells)
(inverse square: felt everywhere, violent up close; it punches yellow violently back out, for one life). Enemies steer around them, so the player has to smash them in. Clear times and near-miss messages keep you playing.
From level 5 some enemies wear a thinking cap (a mortarboard; 10% on level 5 up to 60% on levels 9 and 10): they're brighter,
the cap takes their first wall hit (then they're a regular ball), and instead of charging they plan: they predict yellow's
path and every other enemy's, cut yellow off where they can really get in time, and spread out around it together.
They meet a fast yellow head-on (slanted so the bounce throws it toward a wall or spikes; a yellow charging at
one comes out to meet it), charge it when it zooms by close, punch (a short burst of double thrust) on their
final run, and remember how the player moves: they lie in wait on its usual routes and aim for the side it usually
dodges to. Every 10 s each rolls a mindset: 85% planning as above, 10% countering (it extrapolates the curve yellow
is making and meets it on that), 5% bluffing (random fake darts near yellow, no strikes).
While a powerup lies on the field, the nearest free thinking cap guards it: it stands between yellow and the powerup,
meets a yellow that charges at it, and when yellow comes close to the powerup, strikes it away from it.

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

Each module is one Bevy plugin, registered in `src/main.rs` (except `random.rs`, a plain helper). A tuple passed to
`add_plugins` holds at most 15 plugins, so the last four are added in a second call.

| File | Responsibility |
|---|---|
| `src/main.rs` | Fullscreen window (borderless, primary monitor) and plugin list |
| `src/arena.rs` | Camera, background color, and the `Arena` resource (half the window size; walls follow resizes) |
| `src/physics.rs` | Generic motion for round `Body` entities: thrust, drag, ball-ball and wall bounces, `BodyHit` / `WallHit` messages. Unit tests. |
| `src/player.rs` | Yellow ball: tuning, spawning, keyboard/gamepad input → `Steering` |
| `src/adversary.rs` | `Adversary` (any enemy) + shared AI → `Steering`; red balls (`RedBall`): tuning, `red_ball(position)` + `red_ball_look(..)` bundles, popping apart on red-red hits |
| `src/heavy_balls.rs` | Green and turquoise balls (`HeavyBall`, an `Adversary`): per-kind tuning tables (`GREEN`, `TURQUOISE`), spawning, flinging red balls that hit them, heavy-heavy pops, normally distributed jitter |
| `src/game.rs` | `GameState` (GetReady / Playing / Won / Lost), `Lives`, recovery (yellow blinks), level intro and end messages, Escape to quit |
| `src/levels.rs` | `LEVELS` table (`LevelSetup` per level: start positions of every ball, reinforcement rules, spikes, wells, intro text), `Level` and `PlayerLives` resources, level/lives HUD |
| `src/face.rs` | Faces for balls: `Eyes::Googly` (player) and `Eyes::Beady` (adversary), built by an observer |
| `src/smash.rs` | Yellow's hard hits: smashing red (energy threshold, knockback, raised speed limit for the flight, `Dazed`, dizzy stars), jolting heavy balls and stunning them on far harder hits. Sets the gizmo line width |
| `src/explosions.rs` | Particle explosion when a ball loses a life (`LifeLost`). Purely cosmetic |
| `src/powerups.rs` | `DropsPowerup` on enemies; floating powerups (`Powerup`: `kind`, `resting_place` public, for guards); yellow picks them up and gets heavier and bigger |
| `src/meteor_trail.rs` | `MeteorTrail`: fiery ember tail behind yellow while it's fast enough for a kicked hit. Purely cosmetic |
| `src/reinforcements.rs` | When only heavy balls are left, red balls materialize (grow in under a closing ring); timed waves, green waves |
| `src/spikes.rs` | `Spikes`: fixed spinning spiky stars (custom star mesh); touching one costs any ball one life and throws it back out (enemies in a random direction). The magenta one is also a `GravityWell` |
| `src/random.rs` | `standard_normal()` (Box-Muller over `fastrand`), for normally distributed randomness. Unit test |
| `src/thinking_caps.rs` | `ThinkingCap` (an enemy that plans, with one extra hit): handing them out per level, the cap look (observers), brighter color |
| `src/tactics.rs` | `plan_moves`: how thinking caps plan (predict yellow and every enemy, earliest reachable strike, head-on (slanted toward yellow's danger), meeting a yellow that charges at it, charge a zooming yellow, ambushes on yellow's routes, guarding a powerup, coordinate, when to punch), `settle_at`. Unit tests |
| `src/guards.rs` | `post_guards`: which thinking cap guards which powerup (`ThinkingCap.guards`). How a guard plays is in `tactics.rs`. Unit tests |
| `src/mindsets.rs` | `Mindset` (`Planning` / `Countering` / `Bluffing`) and `Mind` (in `ThinkingCap`): rolled every 10 s (`change_minds`); bluffers' random darts (`dart_about`). Unit tests |
| `src/player_habits.rs` | `PlayerHabits`: what the enemies remember of how yellow moves (routes on a coarse grid, which way it dodges, how fast it's turning now). Unit tests |
| `src/punch.rs` | `Punch`: a thinking cap's burst of double thrust, then a cooldown (`drive_punches`). Unit test |

### Frame order (all in `Update`)

1. `fit_arena_to_window`, `steer_player`, `change_minds` → `dart_about` → `plan_moves` (and `post_guards` → `plan_moves`) → `drive_punches` → `chase_player`, `pull_balls_into_gravity_wells`: run `.before(PhysicsStep)`
2. `PhysicsStep` (chained): `apply_thrust` → `accelerate` → `apply_drag` → `limit_speed` → `move_bodies`
   → `collide_bodies` → `collide_with_walls`
3. `.after(PhysicsStep)`: `place_face`, `wobble_pupils`, `pop_apart_when_red_balls_collide`, `fling_red_balls_off_heavy_ones` → `jitter_balls_bouncing_off_heavy_ones` → `pop_apart_when_heavy_balls_collide`,
   `smash_red_balls`, `end_knockout_flights`, `jolt_heavy_balls`, `stun_heavy_balls`, `wear_off_daze`, `draw_dizzy_stars`, `explode_on_lost_life`, `move_particles`,
   `drop_powerups` → `float_powerups` → `collect_powerups` → `draw_powerup_rings`, and (only while `Playing`) `lose_lives` (in the `LoseLives` set) → `end_round_when_a_side_is_gone`
   `drop_embers` → `burn_out_embers`,
   `throw_balls_off_spikes` (`.before(LoseLives)`), `spin_spikes`, `draw_gravity_well_rings`, `update_hud`,
   `remember_routes`, `remember_dodges`, `remember_turns` (only while `Playing`),
   and `count_down_to_next_wave` → `decide_on_wave.pipe(send_in_wave)` → `materialize` → `draw_materializing_rings`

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
  added after last frame's physics are capped before they take effect). Red balls have 2500
  (`adversary::SPEED_LIMIT`), raised for one flight by a smash from a powered-up yellow (see Smash).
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
  average of both bodies' bounciness. Hits at `impact_speed ≥ MIN_KICK_SPEED` (350; a fresh yellow smashes red from ~406) then get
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
| Count | 1 | per level: 2 (level 1), else 4 | per level: 0, 1 (level 3), 2 (4+) | per level: 1 (5–8), 2 (9) |
| Look | yellow, radius 18, `Eyes::Googly` | red, radius 12, `Eyes::Beady` (small solid black dot eyes, angry eyebrows) | green, radius 30, `Eyes::Beady` | turquoise, radius 40, `Eyes::Beady` |
| Mass | 3.2076 (grows with powerups) | 1.4465 | 18.48 | 41.58 |
| Acceleration / drag | 3620.925 / ~2.18 (`DRAG` = `ACCELERATION` / `TOP_SPEED`; top speed 1663.2 px/s) | 3194.4 / 2.5 (top speed 1278 px/s) | 1234.2 / 2.5 (top speed 494 px/s) | 726 / 2.5 (top speed 290 px/s) |
| Bounciness | 0.75 | 0.9 | 0.5 | 0.4 |
| Lives | 5 per run, carried between levels, +3 per cleared level | 2 each (+ a thinking cap's hit) | 2 each (+ cap) | 2 (+ cap) |
| Powerup drop | – | 40.5%, `Heavier` (×1.1125 mass) | 54%, `MuchHeavier` (×1.28125 mass) | 100%, `Huge` (×1.5625 mass) |
| Jolt / recoil scale | – | – | 1.0 | 0.44 (green mass / its mass) |
| Start (`LevelSetup`, in `levels.rs`) | (-300, 0); levels 8–10: (-200, 250) | (300, ±80), (420, ±200) (none on y = 0); levels 9–10: own band; each scattered at spawn (see below) | one: (600, 0); two: (600, ±300); levels 9–10: own band | (620, 0), behind the reds; levels 9–10: own band |

- Yellow's speed (asked for by the user): top speed +20% (1260 → 1512 px/s) and acceleration −5%
  (3150 → 2992.5), so its drag went from 2.5 to ~1.98: it takes a little longer to reach top speed
  (90% in ~1.2 s, was ~0.9 s) and coasts further. Its point of no return at an intense well grew ~120 → ~129 px.
  The stun thresholds (1200 / 1450 px/s impact) and the smash energy were left alone, so at the new
  top speed a coasting fresh yellow stuns a green, and smashes come easier. Measurements below from
  before this change used the old speed.
- Yellow's punch (asked for by the user): mass and acceleration +10% (3.24 → 3.564, 2992.5 → 3291.75),
  top speed kept at 1512, so drag ~1.98 → ~2.18 (90% of top speed in ~1.06 s). Every hit carries 10% more
  momentum and energy; shoving force +21% (9700 → 11730). The hit thresholds stayed at their energies:
  they're set from `smash::THRESHOLD_MASS` (3.24, the old starting mass), not `player::MASS`, so a fresh
  yellow now smashes red from ~385 px/s (was ~404) and stuns green from ~1145 (1200), turquoise from ~1380
  (1450). Point of no return at an intense well ~129 → ~123 px. Measurements below are from before.
- Everyone faster, yellow lighter (asked for by the user, along with weaker powerups and bigger waves):
  yellow's starting mass −10% (3.564 → 3.2076, a hair under `THRESHOLD_MASS`), and every ball's
  acceleration +10% with its drag kept, so every top speed is 10% higher and reached just as quickly
  (yellow 1512 → 1663, red 1056 → 1162, green 449 → 494, turquoise 264 → 290 px/s). The hit thresholds
  stayed at their energies: a fresh yellow smashes red from ~406 px/s (was ~385), stuns green from ~1206
  (~1145), turquoise from ~1457 (~1380). Shoving force: yellow 11730 → 11610 (less mass, more thrust), green
  20730 → 22810, turquoise 27440 → 30190. Points of no return at the wells and the enemies' keep-out zones
  shrank ~5% (more thrust); at an intense well yellow's is ~123 → ~118 px. The tactics test "a fast yellow
  ball is met head-on" now starts yellow at x = −600 (was −400): the faster yellow got to the meeting point
  before the red could line up, and it charged instead. Measurements below are from before.
- Red balls stronger (asked for by the user): mass, acceleration and top speed +10% (1.315 → 1.4465, 2904 →
  3194.4, 1162 → 1278 px/s; drag kept). Shoving force 3819 → 4621. The smash threshold and `SPEED_LIMIT` were left
  alone. At an intense well its point of no return shrank ~131 → ~125 px and its keep-out distance ~208 → ~198 px.
  Measurements below are from before.
- Balance: the player is about 2.2× as heavy and 30% faster than each red ball, so it hits far
  harder (about 3.8× the kinetic energy at top speed). The green ball is the opposite: 5.8× as heavy
  as the player, so yellow bounces off it, and its thrust force (mass × acceleration = 22810) beats a
  fresh yellow's (11610) in a head-on shoving match until yellow has about twice its mass (a huge and
  a big pickup, ×2.00 → 23250; a huge and two small ones, ×1.93 → 22460, fall just short).
  Tested with the earlier green (mass 14, acceleration 1000, force 14000): fresh yellow was pushed
  back ~30 px/s; after one `MuchHeavier` pickup (×1.5 → 18900) yellow drove green back ~100 px/s.
  The files hold independent numbers: retuning one does not change the others.
  Turquoise: force 41.58 × 726 = 30190, so yellow needs about 2.6× its mass (two huge + small → 31550; huge + two big → 29790 falls just short).
  History of the enemy numbers: an earlier retune raised every enemy's mass and acceleration by 10%;
  then the user asked for red +20% "punch" (mass 0.913 → 1.096), green 20% quicker (acceleration 935 → 1122), turquoise +35%
  mass and punch (30.8 → 41.58; its jolt / recoil scale shrank in proportion, 0.6 → 0.44). Punch is
  mass: the same speed carries more momentum. Against yellow the turquoise's extra mass shows in
  shoving; its single hits barely change (already ~10× yellow's mass, it nearly stops dead anyway).
  Later the user asked for heavier, quicker red balls, harder to smash: mass +20% (1.096 → 1.315),
  acceleration +20% (2200 → 2640, so top speed 880 → 1056), and 33% more hit energy to smash (see Smash).
- Marker components: every enemy has `Adversary` (AI, win condition, loss message count). Red ones
  also have `RedBall` (popping apart, being smashed); green and turquoise have `HeavyBall
  { knockback_scale, stun_energy }` (scales jolts and recoils; 1 green, 0.44 turquoise). Powerup drops are a
  `DropsPowerup` component on each enemy. Heavy balls differ only by their `HeavyBallKind` table:
  add a kind there (and to `KINDS`) rather than a new module.

- Player input: WASD / arrows plus every gamepad's left stick, summed and then **clamped** to length 1
  (not normalized), so diagonals aren't faster and a half-tilted stick gives half the push.
- Adversary AI (`chase_player`, shared by all enemies), every frame. Its numbers come from a
  `Caution` per kind: `HEAVY_BALL_CAUTION` (look ahead 0.35 s, wall margin 60, spike margin 70, spike
  avoidance 1.5, well thrust share 0.5: what every enemy used before) and the more careful
  `RED_BALL_CAUTION` (0.4 s, 75, 90, 1.8, 0.4; the user asked for red balls to avoid traps and borders more).
  1. `attack_point`: if it is on the arena-middle side of the player, charge the player (that pushes
     the player toward a wall); otherwise head for a spot `LINE_UP_DISTANCE` on the middle side first.
     A `ThinkingCap` heads for its planned `target` instead (see Thinking caps); `None` falls back to this.
  2. `avoid_walls`: predict its position `look_ahead_seconds` ahead; steer back in proportion to how
     far that goes past `wall_margin` from the walls.
  3. `swerve_around` each `Obstacle` (position, velocity, keep-out distance, margin, avoidance): find the
     point of its path *relative to the obstacle* from now to `look_ahead_seconds` ahead closest to it (a
     fast ball's end point may already be past it). Inside keep-out distance + margin push (away + around)
     × danger × avoidance, where danger is 0 at the zone edge and 1 at the keep-out distance, and "around"
     is the perpendicular on the target's side. Why the sideways part: with the target right behind the
     obstacle, pure push-away balances the pull and the ball stalls in front of it. Unit tests.
     - `Obstacle::spikes` (every enemy, per `Spikes`): margin `spike_margin`, avoidance `spike_avoidance`.
       Keep-out distance: `KILL_REACH + radius`; for a `GravityWell` at least
       `well.point_of_no_return(max_acceleration × well_thrust_share)` (where the pull takes that share of
       its thrust; at levels 8–10: red ~198 px, green ~285, turquoise ~371; ~5% less than before every
       ball's acceleration went up 10%). Why not the full-thrust point
       of no return: heavy balls kept there were knocked in by each other's pops (a green died in all 3
       test runs). Red's 0.4 offsets its bigger thrust, which alone would have shrunk its zone to ~186 px.
     - `Obstacle::colleague` (another enemy; keep-out = both radii, touching). Every red ball dodges heavy
       balls (the user asked them to avoid green and turquoise): `HEAVY_BALL_MARGIN` (80),
       `HEAVY_BALL_AVOIDANCE` (1.2). Thinking caps also dodge every other enemy (bumps pop them apart):
       `COLLEAGUE_MARGIN` (40), `COLLEAGUE_AVOIDANCE` (0.8, below 1: a bump is no disaster). Uses the other
       ball's velocity: one moving away is no danger, one rushing in is (unit test). Regular heavy balls dodge nobody.
  4. Wanted = (toward target + away from walls + around spikes + around colleagues), clamped to length 1. Then
     `hold_against_wells` = Σ away-from-well × `well.pull_at(distance)` / own `max_acceleration` (clamped to 1):
     exactly the thrust that cancels the pull. Steering = hold + wanted × (1 − |hold|). So a ball
     in control isn't dragged off course, only slowed near the well. Without it a green whose path to
     yellow passed 240 px from the well was pulled in. With no player, it just avoids walls and spikes.
  Measured (before the halving and the well; yellow parked just above the top spikes, so every attack
  line runs through them, 8 s): 1–2 enemies shredded with avoidance, 4–6 without. The remaining deaths come from shoves no steering
  beats (red pops and flings, heavy-heavy pops, wall bounces right next to the spikes). Dazed balls
  don't steer at all, so smashing a red into the spikes works; that's the intended skill.
  Measured after the red caution and heavy-ball dodge (new red stats both ways, 15 s, 999 lives; "old" =
  red balls with `HEAVY_BALL_CAUTION` and no dodge): level 8 with yellow holding up-left (6 runs each):
  reds lost in the well 0.8 per run (old 2.5); red wall hits rose (~11 vs ~7), mostly because reds that
  used to die in the well now live to be bounced around the corner fight; red lifetimes about equal
  (~5 s). Level 5 with yellow idle: red-heavy flings ~5 per run (8–9 without the dodge), wall hits about
  equal. Most red wall hits there happen dazed (flung or smashed), which no steering can prevent.
- Red balls pop apart: `pop_apart_when_red_balls_collide` reads `BodyHit`; if both entities are
  red balls (`get_many_mut` on `With<RedBall>` succeeds; red-heavy hits are handled below), after the normal bounce each gets an extra `POP_SPEED`
  (1200 px/s; the user asked for 20% less than 1500) away from the other. This often throws one into a wall,
  which helps the player. Any red-red contact under control counts, however slow.
- Red start scatter (asked for by the user: less uniform start): `spawn_adversaries` places each level red
  ball `near(spot)`: offset N(0, `START_SCATTER` 25 px) per axis, capped at `MAX_START_SCATTER` (50 px), so
  level 9's reds stay outside the wells' reach. Why: in the mirrored lineup the two front reds reached the
  player at the same moment, collided on its line and popped each other into the walls. Measured with
  yellow idle for 12 s (before: no scatter, pop 1500, identical every run): level 1 went from 3 red wall hits
  (one red dead) to 1 (both alive, 3 runs); level 2 from 5 red wall hits within 2.7 s (6–7 by 12 s, 1–2 reds
  left) to 1–4 within 4 s (4–7 by 12 s, 1–2 left, 6 runs): fewer early losses, but reds crowding the idle yellow
  still pop each other out. Level 9: no red lost to a well (4 runs).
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
  versus red's 1200 px/s. Equal and opposite, so momentum is kept. Asked for by the user: heavier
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
- `lose_lives` reads `WallHit` (walls and spikes alike; ignored while `Recovering`); a ball already at 0 lives this frame is skipped so it
  can't explode twice. Balls with `Lives` lose a life, except that a wall hit on a `ThinkingCap` wearer
  removes the cap instead (lives unchanged, `LifeLost` still sent for the small explosion, `Recovering` as usual;
  its color goes back to regular, not darker).
  At zero they despawn. Otherwise an adversary's color is mixed `DAMAGE_DARKENING` (30%) of the way toward
  black (the yellow ball always stays yellow, at the user's request; its lives show in the HUD): clearly darker, still recognizably red (each ball has its own material for this). Don't use
  `Luminance::darker` here: it subtracts a fixed amount of lightness and turns red nearly black.
  Every survivor gets `Recovering` (`Recovering::after_hit`) and can't lose another life meanwhile: yellow for `PLAYER_RECOVERY_TIME` (1.6 s; walls and both spikes alike), blinking; an enemy for
  `ADVERSARY_RECOVERY_TIME` (0.2 s; 0.4 until the user halved it), without blinking (the user asked for both;
  it was 0.7 s, then 1.05 s, for every ball, all blinking). `recover_from_hits` ticks the timer and does yellow's blink.
- Every lost life also sends `LifeLost { position, radius, color, knocked_out, drops_powerup }`
  (for the explosions and powerup drops).
- `end_round_when_a_side_is_gone`: no `Player` → `Lost`; no `Adversary` left (all red and heavy balls gone) → `Won`.
- Motivation: `show_win_message` (`.after(award_extra_lives)`) shows the level's clear time (the
  round clock starts `OnEnter(Playing)`; the best-time record lines were removed at the user's request), the lives for the next level, or "You beat all 10 levels!" (`LEVELS.len()`) after the last level. `show_loss_message` ("Game over at level N") shows "So close!" when one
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
- `smash_red_balls` reads `BodyHit`: a yellow-red hit under control with `hit_energy(player mass, impact
  speed)` (½ m v²) ≥ `SMASH_ENERGY` gives the red ball `KNOCKBACK` (0.8) × impact speed extra velocity away
  from the player, clears its `Steering`, and inserts `Dazed::default()` (lasts `DAZE_TIME`, 1.2 s).
  Hitting a dazed ball again restarts the daze. `SMASH_ENERGY` = 1.33 × the hit of a yellow of
  `THRESHOLD_MASS` (3.24, its starting mass until it got 10% heavier, then 10% lighter again) at 350 px/s
  (the user asked for 33% more): a fresh yellow (3.2076) needs ~406 px/s, one at double mass ~287 (unit tests).
  It used to be a flat 350 px/s for any yellow.
- Knockout speed: the smash also sets the red ball's `SpeedLimit` to `knockout_speed_limit(player mass)`
  = `adversary::SPEED_LIMIT` (2500) × player mass / `player::MASS` (relative to a fresh yellow, whatever its mass), clamped to 1..`MAX_KNOCKOUT_SPEED_FACTOR`
  (2): the user asked for a big yellow to send reds flying up to twice the usual limit (unit test).
  `end_knockout_flights` puts the usual limit back once the red has slowed to it (writes only then).
  Measured (head-on, yellow 1260 px/s into a red at 1000 px/s, impact 2100): fresh yellow → red capped
  at 2500; double-mass yellow → 5000, reaching the wall 0.2 s later, limit back to 2500 after the bounce.
- `stun_heavy_balls`: a yellow-heavy hit with `hit_energy` ≥ the kind's `stun_energy` (a yellow of
  `THRESHOLD_MASS` at 1200 px/s for green, 1450 for turquoise; a fresh one at ~1206 and ~1457) dazes the heavy ball too.
- `chase_player` skips `Dazed` balls (the `SteerableAdversary` filter), so they just glide.
- Tuned so a full-speed smash from mid-arena reaches the wall in the 1600×900 arena
  (measured before the ball-hit kick: knocked back at ~2300 px/s, hits the wall ~0.8 s later;
  with the kick, a 1400 px/s hit launches red at ~4050 px/s). Red drag (2.5) eats knockback fast:
  if you lower `KNOCKBACK` or `DAZE_TIME`, re-check that.
- `jolt_heavy_balls`: a yellow-heavy hit with `impact_speed ≥ MIN_JOLT_SPEED` (350) gives the heavy ball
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
- `PowerupKind` holds each kind's numbers: `Heavier` (red's: ×1.1125 mass, radius 10, light blue),
  `MuchHeavier` (green's: ×1.28125 mass, radius 14, violet) and `Huge` (turquoise's, always: ×1.5625 mass,
  radius 20, pink). The user nerfed them twice, each time to 75% of the extra mass: ×1.2, ×1.5, ×2 →
  ×1.15, ×1.375, ×1.75 → now.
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
- Size cap (asked for by the user): yellow grows until its diameter is `MAX_SHARE_OF_ARENA_HEIGHT` (25%) of the
  arena's height (`player::max_radius`: 112.5 px in the 1600×900 arena, ~39× the starting mass). The powerup that
  reaches it gives only the mass that still fits (`grow`, unit test). After that, picking one up removes it but
  does nothing, and the waves stop (see Reinforcements).
- Powerups are not `Body`s: balls pass over them. They last until the round ends; `clear_powerups`
  runs on exit from `Won` / `Lost`, like `clear_arena`. Mass and size reset with the new player each round.

## Meteor trail (`src/meteor_trail.rs`)

- Shows the player when a hit will be violent: while a ball with `MeteorTrail` (only yellow; reds
  cruise at up to 1278 px/s and would always have one) goes ≥ `physics::MIN_KICK_SPEED` (350; a fresh
  yellow smashes red from ~406), `drop_embers` drops `Ember` mesh entities along the path covered since last frame,
  one every `EMBER_SPACING` (4) px of travel (distance-based, so frame-rate independent). Each lands up
  to `EMBER_SCATTER` × radius to the side and drifts sideways. Size grows from `MIN_EMBER_SIZE` (0.35) to
  `MAX_EMBER_SIZE` (0.7) × radius between 350 and `SPEED_FOR_FULL_TRAIL` (1200) px/s.
- `burn_out_embers`: over `EMBER_LIFETIME_SECONDS` (0.1; tail ~166 px at top speed) an ember shrinks
  to nothing and cools through `COOLING_COLORS` (orange tones cooling to dark red, alpha 0.8 → 0.4: the user asked for a
  thick, short, orangeish trail, after first asking for a subtler white-hot one) by swapping between 4 shared materials (`EmberLook`, made at `Startup`), only when the color stage changes.
  Embers sit at z −0.5, under the balls, so the newest are hidden behind the ball.
- History: replaced small white "sonic wave" arcs ahead of the ball, which replaced a white "POW" burst
  on kicked hits. The user wanted neither; don't add hit effects back unasked.

## Reinforcements (`src/reinforcements.rs`)

- Purpose: powerups only come from knocked-out enemies, and a fresh yellow struggles with heavy balls alone.
- `wave_cap(mass)` = `CAP_AT_START_MASS` (4; 3 until the user asked for a third more) × mass / `player::MASS`
  (3.2076), rounded, at least 1: 4 fresh, 5 after ×1.2, 6 after ×1.6, 8 at double mass (unit test; ×1.125
  and ×1.375 give exactly 4.5 and 5.5, which round either way depending on the float's last bit). Bigger
  player, bigger waves.
- Wave rules (asked for by the user; the caps and "only while the level's own heavy balls stand" are
  ours, to keep levels winnable):
  - First wave: `DELAY_SECONDS` (1.5) after the red balls are all gone while a heavy ball stands.
  - Red waves build up (asked for by the user): `RED_WAVE_FLOORS` [1, 3, 4] is the least each brings
    (first wave 1, second 3, every later one 4; it was [1, 2, 3] until the user asked for a third more:
    with the cap, 13.5 → 18 red balls on average over the first five waves, for a fresh yellow that
    clears the field between waves; `red_wave_floor(waves.called)`; red waves always come
    before green ones, so `called` counts red waves). Unit test.
  - `LevelSetup.timed_waves` (levels 4–10): after the first wave, the next also comes when `Waves.wave_timer`
    runs out, red balls left or not: uniform `MIN_WAVE_INTERVAL`..`MAX_WAVE_INTERVAL` (5–10 s), new
    random length after every wave. The 1.5 s "reds all gone" wait still brings red waves sooner.
  - `LevelSetup.red_waves_before_green` (`Some(RED_WAVES_BEFORE_GREEN)` = 5 on levels 5–10; it was 3 until the
    user asked for two more, so a player isn't stuck facing heavy balls with few powerups): after that many red waves each wave
    is `GREENS_PER_WAVE` (1) green ball, on the timer only (with no red balls coming any more, the
    "reds all gone" wait would fire every 1.5 s). Unit test: levels with green waves have timed waves.
  - Caps (`wave_size`): a red wave brings `fastrand::usize(floor..=cap)` (floor clamped to the cap) but
    tops the red reinforcements on the field up to `wave_cap` at most, even below the floor (the user
    chose this: with 3 left, the third wave brings 1; unit test); a green wave nothing while `MAX_GREEN_REINFORCEMENTS` (2)
    green reinforcements are around. A wave that would bring nobody is skipped and doesn't count.
  - `LevelSetup.wave_pace`: both waits run this much faster: `LATE_WAVE_PACE` (1.2) on levels 6–10, so
    waves come 20% more often there (asked for by the user; effectively 1.25 s and 4.2–8.3 s), 1 before. Unit test.
  - No more waves once yellow is full-grown (`player::is_full_grown`, see Powerups; asked for by the user):
    the waits stand still. Balls already materializing still land. Unit test.
  - Waves only come while one of the level's own heavy balls stands (`With<HeavyBall>,
    Without<Reinforcement>`): with green reinforcements counting, the waves could never stop.
- `Reinforcement::{Red, Green}` is a component on every reinforcement, while materializing and after
  (for counting them, and to tell the level's own heavy balls apart). `Waves` resource: `called`,
  `countdown_without_reds`, `wave_timer`; reset `OnEnter(Playing)`.
- `count_down_to_next_wave` ticks both waits; `wave_is_due` runs `decide_on_wave` (resets both waits,
  picks kind and size, `None` if full) piped into `send_in_wave`, which spawns `Materializing` entities
  with the kind's look at random spots `WALL_CLEARANCE` (150) from the walls and,
  if possible (`SPOT_TRIES` 30), `BALL_CLEARANCE` (250) from every `Body`, the `Spikes` and each other. They have
  no `Body` yet (can't hit or be hit) and carry `DespawnOnExit(Playing)`.
- `materialize`: scale grows with ease-out over `MATERIALIZE_SECONDS` (0.8); `draw_materializing_rings`
  draws a gizmo ring (light red or light green) closing from 5× radius onto the ball. When done,
  `Materializing` and `DespawnOnExit` are removed and `red_ball(position)` or `green_ball(position)` is
  inserted: a normal enemy (counts for the win, may drop a powerup). With the level's `thinking_cap_share`
  as chance (`gets_thinking_cap`), it also gets a `ThinkingCap`: it puts the cap on as it lands.
- Measured (back when level 5 had 3 red waves before green and the cap was 3; its reds removed at the start, heavy balls unkillable, yellow idle with 999 lives,
  50 s): red waves at 2.4 s (1 ball), 10.5 (1, topping up to 3), 17.0 (2); green at 22.8 and 30.8; a
  timer at ~39 s brought nothing (2 green reinforcements around); after both were knocked out, the
  next green came at 48.2. With the heavy balls killable, the waves stopped once they were gone.

## Thinking caps (`src/thinking_caps.rs`, `src/tactics.rs`, `src/mindsets.rs`, `src/guards.rs`)

- Asked for by the user: a brighter "thinking cap" variant of red, green and turquoise balls with 3 HP that
  turns into a regular ball when damaged, and plans instead of following yellow blindly: predicts yellow's
  future position and the other balls', moves to block yellow's path in a way it can really make, coordinates
  with the other thinking caps and knows how the regular ones behave. Then (the v1 ones were "too risk-averse"):
  punch when closing in, seek positions for head-on hits with a run-up to knock yellow off its course, and
  remember how the player moves to counter it. Then: more aggressive ("they just avert when player comes zooming
  past, make them charge"), and the bluffing and countering mindsets (below).
- `ThinkingCap { target: Option<Vec2>, waits: bool, mind: Mind, guards: Option<Entity> }` on an enemy (`waits`: lie in wait at `target`; `guards`: the powerup it guards). Who gets one: `hand_out_thinking_caps` (`OnEnter(Playing)`,
  after both spawners) gives the level's own enemies round(`thinking_cap_share` × count), picked with
  `fastrand::choose_multiple`; each reinforcement rolls `gets_thinking_cap` as it lands (see Reinforcements).
  Level 5: 1 of 7 (a red 4 times in 7); levels 9 and 10: 5 of 8. Most reinforcements are red, so most caps are too.
- HP: the cap is the extra hit. `lose_lives` removes `ThinkingCap` on a wall hit instead of taking a life
  (see Rules), so it's bright (3 HP) → regular (2) → darkened (1) → gone.
- Look (observers): `put_on_cap` (`On<Add, ThinkingCap>`) brightens the ball's own material (`brighter`: HSL
  lightness + 0.12, saturation × 1.25; unit test) and spawns a `Cap { ball_color }` child at the top of the
  ball: a mortarboard (skullcap rectangle, `Rhombus` board, gold cord and tassel), z 2 (above the face).
  Sized from the ball's radius but at least `MIN_CAP_RADIUS` (15): in proportion it was too small to make out
  on a red ball. Slate blue with a lighter board, not black: a black board vanished against the background
  (checked in screenshots). `take_off_cap` (`On<Remove, ThinkingCap>`, also fires on despawn) restores
  `ball_color` and `try_despawn`s the cap.
- `plan_moves` (`tactics.rs`, `.before(chase_player)`), every frame, for all thinking caps at once:
  1. Yellow's path (`predict_player`, positions and velocities): 12 steps of 0.1 s (`STEPS`, `STEP_SECONDS`)
     using `Mover::advanced`, the closed form of thrust + exponential drag (unit test against frame stepping),
     clamped to the arena. Steering starts as its current `Steering` and blends toward its habit where it is
     (`PlayerHabits::usual_velocity_at`, see below) by sureness = |usual velocity| / `SURE_HABIT_SPEED` (900)
     × time ahead / `HABIT_TAKEOVER_SECONDS` (0.6), each capped at 1. No habit there: current steering only.
     That's `steering_by_habit`; `predict_player` takes the steering as a function of (time ahead, position).
     Countering caps use `steering_round_the_curve` instead (see Mindsets) and no route sections. Both readings
     (`PlayerReading`: forecast, `toward_danger` per step, route sections) are made every frame.
  2. Everyone who doesn't plan (regular enemies, dazed thinking caps, bluffing ones) is predicted first:
     `predict_regular` (thrust toward `attack_point` on yellow's predicted position each step; dazed: coast),
     bluffers `predict_settling_at` their dart spot.
  3. Thinking caps plan closest-to-yellow first; each planned one's path (`predict_heading_for` its target)
     (or `predict_settling_at` its ambush spot) joins the forecasts for the next. `Planner::plan` returns a
     `Move` (`Strike { head_for, straight_in }`, `Ambush { spot }`, `Pursue { head_for }`).
     **Meeting a charge** comes first (asked for by the user: "collide the player head-on when the player is
     charging towards", "make the resulting bounce happen at the inconvenience of the player"). `charge_at_me`:
     yellow's predicted path (segments from now through each step) comes within touching + `AIMED_AT_MARGIN`
     (40 px) of this ball, coming at it, zooming there. Then `meet_the_charge`: when they'll meet (gap along
     yellow's path / closing speed), and how far beside yellow's path this ball is then (`PlayerForecast::at`
     interpolates the forecast between steps). Only that offset decides the slant of the hit, not where along
     the path they meet, so it **lines up**: for each of `head_on_slants` (best first) the contact spot, which
     must be safe and free, and whose offset it must be able to reach in time (half the full-thrust sideways
     distance, since it brakes too; or within `SLANT_TOLERANCE` 5 px). `line_up_and_charge`: sideways a
     critically damped spring onto that offset (frequency `LINE_UP_QUICKNESS` 5 / seconds left, clamped to
     6–`MAX_LINE_UP_FREQUENCY` 30 rad/s, drag made up for), the rest of its thrust straight at yellow along its
     path; the `Move` is a `Strike` (`straight_in`, so it punches) at a point that way. No slant in reach but
     in yellow's path anyway: it holds its offset and charges. Otherwise `None`, and it plans as below.
     Why not the step search: a zooming yellow covers ~150 px per 0.1 s step, so the moment a head-on was
     reachable fell between steps, and the charge (below) then aimed at yellow's predicted position *past* the
     ball: it backed off along yellow's path, softening the hit (unit test: from 400 px it went to (122, −292),
     from 100 px to (752, −300), i.e. ran away). Heading at full thrust for a slanted contact spot (tried first)
     overshot sideways in the last frames, and the slant collapsed to ~20°.
     **`head_on_slants`**: turns of the push (`Strike::approach`, the way the hit throws yellow) away from
     straight back, `HEAD_ON_SLANTS` (0, ±0.3, ±0.6, ±0.9 rad; more is too glancing: at 52° a red's and
     yellow's centers pass 23 px apart, and each pixel is ~3° of slant), ranked by closing speed along the push
     (this ball at its current speed) × push · toward yellow's nearest danger: how hard the bounce throws yellow
     toward it. Only those at least as good as straight on. Danger behind yellow → straight; to its side →
     ~50° toward it; ahead → the most glancing (it slows yellow least). Used by the meeting and by the head-on
     strike below. Unit tests. Known wrinkle: right between two equally near walls (yellow's start line y = 0)
     the nearest danger flips as yellow wobbles, and the cap's offset with it; it ends up about straight on.
     For each step,
     `strikes_at` lists every safe, free strike, best first, and the first one it can reach then wins (it used to
     try only the best one, so an unreachable head-on hid a reachable side hit). First **head-on**: if yellow's
     predicted speed there is ≥ `ZOOMING_SPEED` (400) and
     it isn't heading within 60° of its nearest danger (`INTO_DANGER`; then a hit from behind drives it in),
     approach = −its heading turned by each of `head_on_slants`, lined up `RUN_UP_DISTANCE` (200 px) ahead for a run-up. Then `APPROACH_TURNS`
     (0, ±0.6, ±1.3 rad) away from `toward_nearest_danger` (nearest wall face or spikes reach from yellow's
     predicted position), lined up `LINE_UP_DISTANCE` behind. Last, the **charge**: if yellow is zooming and the
     step ends within `CHARGE_WITHIN_SECONDS` (0.6), approach = straight from this ball to yellow's predicted
     position (always straight in, so it punches). Why: zooming past, the head-on was out of reach and the
     line-up spots meant swerving away or round yellow (the user: "they just avert ... make them charge").
     Not for a slow yellow: charging from the wall side would just push it to the middle.
     Contact = yellow − approach × touching distance;
     it must be `is_safe` (inside the arena, outside `adversary::spikes_danger_distance`) and not `is_taken`
     (another forecast within both radii + `ELBOW_ROOM` 10 px at that step). `route_to`: straight in (plus the
     dodge lead, below) if within `STRAIGHT_IN_ANGLE` (1 rad) of behind the contact, else to the line-up spot
     (clamped `WALL_CLEARANCE` 80 px clear of the walls: aimed right at a wall, a ball runs into it), via `around_the_player` (a spot beside yellow, touching + `PASSING_ROOM`
     25 px) if the straight way passes too close. `can_cover`: full thrust toward the route for that step's
     time (only speed along it counts). The earliest reachable strike wins; none reachable → `ambush_spot` if
     yellow has routes, else the route to the last step's best strike (lead pursuit); none safe and free → `None`
     (charges like a regular one).
  4. **Punch**: a `Strike` with `straight_in`, no `Punch` yet, `is_ready_to_punch` (gap ≤ `PUNCH_RANGE` 150 px
     edge to edge, closing in) → `Punch::new(normal thrust)` is inserted (see Punch below).
  5. `chase_player` uses `target` instead of `attack_point` (lying in wait: `settle_at` it, a critically damped
     spring at `SETTLE_FREQUENCY` 6 rad/s with drag made up for), and thinking caps also swerve around every
     other enemy (`Obstacle::colleague`, see the AI above). Walls, spikes and wells as for everyone, except
     while punching: no wall braking and no colleague swerving, only spikes and the wells' hold.
  Unit tests: leads a moving yellow, hits toward the nearest wall, goes round yellow from the wrong side,
  leaves a taken spot for a side approach, regular enemies predicted to charge, meets a fast yellow head-on,
  hits one heading into a wall from behind, yellow expected to keep to its routes, ambushes on a route (and
  pursues when the spot is claimed), dodge lead, punch only close in and closing, settling comes to rest,
  a yellow zooming by close is charged, countering expects yellow to keep its curve, head-on hits slant toward
  yellow's danger (straight back when it's behind, never away from it), a charging yellow is met head-on at a
  slant (the red follows its plan frame by frame: never backs off, meets it coming at it, push ≥ 30° toward the
  wall), met straight on from close by, the forecast between steps.
- **Mindsets** (`mindsets.rs`, asked for by the user: "5% bluff moves for 10 secs something totally random,
  other 10% is figuring out trajectories player is making and devising counter-trajectories on those"):
  `ThinkingCap.mind` (`Mind { mindset, change_of_mind, next_dart }`, `Default` rolls `Mindset::at_random()`).
  `change_minds` re-rolls every `MINDSET_SECONDS` (10): `BLUFF_CHANCE` 0.05, `COUNTER_CHANCE` 0.1, else `Planning`
  (unit test of the odds).
  - `Countering`: plans as usual but reads yellow by `PlayerHabits::turn_rate`: its steering is expected to keep
    turning at that rate (`steering_round_the_curve`), so the forecast follows its curve; no ambushes (no routes).
  - `Bluffing`: `plan_moves` leaves it alone (no strikes, no punches). `dart_about` sets `target` to a random spot
    (`dart_spot`: `MIN_DART_DISTANCE`..`MAX_DART_DISTANCE`, 120–400 px from yellow, `DART_WALL_CLEARANCE` 80 px from
    the walls, outside every spikes' danger distance; unit test) with `waits` (it settles there), every
    `MIN_DART_SECONDS`..`MAX_DART_SECONDS` (0.6–1.5 s). A new bluff darts at once (`dart_right_away`).
  - Measured (level 2, 4 unkillable reds all in caps, scripted keyboard yellow, 20 s): yellow looping the arena at
    full speed, all `Planning`: 21, 21, 22 hard hits on yellow (≥ 350 px/s) with the charge, 19, 16, 15 without
    (`CHARGE_WITHIN_SECONDS` 0; both with the every-strike-per-step change), punches about equal (~28). Yellow
    circling the middle (radius 300): `Countering` 19, 19 vs `Planning` 21, 21 (no clear difference: planning
    caps learn the circle as a route). All `Bluffing`: 0 hard hits, 0 punches. Level 9 smoke test ran clean.
- **Player habits** (`player_habits.rs`, `PlayerHabits` resource; `remember_routes`, `remember_dodges`,
  `remember_turns` after `PhysicsStep` while `Playing`):
  - Routes: an 8 × 5 grid over the arena (`COLUMNS`, `ROWS`, ~200 × 180 px). Each cell keeps `seconds_spent`
    (all cells fade by e^(−dt / `ROUTE_MEMORY_SECONDS` 20)) and `usual_velocity` (follows yellow's velocity in
    the cell, e^(−dt / `CURRENT_MEMORY_SECONDS` 0.5)). A cell is on a route when `seconds_spent` ≥
    `MIN_ROUTE_SECONDS` (0.4, about two passes) and |usual velocity| ≥ `MIN_ROUTE_SPEED` (300): going back and forth cancels
    out. Forgotten `OnEnter(Playing)` (each level's layout differs).
  - `ambush_spot`: for each route section, its middle + usual direction × `RUN_UP_DISTANCE` (so yellow comes
    straight at the waiting ball, which has room for a run-up); at least `WALL_CLEARANCE` from walls,
    safe, `AMBUSH_SPACING` (200) from spots other thinking caps claimed this frame; best by seconds spent /
    (1 + distance / `AMBUSH_TRAVEL_SCALE` 500).
  - Dodges: while an enemy within `DODGE_WATCH_DISTANCE` (250 px, edge to edge) closes on yellow faster than
    `CHARGE_SPEED` (400), `dodge_side` follows yellow's steering · the fastest charger's direction `.perp()`
    (−1 to its right … 1 to its left; e^(−dt / `DODGE_MEMORY_SECONDS` 3), counting only time under a charge).
    Kept for the whole game. `dodge_lead`: on a straight-in run within 250 px, aim `DODGE_LEAD` (40 px) ×
    `dodge_side` to that side.
  - Turning: `turn_rate` (rad/s, counterclockwise +) follows the angle yellow's velocity turned since last frame
    / dt, e^(−dt / `TURN_MEMORY_SECONDS` 0.4); 0 below `MIN_TURNING_SPEED` (200 px/s); each frame's rate clamped
    to ±`MAX_TURN_RATE` (6) so a wall bounce barely counts. Unit test (a circle, then straight after a bounce).
- **Punch** (`punch.rs`): `Punch { since_start, normal_acceleration }`; `drive_punches` (after `plan_moves`,
  before `chase_player`) sets `Thruster.max_acceleration` to `PUNCH_THRUST` (2) × normal for `PUNCH_SECONDS`
  (0.3), back to normal (writes only on change), and removes `Punch` after `PUNCH_COOLDOWN_SECONDS` (1.5) more.
  Raising the thruster raises the ball's top speed, so it isn't reeling: its hit still gets the kick, and a
  punching red can still be smashed.
- **Guards** (`guards.rs`, planning in `tactics.rs`; asked for by the user: "thinking caps guard power-ups, so that
  they try to block the player's advances when there is a power up on the map"):
  - Who: `post_guards` (`.before(plan_moves)`) gives each `Powerup` one guard, `ThinkingCap.guards`: the nearest free
    thinking cap, strongest powerup first (`PowerupKind` derives `Ord`, weakest to strongest). Powerups within
    `SHARED_GUARD_DISTANCE` (60 px) of a guarded one share its guard (they stack in the middle). A guard stays on duty
    until its powerup is gone, or it's `Dazed` (smashed guards fly off; the next nearest takes over) or `Bluffing`.
    Losing the cap ends the duty too (the field goes with the component). The other thinking caps hunt as usual.
  - How (`Planner::guard`, after meeting a charge, which still comes first): if yellow's forecast comes within
    `GUARD_ZONE` (250 px) of the powerup at some step, the earliest `guarding_strike` it can make: contact on the
    powerup's side of yellow, push straight away from the powerup, **straight in only** (it never lines up or goes
    round yellow, which would leave the powerup open; the general `strikes_at` did that in a first version, and
    guards wandered off to line-up spots 400 px away). Otherwise `Move::Guard { post }` (waits, like an ambush; the
    post is claimed like one): `GUARD_DISTANCE` (120 px) from the powerup toward yellow (half the distance if
    yellow is closer than 240), clamped `WALL_CLEARANCE` from the walls. The post leads yellow's way *round* the
    powerup by `GUARD_LEAD_SECONDS` (2 / `SETTLE_FREQUENCY`, how far a settling ball trails a moving spot), at most
    `MAX_GUARD_LEAD` (0.8 rad). Not yellow's forecast position: a first version used that, and when yellow rushed at
    the powerup its position 0.33 s ahead was already past it, so the post flipped to the far side at the worst
    moment. An unsafe post (near spikes or a well; e.g. the lower half round the middle on level 7) → it plans as usual.
  - `Planner.throw_toward` (was `toward_danger`): which way a hit should throw yellow, per step: toward its nearest
    danger, or for a guard `away_from(powerup)`. So a guard meeting a charge slants away from the powerup (in
    practice straight on: yellow coming at the powerup, straight back is already away).
  - Measured (level 2, enemies unkillable and kept in caps and `Planning`, yellow 999 lives; a bot yellow goes
    straight for a `Heavier` powerup dropped in the middle, reset to fresh at a corner (±600, ±300) after each
    pickup; 1 s before the next drop; time to pickup; fastest possible ~0.85 s). Rushing at once, 4 enemies, 60 s:
    guards 1.49 / 1.63 s vs all hunting 1.79 / 1.65. Waiting 2 s after the drop (so the guard can take its post),
    timed from the rush, 90 s: 4 enemies: guards 1.57 / 1.67 (no pickup under 1.0 s) vs 1.53 / 1.78 (some at
    0.8); 1 enemy: guard 1.11 / 1.03 vs hunter 1.31 / 1.39 (but the hunter cost yellow 15 wall hits vs 8–13).
    Guard hits land from between (side ≈ 1), punching, at 800–1900 px/s impact, and mostly knock yellow back
    (−100 to −500 px/s toward the powerup), but the guard is smashed and flies off: a red ball (2.7× lighter) can
    block once, not hold. Post 220 px / zone 350 was tried: no better (1.11 / 1.06; 1.46 / 1.66). So guards make
    every rush contested rather than powerups much harder to get; heavy guards would block far better.
- Measured (first version: no punch, head-on or habits) with a scripted yellow (level 2, 4 reds, 15 s, 3 runs each; "caps" = every red in a thinking cap,
  re-capped when knocked off, enemies unkillable, yellow 999 lives). Yellow patrolling a loop: regular reds never
  caught it (0 hard contacts), bumping each other 10–13 times; thinking caps reached it 10–12 times and bumped
  0–3 times. Yellow hunting the nearest red: thinking caps cost it 4–5 lives (regular 0–2), were hit hard 2–10
  times (21–27) and hit walls 4–18 times (16–24). Yellow idle: thinking caps cost it 4–6 lives (regular 6–8):
  they spread round it instead of all ramming from the middle side, but hit walls 5–7 times (18–21).
  Mortal enemies, caps only at the start (so the extra hit counts), 25 s: hunting yellow lost 2–4 lives
  against thinking caps, 1 against regular reds; idle yellow 7–16 vs 16–20. Levels 9 and 10 as set up
  (5 and 6 of 8 in caps), hunting yellow, 40 s: ~12 lives lost on both; reinforcements arrived in caps.
- Measured after punch, head-on and habits, same scripts (all 4 reds in caps, unkillable; "before" = the first
  version): 15 s, 3 runs each. Hunting yellow lost 4–6 lives (before 2–3), idle 5–6 (4–5), with 23–30 punches per
  run. Patrolling yellow 1 each (0–2): routes took ~10 s to show at the first threshold (3 passes), so it was
  lowered to 2. Patrol 30 s (6 runs; before 3): 1–7 lives lost (1–4), average speed change per hard hit on yellow
  440–683 px/s (454–496), and hits that reversed yellow's course appeared (0–4 per run, 0 before). Levels 9 and 10
  as set up, mortal enemies, hunting yellow 40 s: 11–15 lives lost on level 9 (4 runs), 13 on level 10 (2 runs),
  vs 10–12 before; 8–12 hits per run reversed yellow. Before `WALL_CLEARANCE`, 13–19.
  Seen in these runs, not caused by the thinking caps: a regular turquoise between a corner well and a wall
  (levels 8–10) grinds along the wall, sending a `WallHit` nearly every frame for 1–2 s (up to 265 enemy wall
  hits in a run). Its keep-out zone round the well (~460 px with the margin) is wider than the well's 375 px
  inset, and swerving from it (avoidance 1.5) outweighs `avoid_walls` (at most 1).
- Measured meeting a charge (level 2, all 4 reds in caps and `Planning`, unkillable, yellow 999 lives, keyboard-
  scripted yellow, 30 s; a "charge" = a hit with yellow ≥ 400 px/s into a non-dazed cap, ≥ 350 px/s impact,
  repeated contact within 0.25 s counted once). "Long charges" (yellow locks the arrow keys toward a cap
  ≥ 250 px away for 0.9 s or until a hit), 4 runs, before → after: caps came at yellow in 67/88 → 72/89
  charges, backed off 11 → 6; yellow's velocity toward its nearest wall rose by 149 → 338 px/s per charge on
  average; a yellow wall hit followed within 0.7 s after 20% → 35% of charges. "Hunting" (yellow steers at the
  nearest cap every frame: close-range fights), 3 runs: came at it 24/52 → 52/78, backed off 20 → 4, toward
  the wall +100 → +280 px/s. Level 4 (green caps): greens met yellow at 37–76° and threw it toward a wall at up
  to ~1500 px/s. Yellow wall hits per run didn't change clearly (~20 either way, noisy). Two in-between
  versions were measured and dropped: heading for the slanted contact spot (sideways overshoot, ~25° slants;
  toward the wall +240) and aiming 80 px past it.

## Debugging tips

- To test without a person playing: temporarily add systems to `main.rs` that press keys
  (`ButtonInput::<KeyCode>::press` in `PreUpdate` after `bevy::input::InputSystems`), set velocities,
  log state with `eprintln!`, and take screenshots with `Screenshot::primary_window()` +
  `.observe(save_to_disk(path))` at frame 90+ (earlier frames are black while shaders compile).
  Back up `main.rs` first and restore it afterwards.
- Check that `cargo build` actually succeeded (exit code) before running: a failed link leaves the
  old binary in place, and you'll be testing stale code.
- After a crash or power loss during a build, linking can fail with `rust-lld: error: undefined hidden
  symbol` (half-written incremental cache). `cargo clean -p poksu` fixes it.
- Recording a clip: insert `TimeUpdateStrategy::ManualDuration(1/60 s)` so game time advances by exactly
  one step per frame however slowly screenshots are saved, and save a screenshot every second step
  (30 fps). Then `ffmpeg -framerate 30 -start_number N -i f_%05d.png -frames:v 150 -vf scale=960:540
  -c:v libwebp_anim -quality 80 -loop 0 out.webp`. ffprobe and older PIL can't read animated WebP
  timing; check the `ANMF` chunks' durations instead. `docs/level8_gameplay.webp` was made this way
  (24 s recorded with a bot playing yellow, busiest 5 s picked from logged hits, smashes and knockouts).
- The game opens fullscreen on the user's screen; if a ball moves "by itself", check for real key presses first.
- Rarely, the app segfaults or hangs during graphics startup (before any game code runs). Rerunning works.
- Once, the window stayed 800×600 instead of going fullscreen (5 later launches were fine). If the
  arena looks small (`Arena.half_size` ≈ 333×250 instead of 800×450), that's what happened.
- Frame-based test scripts: trigger actions relative to entering `Playing`, not absolute frame numbers,
  because of the `GetReady` pause.

## Spikes (`src/spikes.rs`)

- Up to two `Spikes`, per level, each at a `SpikesPlace` (also a component on the spikes):
  `LevelSetup.red_shredder: Option<SpikesPlace>` and `.gravity_wells: &[WellSetup { gravity, place }]`
  (levels 9 and 10 have two wells, `BottomLeftCorner` and `TopRightCorner`, both `INTENSE_GRAVITY`, and no shredder).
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
  (and 9) start yellow at `CORNER_WELL_PLAYER_START` (−200, 250), ~400 px out, as far as the start was from the
  well below the middle: with no input it's pulled in after ~1.8 s (vs ~1.0 s from 300 px). The level 8 intro uses short
  lines: a long one ran over the shredder. Spawned `OnEnter(GetReady)` (so they show with the intro), removed on exit
  from `Won` / `Lost` (`remove_spikes`). Not a `Body`: nothing bounces off them, so after a round ends
  (no `lose_lives`) balls roll straight over them.
- Look: a 12-point star mesh (`star_mesh`: a triangle fan from the center; positions, normals and UVs,
  tips at `OUTER_RADIUS` 17, dips at `INNER_RADIUS` 10; halved at the user's request), with a darker
  core child on top. z −0.2, under the balls. `spin_spikes` turns them slowly (`SPIN_SPEED` 0.6 rad/s), purely for show.
- `throw_balls_off_spikes`: a `Body` touches spikes when the stretch it moved this frame
  (`touch_on_path`: `closest_point_on_segment` from position − velocity × dt to position, not just the
  end point: near the well balls get fast enough to skip over the spikes between frames) comes closer
  than its radius + `KILL_REACH` (14, a bit inside the tips). Then:
  - enemies (any spikes): `spew_out_enemy` throws it out at `ENEMY_SPEW_SPEED` (3500 px/s; a red's `SpeedLimit`
    is raised for that flight, since at 2500 reds fell back into level 8's well at 60 fps) in a random
    direction within `MAX_SPEW_TURN` (60°) of straight out (further round it would skim or cross the
    spikes), and it costs one life (or the cap) like a wall. Asked for by the user; spikes used to
    knock enemies out at once, whatever lives they had, so older measurements of enemies "shredded" or
    lost in a well are from before;
  - the yellow ball: both throw it back out to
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
  (at 5×10⁷: yellow ~118 px, red ~125, green ~201, turquoise ~262). Unit tests (inverse square; pull at the point of no return).
  Measured: yellow with no input is pulled in from its start in ~2.2 s (level 8 with the well below the middle; ~1.2 s from the corner well). With yellow held
  in a corner for 10 s (4 runs) no enemy died in the well (after the AI changes above); dazed reds
  still fall in. `draw_gravity_well_rings` (the user asked for subtler rings that still show the inverse-square
  danger): contour rings of the pull, so they bunch up toward the well (radius =
  `point_of_no_return(player::ACCELERATION × pull share)`), with alpha ∝ pull (`RING_MAX_ALPHA` 0.3 at
  yellow's point of no return, ~118 px at level 8, ~74 at level 7, and inside it), in `RING_COLOR`, a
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

- `LEVELS: [LevelSetup; 10]`, asked for by the user: 1: 2 reds. 2: 4 reds. 3: + 1 green. 4: 2 greens.
  5: + turquoise, first thinking caps. 6: + red shredder. 7: + gravity well, `MILD_GRAVITY` (2×10⁷). 8: `INTENSE_GRAVITY`
  (5×10⁷), the setup the user called a good final level, with the well and shredder moved to opposite corners.
  9: level 8 with the shredder turned into a second intense well, and two turquoise balls. 10: level 9 again
  ("similar to the ninth", the user asked); it had 70% thinking caps, until the user set both 9 and 10 to 60% "for now".
  `LevelSetup.thinking_cap_share`: 0 on levels 1–4, then 0.1, 0.22, 0.34, 0.46, 0.6, 0.6
  (`TWO_WELLS_THINKING_CAP_SHARE`; the user gave level 5's 10% and the 60%; the steps between are ours). Unit tests. Reds stay at 4 from level 2 on ("level 3 adds
  one green" read as cumulative); level 8 had 3 reds before levels existed. Each `LevelSetup.intro`
  explains what's new (levels 1–3 are the user's own short wording: "Mash red balls to the walls, arrow
  keys to move.", "More adversaries, plus balls provide more mass and punch.", "Beefy green one."); `show_level_intro` adds "Lives: N" and "Space: start".
- Spawners read `Res<Level>` and `level.setup()`: `spawn_adversaries` (`red_balls`), `spawn_heavy_balls`
  (`green_balls`, `turquoise_balls`), `spawn_spikes`, `spawn_player` (`Lives(PlayerLives)`, at
  `player_start`). Each of those ball lists is the start positions (`TWO_RED_BALLS`, `FOUR_RED_BALLS`, ...).
  Levels 9 and 10 have their own (`TWO_WELLS_*`): the top right well sits where the enemies usually start, so they
  start in a band below it, each outside its keep-out distance, with the reds' straight paths to yellow's
  start ≥ 288 px from either well (from further right a red's path passed ~200 px under the well, and
  2 of 3 test runs lost a red there within 3 s). Corner-hold test (yellow holding up-left, 999 lives,
  4 runs): no early losses at the top right well; 1–2 reds lost in the bottom left well per run, as on
  level 8 under the same test (1–3). Powerups don't carry over: every level spawns a fresh yellow.
- Lives: `PlayerLives` (starts at `STARTING_LIVES` 5; was 3 until the user asked for 5) is what the next level's yellow starts with.
  `award_extra_lives` (`OnEnter(Won)`): the surviving yellow's `Lives` + `LIVES_PER_CLEARED_LEVEL` (3; the user
  asked for 2, then 3, briefly 5, then 3 again; it was 1). The win message shows "+3 lives, now N". `go_to_next_level`
  (`OnExit(Won)`): level + 1, or after the last level (10) a new run (level 1, 5 lives). `start_new_run`
  (`OnExit(Lost)`): level 1, 5 lives. The red shredder and the gravity well's spikes each
  cost yellow one life, like a wall.
- There's no level select: the temporary number-key jump (keys 1–8 on the intro screen, before level 9) was removed
  at the user's request. To test a level, see the test-script pitfalls below.
- HUD: "Level N    Lives K" top left (`Anchor::TOP_LEFT`, follows `Arena` resizes, writes only on
  change). K: the yellow's `Lives` while `Playing`, 0 after game over, otherwise `PlayerLives`.
- Tested by script, when runs still started with 3 lives (all 8 levels: counts, spikes, well strength, lives 3 → wall hit 2 → +1 per level,
  wrap to level 1 / 3 lives after level 8, game over → level 1 / 3 lives) and screenshots of the intros
  and messages. Test-script pitfalls: `ButtonInput::press` on a key that's still "pressed" isn't a
  new press: call `release` first, or later presses do nothing. To start a test at level N, setting
  `Level` even in `PreStartup` is too late for the first intro (the initial `OnEnter(GetReady)` runs
  first, so level 1's spikes spawn): also `NextState::set(GetReady)` once to re-enter it.
