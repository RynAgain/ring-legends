# Performance

## Targets (Apple M-series laptop, release build)

| Scenario | Target |
|---|---|
| 250 citizens, 3000 items, 10 in-game years, 1x speed | Sim tick p99 < 4 ms, steady 60 fps render |
| 1000+ creatures (250 citizens, 750 animals and enemies), 10,000+ unique items, a siege in progress | Sim tick p99 < 4 ms, render p99 < 16.7 ms (60 fps) |
| Same at max speed | >= 30x real time |
| Worldgen, 512x512 regions, 250 years history | < 60 s |
| Save or load mid-game | < 2 s, autosave never blocks play |

Soak tests in `tools/soak` record tick percentiles and fail the run if a target regresses. The soak runs 250 citizens by default, so every change is checked at the target population. Run it on an idle machine: other heavy work (a release build elsewhere) inflates p99 several times over.

### Entity and item scale

DF play slows badly in the low hundreds of creatures and with tens of thousands of items. Our goal is to stay smooth at 4 times that creature count.

- **Creatures are not all equal.** Citizens think about jobs. Animals and most enemies run cheaper behaviour (graze, follow, flee, attack nearest) on slower periods, time-sliced across ticks. A sieging army moves as squads that share one path and split near the target.
- **Shared paths.** Hundreds of creatures heading for one place (a meeting hall, the fort gate) use one flow field from that target instead of one search each.
- **Items cost nothing while still.** Items sit in a spatial index per chunk and are never iterated each tick. Only items being carried, decaying or burning are active, and decay runs on a slow period. Bulk goods are quantities (03 Storage), so 10,000 unique items means 10,000 real tools, clothes and furniture, not 10,000 stones.
- **Rendering redraws only what changed.** The map is drawn per chunk and only dirty chunks are redrawn. Creatures and items on screen are batched sprites, and off-screen ones cost nothing to draw.

Soak scenarios grow with the sim: `--citizens 250` and `--animals 100` now (750 animals hold the budget with p99 unchanged), then an `--items` flag (M3), and a siege scenario in M7. Each one gates its milestone on the targets above.

Gate M3b status: perf2 to perf5 are in (stockpile search cut short per region, mood and animal strides, miner-work regions, shelter and care lookups). `soak --cpu-time true` times each tick on the thread's CPU clock so a loaded machine does not read as a slow tick, and `soak --auto-fort true` runs the Full auto preset. On a quiet machine the default 8x20000 soak keeps p99 under 1 ms and max under 3 ms of thread CPU time with no deaths; with the Full auto preset a 20000 tick run did 5 to 8 plan passes of layout and 172 to 180 of jobs with the same p99. The century run on the Full auto preset is gated at p99 under 4 ms and max under 16 ms; read the numbers on an idle machine, since a loaded one inflates even CPU time.

Gate M10 status: `soak --perf true --seeds 8 --ticks 20000` runs plain and magic scenarios per seed and prints a pass/fail table against the targets above; all 81 lines pass (p99 under 4 ms, max under 16 ms, save and load under 2 s, max speed over 30x, worldgen 513 by 513 for 250 years in 0.4 s, a weak check of the worldgen budget). The tool-search shortcut that skips searches already known to be hopeless cut the worst tick from 26.4 to 2.7 ms on seed 1 and from 24.1 to 2.9 ms on seed 2 (worst of eight seeds then 5.0 ms). The F12 frame-time log (`~/.ring-legends/perf.txt`) is built but has not been read from a real play session.

### Play area cost

`--chunks N` sets the soak's play area. Four seeds of 10,000 ticks with 250 citizens on an M4:

| Play area | Tiles | Tick p99 | Worst tick |
|---|---|---|---|
| 4 by 4 chunks | 64 by 64 | 0.59 to 0.91 ms | 1.8 to 3.0 ms |
| 6 by 6 | 96 by 96 | 0.96 to 1.84 ms | 3.0 to 5.6 ms |
| 10 by 10 | 160 by 160 | 4.6 to 5.4 ms | 10 to 21 ms |
| 16 by 16 | 256 by 256 | 7.7 to 11.8 ms | 21 to 31 ms |

The site picker's estimate uses the mean of the four seeds' p99 at each size and scales by tile count between them, so 9 by 9 still fits the 4 ms budget (about 3.8 ms) and 10 by 10 and up are shown over it.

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
