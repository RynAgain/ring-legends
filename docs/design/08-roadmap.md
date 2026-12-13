# Roadmap

Each milestone ends with something playable or measurable. Do not start the next one before the exit criteria pass. The colony loop, people, world, society, threats and machines come before magic, because they are the main game.

Every DF fortress-mode system is assigned to a milestone in [10-df-parity.md](10-df-parity.md).

| # | Milestone | Exit criteria |
|---|---|---|
| M0 | Headless core (done) | Workspace builds. 3D chunk map, citizens walk and dig via `Command`s, deterministic replay test passes, soak harness runs |
| M1 | First pixels (done) | Bevy client renders the map, z-slicing, camera, selection, drag-to-designate digging, channels and ramps |
| M2 | Colony loop | Needs (food, drink, sleep), job board, priorities grid, stockpiles, hauling, constructions, furniture, cave-ins, zones and burrows, stamps and housing policy (see 11), 5 core workshops with profiles, farming, cooking, brewing, basic fluids and fire, save and load. A colony survives a year in a soak test, and 250 citizens hold the 07 tick budget |
| M3 | Living people | Attributes, skills, personality, thoughts and stress, relationships, children and aging, body and health with hospitals, remaining workshops and industries, animals and husbandry |
| M4 | Worldgen + history | Terrain, biomes, caverns, 3 species, 250-year history, in-game legends view, embark picker, migrants with real pasts, weather |
| M5 | Society | Positions and nobles, justice, religion and temples, taverns and performances, guilds, visitors, trade and diplomacy |
| M6 | Books | Writing, copying with drift, reading, libraries, translation, loss. History books reveal map sites |
| M7 | Threats + war | Military squads, history-driven raids and sieges, combat, deep threats, world missions, storyteller. Siege soak: no stalled army across 50 seeds, and 1000+ creatures with 10,000+ items hold the 07 budget |
| M8 | Machines + fluids | Power networks, pressure fluids, conveyors, mills, lifts, minecarts, bridges, traps, levers and sensors |
| M9 | Artifacts + magic | Aptitude, 4 schools, strain, curses, forging tiers 1 to 4, The One with its decline curve and Keepers |
| M10 | Polish pass | Alerts, overlays, rebinding, stamp suggestions and starter library, arena sandbox, tutorial-free first 10 minutes, perf targets and century soak in 07 pass |

M1 status: rendering, z-slicing with a faded view of the level below, camera, citizen selection, drag-to-designate for mine, stairs, channel and ramp, cancel, priorities 1 to 7, blueprints, ore-only and follow-vein digging, 3D box designation across z-levels, paint designation, removing stairs and ramps, hidden rock, and typed level and zoom fields are done. Every M1 parity row is covered.

M2 status: the client redraws only changed chunks (one texture per chunk column, a per-tile cache of what each tile depends on). A clean soak with 250 citizens runs at p99 0.41 to 0.76 ms. Bulk goods, floor stockpiles and hauling are in: digging stone or ore drops one unit, haulers carry up to 10 units to the nearest stockpile tile (40 units, one material per tile), and each citizen has mining and hauling labors. The client has stockpile tools, draws stockpile tiles and goods, and toggles the selected citizen's labors. The soak at 250 citizens with random stockpiles and labors runs at p99 0.73 to 0.81 ms. Stamps (see 11) have dig and stockpile layers, capture, rotate, mirror, repeat placement and a text library with six starter stamps. Walkable regions (merged in place on digs that only add, rebuilt on channels and removals) let assignment skip citizens with nothing reachable, which halved the soak p99 to 0.21 to 0.23 ms. Designations no citizen can reach get a red digit plate. Hunger, thirst and sleep are in: each rises a tick through fine, seek, urgent and critical stages. Idle citizens go for food or drink past seek, working ones only past urgent and only when a pile is reachable. Citizens sleep where they stand, and at the limit hunger and thirst kill. Food and drink are bulk goods; the embark brings 150 of each. With supplies dropped every 1,000 ticks, the soak met about 5,150 needs per seed. Haul assignment now runs from each loose pile: one search finds a stockpile tile with room, shared by every trip from that pile, then a short search finds the nearest idle hauler. Regions whose stockpiles cannot take a material are skipped without a search, and one pass hands out at most 12 trips. The soak runs at p99 0.5 to 1.2 ms, max 2.7 to 3.5 ms (per-citizen search with the same budget: p99 0.7 to 1.6 ms, max 3.4 to 4.3 ms), with 5 to 10% fewer hauls finished.

After M10: adventure mode, retire and reclaim settlements, several settlements per world, scripting, more schools and mythic artifacts.
