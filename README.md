# Poksu

**Spiritual homage to old "Koules" game on Linux, Rust+Bevy.**

[![Poksu: the yellow ball takes on two green bruisers and a pack of red balls on level 4](docs/screenshot-cropped.png)](docs/screenshot.png)

<sub>Level 4. Click for the full screen.</sub>

Poksu is a small, fast, fullscreen 2D arcade game made with [Bevy](https://bevyengine.org/).
You are a googly-eyed yellow ball with a lot of momentum. Angry red balls (and, later, some much
bigger ones) are trying to shove you into the edges of the screen. 

You just gather momentum and smash your adversaries to wall.

## How to play

| | Keyboard | Gamepad |
|---|---|---|
| Move | Arrow keys or WASD | Left stick |
| Start / continue | Space or Enter | A (bottom button) |
| Quit | Escape | |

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

## AI Disclaimer

Project uses AI extensively
