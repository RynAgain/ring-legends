# Ring Legends

A colony simulation game written in Rust: a deep colony loop in a living, simulated world.

## Layout

| Crate | Purpose |
|---|---|
| `crates/sim` | Headless, deterministic simulation: chunked 3D map with hidden rock and ore veins, citizens with labors, prioritised dig jobs and blueprints, bulk goods, floor stockpiles and hauling, stamps, walkable regions, hunger, thirst and sleep, constructions, beds, bedrooms and dormitories, a housing policy, commands, invariants |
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
| Shift + wheel, PgUp / PgDn, `.` / `,` | Change z-level. Change it mid-drag for a 3D box |
| `G` or click Level, `Z` or click Zoom | Type a level or zoom percent, `Enter` to apply, `Esc` to cancel |
| WASD, arrows, middle drag | Pan |
| `M` `U` `H` `R` `E` `X` `Esc` | Mine, Stairs, Channel, Ramp, Remove stairs/ramps, Cancel, Select |
| `P`, `V` | Set priority on existing designations, activate plans |
| `K`, `L` | Mark or clear stockpile tiles |
| `Y`, `]` | Stamp tool, next stamp. Click to place, drag to repeat. `R` rotates and `F` mirrors |
| `C` | Capture the plan in a box as a new stamp, saved to `~/.ring-legends/stamps/` |
| `Q` | Plan beds on floor tiles. Builders bring 3 stone or ore and build each one. `X` (cancel) removes a plan |
| `I` | Zone tool: drag a bedroom. Press again for dormitory, then clear zone |
| Housing button | Cycle who gets free bedrooms first: earliest arrivals, or miners, haulers or builders, then earliest arrivals |
| `J` | Give the bedroom under the pointer to the selected citizen, locked to them. With nobody selected, free it for the housing policy |
| Mining / Hauling / Building buttons | Turn a labor on or off for the selected citizen |
| `-` / `=`, or click Priority | Priority for new designations (1 first, 7 last) |
| `O` | Cycle selection: all tiles, ore only, follow vein |
| `B` | Plan only: new designations wait until activated |
| `T` | Shape: box (drag a rectangle) or paint (every tile you drag over) |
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
