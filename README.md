# Ring Legends

A colony simulation game written in Rust: a deep colony loop in a living, simulated world.

## Layout

| Crate | Purpose |
|---|---|
| `crates/sim` | Headless, deterministic simulation: chunked 3D map with hidden rock and ore veins, citizens with labors, prioritised dig jobs and blueprints, bulk goods, floor stockpiles and hauling, stamps, walkable regions, hunger, thirst and sleep, constructions, beds, bedrooms and dormitories, a housing policy, workshops and items, trees, farming with seasons, cooking and brewing, wild animals, hunting, taming and herds, commands, invariants |
| `crates/tools` | `soak` harness: many seeds and ticks with random orders, invariant checks, tick-time percentiles |
| `crates/game` | Bevy client: map rendering with z-slicing behind an `Art` trait, camera, selection, drag-to-designate, a one-line top bar, a toolbar by category, citizen and stock panels and a key help overlay (`F1`) |

## Play

```sh
cargo run --release -p game
```

Press `F1` in the game for the full key list; it is built from the same table the game reads keys from.

| Input | Action |
|---|---|
| Left drag | Use the current tool. Change level mid-drag for a 3D box |
| Left click (Select) | Select a citizen; their labor buttons appear |
| Toolbar | Pick a category (Dig, Zones, Build, Orders, Animals, Stamps) to show its tools. Options such as priority show only for tools that use them |
| `F2`, `F3` | Citizen list (click a citizen to select and centre on them), stock |
| Right click | Cancel the drag, or back to Select |
| Wheel, `G` / `Z` | Zoom; type a level or zoom percent |
| Shift + wheel, PgUp / PgDn, `.` / `,` | Change level |
| WASD, arrows, middle drag | Pan |
| `Space`, `1` `2` `3` | Pause, speed |
| `M` `U` `H` `R` `E` | Mine, stairs, channel, ramp, remove stairs and ramps |
| `X`, `P`, `V`, `B` | Cancel, set priority, activate plans, plan only |
| `-` / `=`, `O`, `T` | Priority for new designations, ore or vein selection, box or paint |
| `K`, `L` | Mark or clear stockpile tiles |
| `Y`, `]`, `C` | Stamp tool, next stamp, capture a stamp. With the stamp tool, `R` rotates and `F` mirrors |
| `Q` | Build; press again for the next piece: bed, workshops, wall, chair, table |
| `I`, `J` | Zones (bedroom, dormitory, clear); give a bedroom to the selected citizen |
| Shift `X`, Shift `F`, Shift `T` | Fell trees, farm plots, animal orders (tame, slaughter, clear) |
| Shift `=` / `-`, Shift `]` / `[`, Shift `R` | Workshop orders, standing order, next recipe |
| Shift `J`, Shift `K` / `L` | Workshop profile; link input or product stockpiles |
| `F5`, `F9` | Quicksave, load the quicksave. The game also autosaves every season. Saves live in `~/.ring-legends/saves/` |
| `N` | Spawn a citizen (debug) |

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
