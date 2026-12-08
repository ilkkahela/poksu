# Poksu

**Knock them into the walls before they knock you.**

![Poksu: five seconds of level 8, with smashes, explosions and a red ball knocked into the gravity well](docs/level8_gameplay.webp)

<sub>Level 8: five seconds of real gameplay.</sub>

Poksu is a small, fast, fullscreen 2D arcade game made with [Bevy](https://bevyengine.org/).
You are a googly-eyed yellow ball with a lot of momentum. Angry red balls (and, later, some much
bigger ones) are trying to shove you into the edges of the screen. Shove them first.

Everything runs on real physics: you steer by thrusting, and balls bounce, collide and fly off
each other at full speed. Hit hard enough and things get violent.

## How to play

| | Keyboard | Gamepad |
|---|---|---|
| Move | Arrow keys or WASD | Left stick |
| Start / continue | Space or Enter | A (bottom button) |
| Quit | Escape | |

- **Walls hurt.** Every wall hit costs a life. You start with 5 and earn three more for every
  level you clear. Each enemy goes down on its second wall hit (third if it wears a thinking cap).
- **Ram hard.** Hit a red ball fast and you *smash* it: it flies off dazed and can't steer away
  from the wall. A fiery trail behind you means you're going fast enough.
- **Grab the plus balls.** Knocked-out enemies sometimes leave a powerup behind. Each one makes you
  heavier and bigger: more mass and more punch.
- **Use them against each other.** Red balls can't stand each other and pop violently apart when
  they collide. A red ball that hits a heavy ball gets flung away, dazed.

## The cast

| | Who | What they do |
|---|---|---|
| 🟡 | **You** | Fast, heavy for your size, and the only one with googly eyes. |
| 🔴 | **Red balls** | Quick and numerous, but light. Smash them into the walls. |
| 🟢 | **Green balls** | Slow bruisers that win a pushing match and can't be smashed. Ram them at full thrust to jolt them away. |
| 🔵 | **Turquoise ball** | The biggest and heaviest of all. Always drops a huge powerup. |
| ✴️ | **Red shredder** | Spiky star that knocks out any enemy touching it. Throws you back like a wall does. |
| 🟣 | **Gravity well** | Magenta spikes that pull every ball in, gently from afar and violently up close. Enemies get shredded; you get punched back out, minus a life. |
| 🎓 | **Thinking caps** | From level 5, some enemies wear a mortarboard. They're brighter and take an extra hit, and they plan: they cut you off, meet you head-on, punch, and learn your habits. Now and then one bluffs. |

When only heavy balls are left, fresh red balls materialize, so you can always find a powerup.
From level 5, after five waves of red balls, green ones come instead.

## Ten levels

1. Two red balls: learn to ram.
2. Four red balls, and the powerups start to matter.
3. A green ball joins in.
4. Two green balls.
5. The turquoise giant arrives, and the first enemies in thinking caps.
6. The red shredder appears: smash enemies into it.
7. A gravity well pulls everything in.
8. A stronger well and the shredder sit in opposite corners. Slip past them if you're quick.
9. Both spikes are gravity wells now, and there are two turquoise giants.
10. Level 9 once more, for the final round.

[![Poksu: the yellow ball takes on two green bruisers and a pack of red balls on level 4](docs/screenshot-cropped.png)](docs/screenshot.png)

<sub>Level 4. Click for the full screen.</sub>

Clear all ten and you've beaten the game. Lose all your lives and the next run starts over from
level 1.

## Building and running

You need [Rust](https://www.rust-lang.org/tools/install) (stable, edition 2024). On Linux, Bevy
also needs a few system libraries: see Bevy's
[Linux dependencies](https://github.com/bevyengine/bevy/blob/main/docs/linux_dependencies.md).

```sh
git clone https://github.com/ilkkahela/poksu.git
cd poksu
cargo run --release
```

The first build compiles Bevy and takes a while (up to ~20 minutes on a modest machine); after
that, rebuilds take seconds. Debug builds (`cargo run`) are smooth too, because the dependencies
are always compiled with optimizations.

The game opens fullscreen on your primary monitor. Press Escape to quit.

### Development

```sh
cargo test                   # physics and gameplay unit tests
cargo clippy --all-targets   # lints
cargo fmt                    # formatting
```

The code is split into small Bevy plugins, one per file in [`src/`](src/): physics, the player,
the enemies' AI, spikes and gravity wells, powerups, levels and so on. Each file starts with a
comment explaining what it does and why. [`CLAUDE.md`](CLAUDE.md) holds detailed design notes
and tuning history.

## License

[MIT](LICENSE) © 2026 Ilkka Hela
