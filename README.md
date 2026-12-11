# Ring Legends

A colony simulation game written in Rust: a deep colony loop in a living, simulated world.

## Layout

| Crate | Purpose |
|---|---|
| `crates/sim` | Headless, deterministic simulation: chunked 3D map, citizens, dig jobs, commands, invariants |
| `crates/tools` | `soak` harness: many seeds and ticks with random orders, invariant checks, tick-time percentiles |
| `crates/game` | Bevy client: map rendering with z-slicing, camera, selection, drag-to-designate |

## Play

```sh
cargo run --release -p game
```

| Input | Action |
|---|---|
| Left drag | Designate with the current tool |
| Left click (Select) | Select a citizen |
| Right click | Cancel the drag, or back to Select |
| Wheel | Zoom |
| Shift + wheel, PgUp / PgDn, `.` / `,` | Change z-level |
| WASD, arrows, middle drag | Pan |
| `M` `U` `H` `R` `X` `Esc` | Mine, Stairs, Channel, Ramp, Cancel, Select |
| `Space`, `1` `2` `3` | Pause, speed |
| `N` | Spawn a citizen under the cursor (debug) |

## Build and test

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --release -p tools --bin soak -- --seeds 8 --ticks 20000 --max-p99-ms 4
```

## Design

See [docs/design](docs/design/README.md).

## License

MIT
