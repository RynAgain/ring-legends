# Performance

## Targets (Apple M-series laptop, release build)

| Scenario | Target |
|---|---|
| 250 citizens, 3000 items, 10 in-game years, 1x speed | Sim tick p99 < 6 ms (warning above 4 ms), worst tick < 16 ms, worst frame < 33 ms, steady 60 fps render |
| 1000+ creatures (250 citizens, 750 animals and enemies), 10,000+ unique items, a siege in progress | Sim tick p99 < 6 ms (warning above 4 ms), worst tick < 16 ms, render p99 < 16.7 ms (60 fps), worst frame < 33 ms |
| Same at max speed | >= 30x real time |
| Worldgen, 512x512 regions, 250 years history | < 60 s |
| Save or load mid-game | < 2 s, autosave never blocks play |

The 6 ms is about 54% of one core at the top speed of 90 ticks a second, which leaves the frame room to render; Ryan chose it on 2026-12-21 over the earlier 4 ms, so large and deep maps may ask for a fast CPU. A tick p99 over 4 ms is a soak WARNING line, not a failure. The worst frame is not timed by the soak (it has no renderer); the F12 frame log covers it.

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

The site picker's estimate uses the mean of the seeds' p99 at each size and scales by tile count between them. Tiers by estimated p99: up to 6 ms no warning; 6 to 12 ms "Needs a fast CPU: top speed may lag"; over 12 ms "Needs a high-end CPU: fast speeds will lag". Depth counts in the estimate (5% per measured depth).

### Depth cost (4 chunks deep, zdepth stream)

The embark map is 4 chunks (64 levels) deep: 12 levels of sky, the ground, three cavern layers and the magma sea. `soak --depth N` builds the real `Atlas::ground` at N chunks deep, with a dug shaft every 2500 ticks, 250 citizens, 8 seeds of 20,000 ticks, `--cpu-time true`, on an M4 (stage A used the old ground; the rows marked B are the new ground):

| Run | Tick p99 mean / worst seed | Worst tick | Largest save | Slowest save, load | Peak memory |
|---|---|---|---|---|---|
| 4x4, 2 chunks deep (A) | 1.20 / 1.42 ms | 7.6 ms | 384 KB | 34 ms, 87 ms | 16 MB |
| 4x4, 4 deep (A) | 1.18 / 1.34 | 6.7 | 657 KB | 9 ms, 59 ms | 32 MB |
| 6x6, 2 deep (A) | 2.02 / 2.67 | 11.5 | 741 KB | 12 ms, 57 ms | 34 MB |
| 6x6, 4 deep (A) | 2.09 / 2.70 | 11.6 | 1354 KB | 20 ms, 85 ms | 42 MB |
| 4x4, 4 deep (B) | 1.19 / 1.38 | 7.1 | 681 KB | 26 ms, 21 ms | 30 MB |
| 4x4, 8 deep (B) | 1.19 / 1.37 | 6.7 | 1236 KB | 3 ms, 48 ms | |
| 6x6, 4 deep (B) | 2.08 / 2.74 | 13.9 | 1415 KB | 3 ms, 46 ms | |
| 6x6, 8 deep (B) | 2.07 / 2.74 | 13.0 | 2643 KB | 31 ms, 148 ms | |
| 8x8, 4 deep (B, 3 seeds) | 3.29 / 4.04 | 18.4 | 2357 KB | 13 ms, 63 ms | |
| 10x10, 2 deep (B, 3 seeds) | 5.43 / 6.72 | 27.9 | 1890 KB | 9 ms, 100 ms | |
| 10x10, 4 deep (B, 3 seeds) | 5.33 / 6.43 | 26.7 | 3629 KB | 9 ms, 166 ms | |
| 16x16, 4 deep (B, 2 seeds) | 8.26 / 11.34 | 44.0 | 9076 KB | 29 ms, 180 ms | |

Depth costs memory and save size (about double per doubling of depth) but no tick time: p99 is the same at 2, 4 and 8 chunks deep. Under the 4 ms warning line, 4 chunks deep holds at 4x4 and 6x6 (worst seed 1.4 and 2.7 ms) and at 8x8 on average (worst seed 4.0 ms, a warning); 10x10 and 16x16 pass the 6 ms gate only on average and the worst seeds go over it, which is why the picker tiers them. The worst tick holds under 16 ms at 4x4 and 6x6 (13.9 ms at most) and goes over it from 8x8 up (18 to 44 ms); those are single spikes the p99 does not see, and the soak only gates the default size. The generating cost of the ground is 0.004 to 0.19 s, nothing next to the world's 0.2 to 0.6 s.

### Fort stress

`soak --fort-stress true --years 3 --chunks N --seeds 4` runs the Full auto preset from the game's own embark (7 founders on the real ground, 4 chunks deep unless `--depth` says otherwise, 150 food and drink, seeds, and a kit of 4 picks, 4 axes, wood, stone and metal; `--bare true` drops the kit; `--dry true` founds on the first site with no water near instead, south of the frozen north) with a friendly town sending migrants, and feeds nothing in. Tick times are thread CPU time. `--years` counts run years of 20,000 ticks, not game years, and a month below is a twelfth of one. It writes one CSV row per month (`--csv DIR`, file `fort_stress.csv`: citizens, rooms, built, levels dug, workshops, items, beds, food, drink, deaths by cause, tantrums, phase, tick p50/p99/max, peak RSS) and prints a table. It fails if the fort dies, if nothing grows (no new peak of citizens, rooms, built, levels, workshops or beds) and the phase holds for a run year, if an invariant breaks, if a month's p99 reaches 6 ms, or if any tick after the first goes over 16 ms. The first tick is left out because it builds the regions, which the game pays at load.

First numbers, 4 seeds of up to 3 years on an M4 (run p99 per seed; all runs failed, see below):

| Play area | Tick p99, seeds 0 to 3 | Worst tick | Peak memory | How the runs ended |
|---|---|---|---|---|
| 4x4 | 1.16, 1.10, 1.14, 1.00 ms | 25 to 555 ms | 19 MB | 3 died by month 7; 1 invariant break |
| 6x6 | 2.47, 1.65, 1.58, 1.30 | 133 to 694 | 28 MB | 3 died (months 15 to 19), 1 stalled |
| 8x8 | 2.19, 1.99, 1.45, 2.99 | 152 to 566 | 38 MB | 3 died, 1 over 16 ms |
| 10x10 | 4.06, 3.13, 2.51, 1.66 | 243 to 396 | 52 MB | 3 died, 1 stalled |
| 12x12 | 4.31, 2.00, 2.75, 2.03 | 114 to 425 | 71 MB | 1 died, 1 stalled, 2 over 16 ms |
| 16x16 | 5.93, 3.82, 3.75, 3.79 | 445 to 861 | 112 MB | all alive at 3 years, all over a limit |

- **p99 crossing.** The first seed to pass 4 ms is 10x10 (4.06); the mean of four seeds passes 4 ms at 16x16 (4.32). 6 ms: no run p99 reaches it (worst 5.93 ms, 16x16), but one 16x16 month (the first) had a p99 of 7.85 ms. These forts stay at 1 to 12 citizens and 20 to 90 rooms, so this is the map's cost with a small fort on it, the same as the play area table, not the cost of a big fort. Rerun when auto fort keeps a fort alive.
- **Worst tick.** Every run has ticks over 16 ms, at every size. The first eight logged per seed all fall on tick 20 of a day (where the auto fort's daily pass runs; not profiled further) and run 17 to 860 ms; 4x4 has them too (seed 2: 390 ms). This is the first limit broken.
- **Worst tick, after #7.** The spikes were Layout looking for a room site: each want searched 12 boxes (4 rings on 3 levels) and planned the whole stamp at every spot, about 50,000 plans for a Family suite, nearly all refused for an outline over open air. A fill now asks two quick questions first: whether the box holds a taken tile (a running sum per level, so a few lookups for any box) and whether an outline tile is open air. The starter bench works out each tile's floor and hazard check once, not once per overlapping footprint, and stops at the nearest fitting spot. On 4x4 seed 0, 1 year: worst tick 609 to 18 ms, ticks over 16 ms 75 to 4, wall time 13.8 to 1.3 s, with the same citizens, rooms and builds. Seeds 1 to 3 still had 340 to 420 ms ticks: there the spots were refused for a single cell (a bench over open air, "Build the floor first", or a dig the tile cannot take, about 60,000 plans on seed 1). A fill now also plans each kind of cell on each tile once and skips a spot with a refused cell before planning it whole. On 4x4 seeds 0 to 3, 1 year, worst tick 23 / 403 / 416 / 338 ms to 22 / 24 / 23 / 32 ms, ticks over 16 ms 16 / 8 / 10 / 71 to 8 / 3 / 1 / 41, wall time 1.8 / 2.6 / 2.8 / 4.1 to 1.5 / 0.8 / 0.9 / 1.9 s, same citizens, rooms and builds. The ticks left over 16 ms are Layout's site search failing on every box each pass; follow-up issue.
- **Worst tick, after #128.** Every slow tick the soak listed fell on tick 20 of a day, Layout's pass: a failing site search ran all its boxes (4 rings on up to 3 levels, for each shortfall) in one tick, 14 to 150 ms. The pass now runs over the following ticks, boxes until about 4000 tiles of box are spent a tick (a box is scanned whole), and posts its proposals and advice when the last box is done, so a pass that finds a site gives the same proposals; a new day's pass drops one still running. `Taken` also marks hand-edited tiles and zones by box instead of asking every tile (about 200 boxes each), and a fill asks about a turned stamp's box once, not once per turn. Fort stress, 12 seeds, 3 years: ticks over 16 ms 1130 to 238, worst month p99 2.91 to 1.28 ms, worst tick 143.8 to 35.7 ms. Citizens and rooms differ from before: the spread pass sees the world a few ticks later. What is left are runs of ticks 10 apart in `assign_work`, a separate cost.
- **Worst tick, after #140.** The runs of ticks 10 apart were `assign_builds`: a site whose builder is a waiting citizen barred from it by their burrow searched the whole region for that citizen every pass, once per open site (30 to 44 searches, 13 to 24 ms). Picking a citizen to send now first checks that someone waiting in the pile's region may work at the spot and passes the caller's test, and skips the search when nobody does; the choice is the same, since the search would have found nobody. Fort stress, 12 seeds, 3 years: ticks over 16 ms 330 to 40 on a loaded machine, outcome columns identical; the 40 left are not `assign_work` (seed 6, every 250 ticks) or only partly (seed 4, one tick with `assign_work` at 10.5 ms of 16.3). Worst `assign_work` time left is about 13 ms.
- **Worst tick, after #142.** Seed 6's 16 to 24 ms tick every 250 ticks was the end of Layout's pass: with no site for a first bedroom, the search for trees to fell (`clear_for_bedroom`) checked every tile of every bedroom-sized box, so each tile many times over, and it ran again every day the pass found no site. It now works each tile out once per level and leaves out levels with no tree. Mining's pass now asks whether a wall is beside open ground before the far larger hazard look round it. Both pick the same tiles as before. Measured on 161b142: seed 6 worst tick 23.6 to 15.2 ms. On 21d4858 seed 6 was already under 16 ms (13.0 to 14.5 ms) because the run had changed; there, over the 12 seeds, the tree search's worst fell from 15 to 23 ms to 4 to 5 ms, and on seed 10 Mining's worst pass from 8.5 to 4.7 ms with half the hazard looks (wall time). Isolated ticks of 16 to 21 ms are left, among them some day passes (`pass_day`).
- **Worst tick, after #142, second part.** With the alert holding every idle citizen to the shelter, each hauling and building pass (every 10 ticks) still searched for store room for each loose pile, and for material for each planned site, before finding that nobody might take the job. Seed 31 had 906 ticks over 16 ms of 60,000 (p99 26 ms in its worst run, max 48 ms). A pile nobody may haul is now skipped unless a later pile of its kind can be hauled (finding no room for it bars that one too), and sites after the last one somebody may build are left alone. The same code is in 21d4858: it showed once a new world kept a fort sheltered for years. Seed 31 now has no tick over 16 ms (p99 3.7 ms, max 8 ms), with the same monthly state hashes on seeds 0 to 11, 26 and 31. Seed 26's four day-pass ticks of 16 to 26 ms are the same before and after (CPU time, shared machine).
- **First thing that breaks in the fort.** Beds: no bed is ever made (workshops stay at 0 in every run, so no carpenter), and the "fewer beds than citizens" line fires at month 3 in every run. Defence is next: giant animals maul the founders (`Mauled` is the main cause of death, with `Bled` after it) and a colony of 7 is dead by month 7 to 19 on most small maps. Food and drink are not the limit (most of the 150 food is left at month 7), and tantrums are rare (0 to 12 in a run, up to 38 at 16x16).
- **Also found.** 4x4 seed 1 broke the lever, bridge and trap invariant at tick 6663. With `--bare true` (no tools) the fort builds nothing and all four seeds die, at 4x4 between tick 11,700 and 35,300.

### Iso view (#173)

The iso view holds one mesh per chunk level, with a quad per tile piece at that piece's depth, so the depth buffer sorts it with the creatures. The camera's depth range is 100 (at the default 1000 neighbouring levels tie). A pan bakes only what comes on screen, plus at most 4 layers a pass from a ring ahead of it, and keeps layers within a wider ring. A change to the map works the level marks out again over the next few passes and hashes only the layers whose marks or chunk moved, so lower levels on screen can lag by a few frames while the colony runs.

Measured headless and offscreen on an Apple M4, 1920x1080, test build at opt-level 3, on a day-145 save (128x128x64, 43 citizens). Times in ms; "in, normal, out" are zoom 0.25, 1 and 4. These are CPU costs, not frame rate.

| Paused, mean / p95 / max | Before: in | normal | out | After: in | normal | out |
|---|---|---|---|---|---|---|
| Still, main world | 3.0/5.0/28.9 | 2.5/3.1/3.8 | 4.4/5.0/9.6 | 2.1/2.8/4.5 | 2.2/3.5/5.2 | 2.0/3.0/4.8 |
| Still, render world | 2.3/3.5/38.5 | 16.0/16.5/19.5 | 145/148/288 | 1.5/2.0/10.3 | 2.4/3.7/5.2 | 5.5/7.7/26.7 |
| Panning, main world | 6.2/33.4/66.3 | 18.4/49.9/79.9 | 41.6/87.9/96.5 | 2.2/2.9/12.0 | 3.3/7.5/19.5 | 2.5/3.4/8.4 |
| Panning, render world | 2.2/3.8/17.6 | 16.0/19.2/29.1 | 100/145/157 | 1.4/2.0/5.1 | 2.6/4.0/6.9 | 5.0/6.0/6.7 |

| Other | Before: in / normal / out | After |
|---|---|---|
| Frame after goods alone change, main world (median) | 26.5 / 39.4 / 74.9 | 4.4 / 4.3 / 4.4 in the worst of 6 frames (23 over all 6) |
| Layers compared with the map after that change | 64 / 234 / 693 | at most 1 |
| First bake | 89 / 213 / 540 | 100 / 215 / 522 |
| Layer images at first view, MB | 48 / 161 / 461 | 53 / 169 / 463 |
| Pieces held after panning | 2,880 / 9,838 / 28,307 sprites | 6,571 / 16,681 / 28,609 quads |

### Moving water (#225)

Waves are worked out in the shader from a small picture of the water's kind, depth and shore, and one of noise. Both are kept until the map changes; each frame only the clock is sent. Measured offscreen on an Apple M4, release build: whole frame in ms, lower quarter of 30 rounds on a busy machine. At the coast water fills most of the screen; inland there is none.

| View | Coast: before | after | Inland: before | after |
|---|---|---|---|---|
| Flat | 1.61 | 1.65 (+2.7%) | 1.64 | 1.67 (+2.1%) |
| Iso | 1.61 | 1.70 (+5.5%) | 1.67 | 1.71 (+2.5%) |
| Flat, far out | 1.61 | 1.69 (+4.9%) | 1.64 | 1.68 (+2.6%) |
| Iso, far out | 1.90 | 1.85 (-2.4%) | 1.98 | 2.02 (+1.9%) |
| First person | 2.29 | 2.38 (+3.6%) | 2.17 | 2.22 (+2.3%) |

Near views cost the same with a shader that paints one flat colour, so what is left there is the fixed cost of two more kinds of material, not the waves.

### Lands (#203)

Ground is baked once for each patch of each land; where two meet, a tile copies runs of pixels from both by a table of edges. Measured offscreen on an Apple M4, release build, at the heart of a site of each land: ms, lower quarter of 30 rounds.

| Frame | Meadow: before | after | Wetland: before | after | Steppe: before | after | Tundra: before | after |
|---|---|---|---|---|---|---|---|---|
| Flat | 1.65 | 1.66 | 1.68 | 1.67 | 1.66 | 1.65 | 1.65 | 1.65 |
| Iso | 1.71 | 1.71 | 1.77 | 1.76 | 1.68 | 1.68 | 1.68 | 1.67 |
| Flat, far out | 1.66 | 1.67 | 1.70 | 1.70 | 1.68 | 1.67 | 1.67 | 1.66 |
| Iso, far out | 1.78 | 1.78 | 2.33 | 2.29 | 2.11 | 2.12 | 2.05 | 2.04 |
| First person | 2.21 | 2.20 | 2.31 | 2.31 | 2.23 | 2.24 | 2.17 | 2.19 |

| Work when the map changes | Meadow | Wetland | Steppe | Tundra |
|---|---|---|---|---|
| Bake of a chunk, flat | 0.44 to 0.45 | 0.75 to 0.79 | 0.89 to 0.91 | 0.98 to 0.98 |
| Bake of a chunk, iso | 2.81 to 2.88 | 1.49 to 1.57 | 0.70 to 0.73 | 0.41 to 0.42 |
| Marks of a whole level | 0.37 to 0.43 | 0.81 to 1.01 | 0.36 to 0.42 | 0.30 to 0.36 |
| Whole site in first person | 49.7 to 51.5 | 50.4 to 51.7 | 46.8 to 50.5 | 40.5 to 43.3 |
| Pictures in first person | 144 to 181 | 108 to 268 | 107 to 147 | 95 to 133 |

### Seasons and snow (#255)

A step of the year is painted a few chunks a frame beside the old picture, 2 ms a frame at most. Measured as for the lands, 3 runs each, before and after.

| Frame | Meadow | Wetland | Steppe | Tundra |
|---|---|---|---|---|
| Flat | 1.67 → 1.66, -0.4% | 1.69 → 1.69, -0.2% | 1.67 → 1.67, +0.2% | 1.67 → 1.66, -0.1% |
| Iso | 1.72 → 1.73, +0.3% | 1.77 → 1.77, +0.2% | 1.69 → 1.70, +0.7% | 1.68 → 1.68, -0.2% |
| Flat, far out | 1.67 → 1.67, +0.1% | 1.72 → 1.73, +0.6% | 1.68 → 1.70, +0.8% | 1.66 → 1.67, +0.1% |
| Iso, far out | 1.78 → 1.78, +0.3% | 2.34 → 2.29, -1.9% | 2.13 → 2.17, +1.8% | 2.02 → 1.99, -1.3% |
| First person | 2.21 → 2.23, +0.9% | 2.35 → 2.32, -1.3% | 2.27 → 2.28, +0.5% | 2.21 → 2.19, -0.6% |

| Work when the map changes | Meadow | Wetland | Steppe | Tundra |
|---|---|---|---|---|
| Bake a chunk, flat | 0.45 → 0.46, +2.5% | 0.78 → 0.80, +2.6% | 0.91 → 0.92, +1.1% | 0.98 → 0.99, +1.4% |
| Bake a chunk, iso | 2.84 → 2.65, -6.8% | 1.54 → 1.07, -30.4% | 0.73 → 0.68, -7.1% | 0.42 → 0.38, -10.5% |
| Marks of a whole level | 0.41 → 0.42, +1.7% | 0.99 → 1.03, +3.7% | 0.42 → 0.43, +1.6% | 0.36 → 0.37, +3.1% |
| Build a site, first person | 50.7 → 51.9, +2.3% | 53.2 → 53.3, +0.3% | 50.9 → 49.4, -3.1% | 42.3 → 42.0, -0.8% |

The worst of 150 frames after a step, best of 3 rounds, worst of 11 steps from autumn through snow and melting to spring. While a step is painted a frame costs about 2 ms more.

| Worst frame, still → while a step is painted | Meadow | Forest | Tundra |
|---|---|---|---|
| Flat | 1.9 → 4.2 | 1.8 → 4.9 | 2.0 → 4.3 |
| Iso | 2.0 → 4.1 | 1.9 → 4.3 | 1.9 → 4.1 |
| Flat, far out | 2.1 → 4.3 | 1.9 → 5.0 | 2.0 → 4.4 |
| Iso, far out | 2.1 → 4.6 | 2.5 → 4.4 | 2.2 to 4.3 → 5.0 |
| First person | 4.5 → 5.7 | 5.4 → 6.7 | 4.4 → 5.4 |

### Winter clothes (#261)

241 people outdoors in deep snow, in normal clothes before and winter clothes after, and 250 citizens in the soak. Frames are the middle of eight pairs in turns on a busy machine.

| | Cost |
|---|---|
| Frame, flat | +1.5% |
| Frame, iso | +0.1% |
| Frame, first person | +0.5% |
| Frame, empty lands | -2.1% to +0.8% |
| Tick, middle and p99 | none measured |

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
