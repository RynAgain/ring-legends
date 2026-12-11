# Performance

## Targets (Apple M-series laptop, release build)

| Scenario | Target |
|---|---|
| 200 citizens, 3000 items, 10 in-game years, 1x speed | Sim tick p99 < 4 ms, steady 60 fps render |
| Same at max speed | >= 30x real time |
| Worldgen, 512x512 regions, 250 years history | < 60 s |
| Save or load mid-game | < 2 s, autosave never blocks play |

Soak tests in `tools/soak` record tick percentiles and fail the run if a target regresses.

## Why DF slows down, and our answer

| Cause in DF (as widely reported by players) | Our answer |
|---|---|
| Pathfinding: many agents, long paths, unreachable targets | Hierarchical regions, a reachability check before assigning jobs, path caches |
| Item count grows forever | Bulk goods are quantities, not items (see 03 Storage). Plus stacking, decay, auto-disposal of junk, containers as single entities |
| Single-threaded sim | Systems declare read and write sets. Independent systems run in parallel (rayon), deterministic merge order |
| Fluids and temperature everywhere | Sleep regions, active-chunk lists, coarse temperature |
| Every entity updated every tick | Per-system rates, time-sliced across ticks |
| Off-map world simulated in detail | Coarse background history sim with a fixed per-tick budget |

## Long-run world health

Late-game worlds in DF tend to break: dead references, stuck entities, factions in impossible states. We treat this as a correctness problem.

- **Invariants** checked in soak tests and in debug builds: every reference points at a live entity or an explicit "lost" record, every figure is at one place, every army has a valid state, every civ with no members is closed.
- **Compaction:** dead figures and old events move to a compact archive. The legends view can still read them, but the active sim never iterates them.
- **Century soak:** `tools/soak` runs 100 in-game years headless per seed and fails on any invariant break or tick-time regression.

## Rules for contributors

- No per-tick allocation in hot systems. Reuse buffers.
- No string handling in the sim. Ids only.
- Every new system declares its period and is added to the profiler overlay.
- Measure before optimising: a `tracing` span per system, and the in-game profiler overlay shows the top 10 systems.
