# Dwarf Fortress feature parity

Goal: every major system a DF fortress-mode player relies on has a planned home in Ring Legends, either matched, improved or deliberately replaced. Nothing is quietly dropped.

This list comes from DF's publicly documented gameplay (genre mechanics only). We never copy DF code, data, names or text (see 00, IP rules).

Status key:
- **Match**: same role as DF.
- **Improve**: same role, fixes a known DF pain point (noted).
- **Replace**: a different system covering the same need (noted).
- **Post-1.0**: planned, after the 1.0 milestones.

Milestones refer to [08-roadmap.md](08-roadmap.md).

## World and worldgen

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Worldgen parameters (size, history length, civs, beasts, minerals) | Match | M4 | Presets plus an advanced panel |
| Terrain, biomes, rivers, erosion, climate, seasons, weather | Match | M4 | See 02 |
| Good, evil and savage regions | Replace | M4 | Ley-line strength and corruption level per region (see 05) |
| Underground cavern layers | Match | M4 | 3 layers with their own ecology |
| Aquifers (light and heavy) | Improve | M4 + M8 | Shown before embark and before digging, with clear ways to seal or pump them |
| Magma sea and a sealed deep realm | Match | M4 | Original deep realm, its own threat type in M7 |
| Simulated history, civs, sites, figures | Improve | M4 | Goals and grudges drive events (see 02) |
| Megabeasts, titans, semi-megabeasts | Match | M4 + M7 | Original creature defs |
| Legends mode | Improve | M4 | In-game, gated by what your people know. No external viewer needed |
| Map and legends export | Match | M4 | `tools` exporter |
| Embark site finder and embark prep (skills, items, animals) | Improve | M4 | Search by resources and history ("near a ruined library") |
| World keeps running during play | Improve | M4 | Budgeted background sim (see 07) |

## Digging and building

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Dig, channel, up/down stairs, ramps | Match | M0 (dig, stairs), M1 (channel, ramps) | |
| Cave-ins and structural support | Match | M2 | Visible support overlay before you dig |
| Smoothing, engraving (engravings depict history) | Match | M3 + M4 | Engravings pull real history events |
| Constructions (walls, floors, ramps, stairs, fortifications) | Match | M2 | Templates and drag-build (see 06) |
| Doors, hatches, bridges (raising, drawbridge), floodgates, grates | Match | M2 (doors, hatches), M8 (bridges, floodgates) | |
| Furniture: beds, tables, chairs, cabinets, chests, statues, wells | Match | M2 | |
| Room value and quality | Match | M3 | Shown live while you build |
| Zones: meeting hall, pasture, garbage, water source, hospital, tomb | Match | M2 + M3 | |
| Burrows | Match | M2 | Also used for civilian alerts |
| Forbid and dump designations | Match | M2 | Plus auto-junk (see 07) |
| Tree cutting, plant gathering | Match | M2 | |

## Economy and production

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Workshops (carpentry, masonry, craft, jeweler, mechanic, kitchen, still, loom, clothier, tannery, butcher, farmer, fishery, ashery, kiln, glass, smelter, forge, siege) | Match | M2 (5 core), M3 (rest) | Same roles, our own names |
| Workshop profiles (who may work there, skill limits) and linked stockpiles | Improve | M2 | Set from the workshop panel, with kitchen ingredient restrictions |
| Work orders and manager | Improve | M2 | Standing orders ("keep 20 meals") with conditions |
| Stockpiles, bins, barrels, wheelbarrows | Improve | M2 | Filters like RimWorld, containers count as one entity |
| Hauling | Improve | M2 | Batched; machines take fixed routes (09) |
| Minecarts and tracks | Match | M8 | Part of machines |
| Farming above and below ground, seeds, fertilizer, seasons | Match | M2 | |
| Cooking, brewing, food and drink preferences | Match | M2 | |
| Fishing, hunting, trapping vermin | Match | M3 | |
| Butchery, tanning, rendering fat, soap | Match | M3 | |
| Mining ores, gems, smelting, alloys, metallurgy | Match | M2 (ores), M3 (alloys) | |
| Glass, ceramics, ash, lye, potash | Match | M3 | |
| Weaving, clothing, dyes | Match | M3 | Clothing wear |
| Beekeeping, honey, wax | Match | M3 | |
| Papermaking, parchment, bookbinding | Match | M6 | Writing materials for books (see 04) |
| Musical instruments and toys | Match | M5 | Instrument types generated per civ, used in performances |
| Item quality levels and decorations | Match | M2 | |
| Masterworks and makers' fame | Match | M4 | Needs the history log, so it lands with worldgen |
| Trade caravans, trade depot, prices, broker | Improve | M5 | Prices shown up front, no hidden appraisal skill gate |
| Wealth and its effect on attackers and migrants | Match | M5 | Visible "attention" meter |

## People

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Attributes, ~100 skills, skill rust | Match | M3 | |
| Personality facets, values, preferences | Match | M3 | |
| Thoughts, memories, emotions, stress | Improve | M3 | Every mood modifier shows its source (see 06) |
| Breakdowns: tantrums, depression, berserk, oblivious | Match | M3 | Warning signs are visible earlier |
| Needs (alcohol, prayer, socializing, crafts, learning...) | Match | M3 | Knowledge need ties to books (04) |
| Relationships, marriage, children, aging, death | Match | M3 | |
| Migrants and petitions | Improve | M4 + M5 | Migrants are real figures with pasts |
| Visitors (performers, scholars, mercenaries, monster hunters) | Match | M5 | |
| Strange moods and artifacts | Replace | M9 | Inspiration with material-tier rules (see 05) |
| Ghosts, burial, coffins, memorial slabs | Match | M3 | |
| Clothing and nudity thoughts | Match | M3 | |
| Cave adaptation, sunlight and outdoors thoughts | Match | M3 | |
| Children, play and childhood memories | Match | M3 | |

## Health

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Body parts, tissues, layered wounds, pain, bleeding | Match | M3 | Readable paper-doll |
| Hospitals, diagnosis, surgery, setting bones, sutures, crutches, traction | Match | M3 | |
| Infections, syndromes, poisons, diseases | Match | M3 | |
| Contaminants, blood, vomit, miasma, cleaning | Match | M3 | Sparse layers (see 01) |
| Disabilities, prosthetics | Match | M3 | |

## Society

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Positions and nobles (leader, manager, bookkeeper, broker, sheriff, ...) | Match | M5 | |
| Noble demands and mandates | Improve | M5 | Demands are shown with their consequences, no surprise hammerings |
| Justice: crimes, investigation, punishment, jail | Improve | M5 | Witnesses and evidence are visible |
| Elevation to barony, duchy, monarch's arrival | Match | M5 | |
| Religion, temples, deities | Match | M5 | Original pantheons from worldgen |
| Taverns, performances, dance and poetry forms | Match | M5 | Art forms generated per civ |
| Guilds and guildhalls | Match | M5 | |
| Libraries and scholars | Improve | M6 | Books are a core system (see 04) |
| Diplomacy, liaisons, peace and war declarations | Improve | M5 + M7 | Wars end (see 03) |
| Trade agreements and export requests | Match | M5 | |
| Sending squads on world missions (raids, tribute, rescue, recovery) | Match | M7 | |
| Conquering sites, tribute | Match | M7 | |

## Military and threats

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Squads, uniforms, schedules, training, barracks | Improve | M7 | Loadouts and bulk equip (see 03) |
| Weapon racks, armor stands, ammo stockpiles | Match | M7 | |
| Civilian alerts and military alert levels | Improve | M7 | One-click "everyone inside", built on burrows |
| Ranged combat, ammunition, archery targets | Match | M7 | |
| Detailed material-based combat | Match | M7 | Collapsible log |
| Ambushes, thieves, snatchers, sieges | Improve | M7 | One army model, no stalled sieges (see 03) |
| Forgotten beasts and deep realm threats | Match | M7 | Original creature generation |
| Werebeasts, vampires, necromancers, undead | Replace | M9 | Curses and the Rot school (see 05): slower to spread, visible, curable in part |
| Traps: cage, stone-fall, weapon, upright spikes | Improve | M8 | Logic network can arm and disarm them |
| Siege engines (ballista, catapult) | Match | M7 | |
| War, hunting and pet animals | Match | M3 + M7 | |

## Animals

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Domestic animals, pastures, grazing, breeding | Match | M3 | |
| Milking, shearing, eggs | Match | M3 | |
| Taming and training wild animals | Match | M3 | |
| Cages, chains, zoos | Match | M3 | |
| Vermin and pets | Match | M3 | Cats and their ownership drama |

## Machines, fluids and environment

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Water and magma flow, pressure, depth | Improve | M2 (basic), M8 (pressure) | Sleep regions (see 07) |
| Pumps, screw pumps, water wheels, windmills, axles, gears | Improve | M8 | Machines do real work (09) |
| Levers, pressure plates, linkage | Improve | M8 | Sensors and simple logic (09) |
| Wells, cisterns, irrigation, muddying | Match | M2 + M8 | |
| Temperature, freezing, melting, fire, magma safety | Match | M2 (fire), M8 | Coarse temperature (see 07) |
| Obsidian casting, magma forges | Match | M8 | |
| Weather, rain, snow, ice | Match | M4 | |

## Modes and meta

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Fortress mode | Match | M0 to M10 | The main game |
| Abandon, retire, reclaim and unretire settlements | Match | Post-1.0 | Data model ready from M4 (sites persist in history) |
| Several settlements in one world | Match | Post-1.0 | |
| Adventure mode | Match | Post-1.0 | See 00 non-goals |
| Arena mode (sandbox testing) | Match | M10 | Debug sandbox in `tools`, later exposed |
| Raw-file modding | Improve | M2 onward | RON defs and mod folders (see 01) |
| Scripting (DFHack-style) | Match | Post-1.0 | Through `Command`s (see 01) |
| Save and load | Improve | M2 | Background autosave (see 01) |
| Tools players add on today (labor managers, stock screens, auto-labor, quick fixes) | Improve | M2 + M10 | Built in: work grid, stocks screen, standing orders, sensible default priorities (see 03, 06) |

## Ring Legends additions with no DF equivalent

- Books as a core knowledge system with drift and loss (04).
- Material-tier magic forging and The One (05).
- Machines and logic beyond pumps and drops (09).
- Rejection logs and "why" panels everywhere (03, 06).
- A storyteller that paces threats from real world state (03).
- Long-run world health checks (07).

## Keeping this list current

Any new system doc must update this table. A row only moves to "done" when its milestone's exit criteria pass.
