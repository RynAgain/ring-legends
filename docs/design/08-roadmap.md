# Roadmap

Each milestone ends with something playable or measurable. Do not start the next one before the exit criteria pass. The colony loop, people, world, society, threats and machines come before magic, because they are the main game.

Every DF fortress-mode system is assigned to a milestone in [10-df-parity.md](10-df-parity.md).

| # | Milestone | Exit criteria |
|---|---|---|
| M0 | Headless core (done) | Workspace builds. 3D chunk map, citizens walk and dig via `Command`s, deterministic replay test passes, soak harness runs |
| M1 | First pixels (in progress) | Bevy client renders the map, z-slicing, camera, selection, drag-to-designate digging, channels and ramps |
| M2 | Colony loop | Needs (food, drink, sleep), job board, priorities grid, stockpiles, hauling, constructions, furniture, cave-ins, zones and burrows, 5 core workshops with profiles, farming, cooking, brewing, basic fluids and fire, save and load. A colony survives a year in a soak test |
| M3 | Living people | Attributes, skills, personality, thoughts and stress, relationships, children and aging, body and health with hospitals, remaining workshops and industries, animals and husbandry |
| M4 | Worldgen + history | Terrain, biomes, caverns, 3 species, 250-year history, in-game legends view, embark picker, migrants with real pasts, weather |
| M5 | Society | Positions and nobles, justice, religion and temples, taverns and performances, guilds, visitors, trade and diplomacy |
| M6 | Books | Writing, copying with drift, reading, libraries, translation, loss. History books reveal map sites |
| M7 | Threats + war | Military squads, history-driven raids and sieges, combat, deep threats, world missions, storyteller. Siege soak: no stalled army across 50 seeds |
| M8 | Machines + fluids | Power networks, pressure fluids, conveyors, mills, lifts, minecarts, bridges, traps, levers and sensors |
| M9 | Artifacts + magic | Aptitude, 4 schools, strain, curses, forging tiers 1 to 4, The One with its decline curve and Keepers |
| M10 | Polish pass | Alerts, overlays, rebinding, templates, arena sandbox, tutorial-free first 10 minutes, perf targets and century soak in 07 pass |

M1 status: rendering, z-slicing with a faded view of the level below, camera, citizen selection, drag-to-designate for mine, stairs, channel and ramp, cancel, priorities 1 to 7, blueprints, ore-only and follow-vein digging, 3D box designation across z-levels, hidden rock, and typed level and zoom fields are done. Still to do from the M1 parity rows: removing stairs and ramps, and paint designation.

After M10: adventure mode, retire and reclaim settlements, several settlements per world, scripting, more schools and mythic artifacts.
