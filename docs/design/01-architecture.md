# Architecture

## Workspace

Same split as Wizard Ball: a pure-Rust core with no engine dependency, plus a thin Bevy client.

```
crates/
  sim/        headless, deterministic simulation. No Bevy. Owns the world state and the tick.
  worldgen/   terrain, civilizations, history simulation. Produces a World for sim.
  defs/       data definitions (materials, creatures, items, reactions, spells) loaded from files
  pixel-art/  sprites, tiles, palettes, fonts (procedural and loaded)
  game/       Bevy app: rendering, input, UI. Reads sim state, sends Commands.
  tools/      headless runner, soak tests, legends exporter, profiling harness
```

M0 has `sim` and `tools`. The other crates are added in the milestone that needs them. The world map (`sim::Atlas`, see 02) lives in `sim` for now and moves to `worldgen` when history arrives.

Rules:
- `sim` and `worldgen` never depend on `game`. The client sends `Command`s (designate, prioritise, draft, build) and reads snapshots and `Event`s.
- Everything a player can do goes through `Command`. That gives us replays, a headless test harness and later, scripting.

## Simulation core

- **Fixed tick.** 1 tick is one in-game "moment". Speeds are 1x/3x/6x/max ticks per real second. Pause is free.
- **Systems run at their own rates.** Movement every tick, needs every 10, temperature every 50, plant growth every 500. Each system declares its period. The scheduler spreads work across ticks so no tick spikes.
- **ECS-style storage, our own.** Struct-of-arrays component stores keyed by generational `EntityId`. We may adopt `bevy_ecs` as a standalone crate if it earns its place. Decide at M0 (see open questions).
- **Determinism.** One seeded RNG stream per system (like Wizard Ball's `rng.rs`), fixed iteration order and no `HashMap` iteration in sim logic. The same seed plus the same commands gives the same world. Soak tests rely on this.

## World data model

- **Map:** 3D tiles in 16x16x16 chunks. A tile packs into a `u32`: material id (12 bits), shape (wall/floor/ramp/stair/open: 4 bits), designation and flags. Fluids, temperature and contaminants live in sparse per-chunk layers, allocated only where they exist.
- **Entities:** citizens, creatures, items, buildings, books, artifacts. All share `EntityId`.
- **History store:** an append-only log of `HistoricalEvent { id, tick, kind, actors, place, refs }`, plus figures, sites and civilizations. Worldgen and play write to the *same* store (see 02).

## Data definitions and mods

Content lives in RON files under `assets/defs/`: materials, creatures, plants, items, reactions, spells, name grammars. Mods are folders that add or patch defs. Files are loaded once at start into dense id tables, so the sim never touches strings at runtime.

## Saves

`serde` + `postcard`, carrying a format version and migrations. Autosave runs on a background thread from a snapshot copy so play never stops.

Now: a save is the bytes `RLSV`, a little-endian format version, then the whole `World` in postcard. Scratch buffers and walkable regions are left out and rebuilt from the map on load, and a load is checked against the world invariants before it replaces the running colony. A version other than the current one is refused; migrations come once a save format has shipped. A soak colony of 250 citizens saves to about 170 KB in 0.2 ms and loads in 1.4 ms, so autosave (every season, 5,000 ticks) runs between steps; the background thread waits until saves are big enough to need it. `zstd` waits for the same reason. Each world has a folder under `~/.ring-legends/worlds/` holding its map (`world.rlworld`: the bytes `RLWD`, a version, then the `Atlas` in postcard; a load checks the region count against the size) and its colonies' saves, named `<colony> auto` and `<colony> quick`. Every file is written to a `.partial` file first and renamed, so a crash never leaves half a save.

## Client

The Bevy client keeps what a tile shows apart from how it is drawn. `render/mod.rs` turns the world into a `Decor` per tile (designation, goods, furniture, tree, zone and so on), caches what each tile depends on so only changed chunks are redrawn, and hands each tile to an `Art`. An `Art` says how many pixels a tile has and paints one tile from the map and its `Decor`; it also makes the creature images. `render::Baked` is the only art now: 32 pixels a tile, baked from code art (`render/pixel.rs`) rather than worked out pixel by pixel each draw. Ground (grass, each floor and wall material, unknown rock) is baked once into a seamless sheet 16 tiles square, and each level starts at its own place in the sheet. Everything drawn over a tile (stockpile hatching, zone tint, plot, tree, furniture, site, goods, item, designation) is baked on first use into an overlay of the pixels it changes, kept in a cache keyed by its look. Painting a tile copies its square of the sheet, applies wall shading from a table and blends its overlays. Ground, tile shapes and sprites are all drawn on the full 32 pixel grid (`PX`). Chunk images are sized by the art and shown at 32 world units a tile (`TILE`), so 100% zoom shows one art pixel per screen pixel. A tile set or an HD ASCII look is still a second `Art`. HUD text (top line, the box about the pointer and the selected citizen, the side panels) is built in `hud.rs` as plain strings, so it is tested without Bevy.

## Testing

- Unit tests in each crate.
- `tools/soak`: N seeds x M simulated years headless. It asserts invariants (no entity in solid rock, no reservation leaks, no dead citizen with active jobs) and records tick-time percentiles.
- Golden worldgen: a fixed seed must produce the same history hash. Any change to it is reviewed deliberately.
