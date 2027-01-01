# Ring Legends design docs

Ring Legends is a colony simulation in the spirit of Dwarf Fortress: a deep colony loop in a living world, and stories that emerge from it. It aims to be readable and playable like RimWorld, with a pixel-art high-fantasy tone.

| Doc | Covers |
|---|---|
| [00-vision.md](00-vision.md) | Pillars, audience, non-goals, what we beat DF and RimWorld at |
| [01-architecture.md](01-architecture.md) | Crates, simulation core, data model, determinism, modding |
| [02-worldgen-and-history.md](02-worldgen-and-history.md) | World generation, simulated history, how the setting and its stories emerge |
| [03-colony-sim.md](03-colony-sim.md) | Citizens, jobs, pathing, items, less tedium, war and sieges |
| [04-books-and-knowledge.md](04-books-and-knowledge.md) | Books as real game objects: authorship, copying, teaching, lore, loss |
| [05-artifacts-and-magic.md](05-artifacts-and-magic.md) | Learned magic, material-tier forging, the First Star |
| [06-ui-and-controls.md](06-ui-and-controls.md) | Interface, controls, legibility, the "why" panel |
| [07-performance.md](07-performance.md) | Budgets, the causes of DF's "FPS death" and how we avoid them |
| [08-roadmap.md](08-roadmap.md) | Milestones with exit criteria |
| [09-machines-and-automation.md](09-machines-and-automation.md) | Power, machines that do real work, logic and sensors |
| [11-management-scaling.md](11-management-scaling.md) | Running 250 citizens with the effort of 20: stamps, housing policy, needs planner, roles |
| [12-peoples.md](12-peoples.md) | Men, dwarves, elves, orcs, goblins and wildblood: attributes, bodies, lifespans, looks |
| [13-life-and-lineage.md](13-life-and-lineage.md) | The register of people, genesis and lineage, life stages, couples and births |
| [14-living-world.md](14-living-world.md) | Settlements, the world clock, parties that travel, word spreading, raids and migrants from real places |
| [15-factions-and-treaties.md](15-factions-and-treaties.md) | Factions of towns, relations, envoys, treaties for trade caravans, migration and alliance |
| [16-ui-style-guide.md](16-ui-style-guide.md) | Rules for every panel, menu and key: two levels, one way back, fixed layout, the checklist |
| [10-df-parity.md](10-df-parity.md) | Every DF fortress-mode system mapped to a milestone, and how parity is tracked |
| [parity-backlog.md](parity-backlog.md) | DF flavour features for later, and DF behaviour we skip on purpose |
| [open-questions.md](open-questions.md) | Decisions not made yet |

Each doc is a living proposal. When a decision changes, update the doc in the same commit as the code.
