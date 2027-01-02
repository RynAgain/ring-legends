# Dwarf Fortress feature parity

> **Kept as a record.** Full parity was never reached and is no longer the goal. After M10 there was enough of a base to begin reshaping the game into its own vision. The text below is the plan M0 to M10 were built from. What comes next is in the [README](../../README.md#what-comes-next).

Goal: every major system a DF fortress-mode player relies on has a planned home in Ring Legends, either matched, improved or deliberately replaced. Nothing is quietly dropped.

This list comes from DF's publicly documented gameplay (genre mechanics only). We never copy DF code, data, names or text (see 00, IP rules).

## How parity is tracked

DF has around 20 years of features, so we do not try to list every one up front.

1. **Track systems, not features.** Most DF features fall out of a few general systems: materials and temperature (melting, burning, magma-safe, obsidian), bodies and tissues (wounds, butchery products, syndromes), and reactions plus defs (most items, plants, creatures and workshop recipes are data, not code). Build those generally and hundreds of features become content in `assets/defs/`. This table checks that each system exists.
2. **Sweep the DF wiki per milestone.** Before a milestone starts, read the matching wiki pages and add what is missing here. Record the sweep in the log at the bottom of this doc. Reading the wiki to learn mechanics is fine. Copying its text or DF data is not.
3. **Triage every finding:**
   - **Core**: players rely on it. It gets a row and a milestone in this table.
   - **Flavour**: nice but rare. It goes to [parity-backlog.md](parity-backlog.md), usually as data only.
   - **Skip on purpose**: broken or tedious in DF. It goes to the backlog's skip list with one line on why.
4. **Players fill the gaps.** After M2, "DF had X" requests go to the backlog. Because content is data-driven, modders can add many of them.

"Full parity" means every core DF system is covered and content can keep growing without engine changes.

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
| Underground cavern layers | Match | M4 | 3 layers with their own ecology: giant mushroom trees in groves (felled for plain wood), and after a breach wild dimcaps sprout on unsmoothed underground floor for the Gather zone |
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
| Remove stairs and ramps, remove constructions | Match | M1 (designation), M2 (constructions) | Stairs and ramps done in M1: they level back to floor. Deconstruct (Dig tray) takes down a built wall, floor, stair or ramp, or the furniture, workshop or mechanism on a floor: a piece set up from an item gives the item back, one built of parts gives the parts; natural rock cannot be deconstructed, only dug |
| Rectangle, paint and 3D box designations | Match | M1 | Done: start a drag, change level, release for a box. The HUD shows the box size. Paint mode (`T`) fills in every tile the stroke crosses |
| Designation priorities (1 to 7) | Improve | M1 | Done: a digit on every designated tile, a Set priority drag tool, and higher priority beats distance |
| Blueprint (planned, not yet active) designations | Match | M1 | Done: a Plan only toggle and an Activate plans drag tool. Plans draw as a border without the fill |
| Dig vein (auto-mine connected ore or gems), dig ore/gems only | Match | M1 | Done: Ore only and Follow vein selection modes. Only stairs follow a vein across levels |
| Hidden, unrevealed rock and revealing on dig | Match | M1 | Done: digging reveals the 26 tiles around it and floods into any cave it opens. Hover says "unexplored rock" and does not leak the material |
| Traffic designations (high, normal, low, restricted) | Match | M2 | Feeds pathing costs |
| Item designations: claim, forbid, dump, melt, hide | Match | M2 (claim, forbid, dump), M3 (melt) | |
| Dug stone and ore drop as items | Match | M2 | Auto-junk and stacking keep counts low (see 07). Started: dug stone and ore drop as bulk goods |
| Cave-ins and structural support, falling terrain, dust, using cave-ins as traps | Decided out | M2 | Cave-ins are left out on purpose; structural support is not built |
| Smoothing, engraving (engravings depict history) | Match | M3 + M4 | Engravings pull real history events |
| Constructions (walls, floors, ramps, stairs, fortifications) | Match | M2 | Templates and drag-build (see 06) |
| More constructions: reinforced walls, roads, grates, bars, windows, supports | Match | M2 (walls, roads, supports), M3 (rest) | Started: walls built from blocks |
| Construction build order | Improve | M2 | DF builds last-ordered first, which can leave tiles unreachable. We order by dependency, so a wall never seals its builder in |
| Constructions vs dug terrain (smoothable or not, by material form) | Match | M2 | |
| Doors, hatches, bridges (raising, drawbridge), floodgates, grates | Match | M2 (doors, hatches), M8 (bridges, floodgates) | |
| Furniture: beds, tables, chairs, cabinets, chests, statues, wells | Match | M2 | Wardrobes and chests are in and are the owner's storage (see 03). Furniture never blocks walking. Statues are in and show people, beasts and deeds from the records (see 03) |
| Placing furniture waits for a free item | Improve | M2 | The placement shows where its item is (being made, being hauled, no path) instead of silently waiting. Started: chairs and tables are set up from items, and hovering the site says whether its item is brought or still waiting |
| Moving furniture | Improve | M2 | One move command keeps the item. DF needs remove, store, then place again |
| Dining: a table and a chair per diner, thoughts for eating without them | Match | M2 | The needs planner (11) counts seats. Bedroom tables pull diners away from the hall, and the housing policy warns about it |
| More furniture: bookcases, displays, offering places, slabs, traction benches | Match | M3 (slabs, traction), M5 (offering), M6 (bookcase, display) | |
| Room value and quality | Match | M3 | Shown live while you build |
| Zones: meeting area, bedroom, dormitory, dining hall, office | Improve | M2 | Stamps place, furnish and zone rooms in bulk, and a housing policy assigns them (see 11). Citizens claim a free bed on first sleep, couples share, manual choices win |
| Zones: pen and pasture, pit and pond, garbage dump, water source, fishing, fruit gathering, sand and clay collection | Match | M2 (garbage, water, fruit), M3 (rest) | Started: the Gather order (Orders, drag an area) sends a farmer to pick ripe berries from wild bushes; tree fruit waits for ladders. |
| Zones: hospital, tomb, burial pit, barracks, archery range, dungeon, animal training | Match (hospital built) | M3 (hospital, tomb, training), M5 (dungeon), M7 (barracks, archery) | |
| Room value from furniture, floors and walls; overlapping rooms | Improve | M2 | Value shown live while you build |
| Burrows: assign citizens, limit workshop material sourcing to a burrow | Match | M2 | Also used for civilian alerts. In: painting, assigning, work and bed limits. Material sourcing limit built: a bench fetches input only from piles in its burrow |
| Forbid and dump designations | Match | M2 | Plus auto-junk (see 07) |
| Tree cutting, plant gathering | Match | M2 | Started: trees on open soil that spread from grown trees, felled for wood by woodcutters |

## Economy and production

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Workshops (carpentry, masonry, craft, jeweler, mechanic, kitchen, still, loom, clothier, tannery, butcher, farmer, fishery, ashery, kiln, glass, smelter, forge, siege) | Match | M2 (5 core), M3 (rest) | Same roles, our own names. Started: stonecutter, smelter, carpenter, forge, butcher, smokehouse, kitchen and brewery, one tile each, built like furniture, each with a list of recipes (Shift R) |
| Workshop profiles (who may work there, skill limits) and linked stockpiles | Improve | M2 | Set from the workshop's page (click the workshop). Built: skill range (min and max) and burrow input limit; benches cover 3 by 3 or 3 by 1 tiles. Started: who may work there, linked input and product stockpiles; keys are shortcuts |
| Food workshops: quern, millstone, screw press, nest box, hive | Match | M3 (millstone in M8) | |
| Kitchen permissions (which ingredients may be cooked or brewed) | Match | M2 | |
| Stone use rules (keep valuable stone out of construction) | Improve | M2 | Valuable stone is protected by default, overridable |
| Work orders and manager | Improve | M2 | Standing orders ("keep 20 meals") with conditions. No manager noble required to use them. Started: each workshop has a build queue (ordered lines of recipe and count, a line with no input is skipped for the next) and a list of keep lines ("keep N of the product", one per recipe; lines for one product add up), so one bench can keep several goods. A queued or keep order for a wood or stone recipe can name the kind (oak, granite); a batch takes it while some can be reached and any kind otherwise. Conditions are not built |
| Work details (only selected, everyone, nobody) and specialists | Improve | M2 | The priorities grid plus a "specialist" toggle. Started: per-citizen mining and hauling labors |
| Fortress standing orders (auto-collect, refuse handling, auto-forbid, cleaning, trap reset) | Match | M2 (trap reset in M8) | |
| Stockpiles, bins, barrels, wheelbarrows | Improve | M2 | Filters like RimWorld, containers count as one entity. Started: floor stockpile tiles, one material per tile; hauls top up part-filled stacks first and idle haulers merge them. Boxes and barrels on a tile make it hold 3 times as much (#221) |
| Stockpile categories (food, stone, wood, bars and blocks, cloth, leather, gems, furniture, finished goods, weapons, armor, ammo, corpses, refuse, coins, sheets, animals) and quality filters | Match | M2 | |
| Give and take links between stockpiles and workshops; container limits | Match | M2 | |
| Bulk storage: shelves, bulk bins, stone and wood yards, granaries, cellars, vaults, warehouses | Improve | M2 to M8 | DF stores one item per tile or per container. We store bulk goods as quantities and add RimWorld-style store priorities (see 03 Storage) |
| Stocks screen | Improve | M2 | Location, reservations and trend per good |
| Hauling | Improve | M2 | Batched; machines take fixed routes (09). Started: haulers reserve source units and stockpile room, carry 10 units per trip |
| Hauling kinds (stone, wood, food, refuse, burial, furniture, animals, trade goods) | Improve | M2 | Toggles inside the hauler role (11). Refuse and burial can be limited to safe areas |
| Workers fetch their own inputs; finished goods become haul jobs | Match | M2 | Workshops never clutter, since every output is queued for hauling. Started: crafters fetch input load by load, bulk products are loose goods and items are carried one at a time, both to stockpiles |
| Heavy loads and wheelbarrows | Improve | M2 | Heavy goods slow the carrier unless a barrow is used. A barrow is part of the load, never a tile that blocks storage |
| Stockpiles feeding each other in a loop | Improve | M2 | Store priorities move goods only to a higher priority, so loops cannot form. The soak checks it |
| Trade goods hauling crowding out other work | Improve | M5 | Trade hauling has its own cap |
| Minecarts and tracks | Match | M8 | Part of machines |
| Farming above and below ground, seeds, fertilizer, seasons | Match | M2 | Below-ground plots need soil or mud. Season and crop rules shown on the plot. Started: plots grow sunroot under the sky and dimcap under a roof; until there is mud, roofed stone farms too. Seeds are fetched to plant and come back three for one at harvest (one replants at once, two stay spare); sunroot is planted in spring and summer only, dimcap all year. No fertilizer yet. Issue 126: clicking a plot opens its page, whose Plants list shows auto (sunroot in the open, dimcap under a roof) and each crop that grows in that light, one line each, the current pick marked "> "; a second row sets the choice for the whole field (the plots joined side by side). A plot waits for seed of its pick and plants nothing else; a pick whose light is gone (roof dug away) falls back to auto; a crop already growing is left alone. Eight crops: surface sunroot (flour, meals, brew), goldgrain (flour, meals, brew), flax (cloth at a loom), hopvine (brew); cave dimcap, mirecap (meals, eaten raw), palemalt (brew) and silkcap (cloth at a loom). Surface crops stop in a frost. The new seeds come the way the first two do: bought on the embark Supplies screen (2 points each; 20 of sunroot and dimcap and 5 of each new seed by default) and three back from every harvest; saves from before version 66 are refused |
| Seed management (keep seeds, do not cook them) | Improve | M2 | Seeds are never cooked by default |
| Cooking, brewing, food and drink preferences | Match | M2 | Eating the same food again and again gets boring. Liked ingredients and better meals give good thoughts. Started: a kitchen cooks crops or meat into meals, which keep hunger off longer than raw food; a brewery brews crops into brew, drunk like drink. The kitchen and the brewery also take berries, apples and pears (wine, cider and perry are all plain brew), so a colony with no harvest yet can still cook and brew from the Gather zone. The kitchen takes base foods (sunroot, dimcap, mirecap, goldgrain, meat, milk, eggs, berries, apples, pears) in any mix and cooks four tiers of meal, all eaten for the same hunger: basic (2 foods, 2 meals), good (3 foods, mood +1 for two days), fine (4 foods of at least 2 groups, +2) and extravagant (6 foods of at least 3 groups, +4); the groups are root (sunroot), grain (goldgrain), mushroom (dimcap, mirecap), meat, dairy (milk), egg and fruit (berries, apples, pears), and a citizen holds only one meal thought at a time. A hungry citizen walks on to a better meal past a plainer one; the tavern serves its best first. The numbers are constants at the top of `craft.rs` and `mood.rs` (#136). A bench's panel says why it waits: no orders, no input, ingredient off, or no empty barrel (a carpenter makes them). No preferences or thoughts yet |
| Meal variety and ingredient count; drinks need barrels or pots | Match | M2 | Drink cooked into a meal no longer quenches thirst |
| Fishing, hunting, trapping vermin | Match | M3 | Started: hunters shoot wild animals from range, carcasses go to the butcher and meat to the smokehouse; raw meat rots; butchers, rotted carcasses and great beasts give bones for arrows, bolts, carvings and light armour |
| Butchery, tanning, rendering fat, soap | Match | M3 | |
| Mining ores, gems, smelting, alloys, metallurgy | Match | M2 (ores), M3 (alloys) | |
| Glass, ceramics, ash, lye, potash | Match | M3 | |
| Weaving, clothing, dyes | Match | M3 | Clothing wear |
| Beekeeping, honey, wax | Match | M3 | |
| Papermaking, parchment, bookbinding | Match | M6 | Writing materials for books (see 04) |
| Musical instruments and toys | Match | M5 | Instrument types generated per civ, used in performances |
| Item quality levels and decorations | Match | M2 | Started: finished goods are items with five quality levels, rolled on one table until skills exist |
| Masterworks and makers' fame | Match | M4 | Needs the history log, so it lands with worldgen |
| Trade caravans, trade depot, prices, broker | Improve | M5 | Prices shown up front, no hidden appraisal skill gate |
| Gem cutting, jewellery, gems set into goods | Match | M5 | Started: a jeweler's workshop cuts rough gems in three grades by the cutter's skill, makes plain rings, amulets and crowns that people wear, and sets gems in finished things. Single items are not traded yet |
| Coins and minting | Improve | M5 | Goods worth twice their bar, not money: trade stays barter by value. Each pile says who struck it and when |
| Wealth and its effect on attackers and migrants | Match | M5 | Visible "attention" meter |

## People

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Hunger, thirst and sleepiness that rise in stages | Improve | M2 | Each stage is data: seek relief when idle, then a warning, then bad thoughts, then dropping work, then harm. The citizen panel shows the stage and the time to the next one |
| Starving and dying of thirst | Match | M2 | The stocks screen warns "food runs out in N days" before it happens. A citizen walled off from food or drink that stands elsewhere, once urgently hungry or thirsty, gets a dig queued from them to the nearest reachable stock, and the Machines part (level 1 and up) advises that they are cut off |
| Sleeping without a bed | Match | M2 | Rough ground gives a bad thought. "No free bed" shows in the rejection log, and the needs planner counts beds (11). A sleepy citizen with a reachable bed goes to it (own bedroom first, then a free dormitory bed); when every reachable bed is taken they wait for one and sleep on the floor only once sleepiness is critical, or at once when no bed can be reached |
| Tiredness slows work and lowers quality | Match | M2 | Shown on the citizen |
| Water-only colonies, and species that depend on drink | Match | M2 | Water keeps a colony alive but slows it. Dependence is a species flag |
| Putting off eating or sleeping to finish a task | Match | M3 | Longer for dutiful personalities, never when it risks death |
| Noise near bedrooms spoiling sleep | Match | M3 | A noise layer on the room-value overlay |
| Attributes, ~100 skills (no skill rust) | Match | M3 | |
| Personality facets, values, preferences | Match | M3 | |
| Thoughts, memories, emotions, stress | Improve | M3 | Every mood modifier shows its source (see 06) |
| Breakdowns: tantrums, depression, berserk, oblivious | Match | M3 | Warning signs are visible earlier |
| Needs (alcohol, prayer, socializing, crafts, learning...) | Match | M3 | Knowledge need ties to books (04). Citizens leave work to meet a need: low ones only when idle, urgent ones interrupt |
| Focus: met and unmet needs change work speed and quality | Improve | M3 | Separate from mood, with a per-need breakdown on the citizen |
| Relationships, marriage, children, aging, death | Match | M3 | |
| Migrants and petitions | Improve | M4 + M5 | Migrants are real figures with pasts |
| Visitors (performers, scholars, mercenaries, monster hunters) | Match | M5 | |
| Strange moods and artifacts | Replace | M9 | Inspiration with material-tier rules (see 05) |
| Ghosts, burial, coffins, memorial slabs | Match (burial, coffins, mourning and burial pits for strangers built) | M3 | |
| Clothing and nudity thoughts | Match | M3 | |
| Cave adaptation, sunlight and outdoors thoughts | Match | M3 | |
| Children, play and childhood memories | Match | M3 | |

## Health

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Body parts, tissues, layered wounds, pain, bleeding | Match | M3 | Readable paper-doll. A bleeding cut worsens a point at most once a day and clots about two times in three; lying in a hospital bed stops it, and a doctor's binding speeds mending. Sick citizens (the rot, corruption 30 or more) use the same hospital beds and doctors, and a treatment eases corruption, more with medicine from the kitchen |
| Hospitals, diagnosis, surgery, setting bones, sutures, crutches, traction | Started | M3 | Nothing is treated before diagnosis, so a missing diagnoser raises an alert. Treatments have dependencies (casts need water and a bucket) |
| Hospital supplies (thread, cloth, splints, crutches, plaster, soap) | Improve | M3 | A supply panel with minimum targets kept by standing orders |
| Rescuing the wounded to a hospital or the nearest free bed | Match (built) | M3 | Hospital beds are for patients only |
| Infections, syndromes, poisons, diseases | Match | M3 | Cleaning wounds needs clean water and soap. Delay raises the risk |
| Contaminants, blood, vomit, miasma, cleaning | Match | M3 | Sparse layers (see 01). Built: blood on the floor, with trails, drying, rain and a Clean order (see 03) |
| Disabilities and crutches | Match | M3 | DF has crutches but no prosthetic limbs. Prosthetics are a Ring Legends addition (see below and 03) |

## Society

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Positions and nobles (leader, manager, bookkeeper, broker, sheriff, ...) | Match | M5 | |
| Noble demands and mandates | Improve | M5 | Demands are shown with their consequences, no surprise hammerings. Where a jeweler's workshop stands, a noble may also ask for 1 to 4 new plain rings or amulets by rank, and the ruler for a crown while there is none, then for rings or amulets (#218) |
| Justice: crimes, investigation, punishment, jail | Improve | M5 | Witnesses and evidence are visible |
| Elevation to village, town, city and capital | Match | M5 | Wealth, citizens and working places for each step. The monarch's arrival as a person is not built |
| Religion, temples, deities | Match | M5 | Original pantheons from worldgen |
| Taverns, performances, dance and poetry forms | Match | M5 | Art forms generated per civ |
| Guilds and guildhalls | Match | M5 | One guild per skilled labor except hauling, which is unskilled work every child does and never forms one; an old save's hauler guild is dropped quietly on load. A Guildhall zone belongs to one guild, picked on the zone's page (the guilds that exist, or none); only a hall given to a guild, of at least its tiles, meets that guild's demand and gives its `guild_bonus`, judged at the daily check. A guild falling apart leaves its halls unassigned and deleting a hall loses it. Old saves (before version 66) are refused like any layout change, so there is no hall-to-guild migration. Guests leaving the tavern may leave a guild book: about one stay in three whose guest's best labor is that of a guild with a standing hall leaves a scroll "On <labor>" on the hall. A reader's first book of that labor lifts it by 1 to 3 levels (seeded), never past the guest's level nor level 12; later books of the labor are only the usual reading mood. Halls count as places to read. Saves before version 69 are refused. |
| Libraries and scholars | Improve | M6 | Books are a core system (see 04) |
| Diplomacy, liaisons, peace and war declarations | Improve | M5 + M7 | Wars end (see 03) |
| Trade agreements and export requests | Match | M5 | |
| Sending squads on world missions (raids, tribute, rescue, recovery) | Match | M7 | |
| Conquering sites, tribute | Match | M7 | |

## Military and threats

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Squads, uniforms, schedules, training, barracks | Improve | M7 | Loadouts and bulk equip, a weapon chosen for the foe (see 03) |
| Weapon racks, armor stands, ammo stockpiles | Match | M7 | |
| Civilian alerts and military alert levels | Improve | M7 | One-click "everyone inside", built on burrows |
| Ranged combat, ammunition, archery targets | Match | M7 | |
| Detailed material-based combat | Match | M7 | The weapon decides the wound, and the material struck decides what it does (see 03). Collapsible log |
| Ambushes, thieves, snatchers, sieges | Improve | M7 | One army model, no stalled sieges (see 03) |
| Forgotten beasts and deep realm threats | Match | M7 | Original creature generation; a great monster's material (flesh, scale, feather or bone for living beasts; iron, mist, fire and so on for demons and some forgotten beasts) and anatomy derive from the world seed and the beast, never stored, and the material sets its cover, hit points, what blows hurt it and its special attack |
| Great monster arrival announcement | Improve | M7 | When a megabeast, forgotten beast or demon comes, its page opens and the game pauses whatever the pause settings say; the page stays until closed. Prose is assembled from many parts picked by the beast's seed (voice, opening, order of sections, phrasing), so no two beasts read alike and the text is never the same script; it names the beast, its kind, material, anatomy, size, strength, hide, attacks, a threat line (with what its stuff does to it) and its history. The same page opens by clicking the beast on the map and shows in the beast's legends page (`beastlore.rs`) |
| Werebeasts, vampires, necromancers, undead | Replace | M9 | Curses and the Rot school (see 05): slower to spread, visible, curable in part |
| Traps: cage, stone-fall, weapon, upright spikes | Improve | M8 | Logic network can arm and disarm them |
| Siege engines (ballista, catapult) | Match | M7 | |
| War, hunting and pet animals | Match | M3 + M7 | Started: tamers tame marked wild animals, which hunters then spare unless they are marked for slaughter |

## Animals

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Wild animals roaming, resting and fleeing | Match | M3 | Started: three surface species wander, rest and run from citizens on cheap time-sliced behaviour (07). A giant that attacks (aggressive, or one that was hurt) is met like a monster: citizens in sight stand and strike it when enough able friends are near (half its size plus one, so 2 for a dire wolf and 3 for a cave bear) or the alert is at Fight, and run otherwise; each blow that hurts is one wound, and it dies at its health, as from a hunter's shots. Hunters already after it keep to their hunt |
| Domestic animals, pastures, grazing, breeding | Match | M3 | Started: tame animals graze within 8 tiles of where they were tamed and a tame pair has young up to a herd of 10; wild herds wander in at the map edge |
| Milking, shearing, eggs | Match | M3 | |
| Taming and training wild animals | Match | M3 | |
| Cages, chains, zoos | Match | M3 | |
| Vermin and pets | Match | M3 | Cats and their ownership drama |

## Machines, fluids and environment

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Water and magma flow, pressure, depth | Improve | M2 (basic), M8 (pressure) | Sleep regions (see 07). Water and magma flow in, depth 1 to 7, active tiles only; pipes lift water to the source level with no loss (M8, see 09) |
| Water states: evaporation, freezing and thawing, stagnant, salt, muddy, contaminated | Match | M2 (evaporation, freezing), M3 (rest) | |
| Pumps, screw pumps, water wheels, windmills, axles, gears | Improve | M8 | Machines do real work (09) |
| Levers, pressure plates, linkage | Improve | M8 | Sensors and simple logic (09) |
| Wells, cisterns, irrigation, muddying | Match | M2 + M8 | |
| Temperature, freezing, melting, fire, magma safety | Match | M2 (fire), M8 | Coarse temperature (see 07) |
| Fire spread over grass, wood and items; burning items | Match | M2 | Basic fire in: trees, furniture and wood piles burn and spread, water puts it out, creatures are hurt. Grass, crops and loose items do not burn yet; no natural ignition |
| Obsidian casting, magma forges | Match | M8 | Both built (see 03 and 09) |
| Weather, rain, snow, ice | Match | M4 | |

## Modes and meta

| DF feature | Status | Milestone | Notes |
|---|---|---|---|
| Fortress mode | Match | M0 to M10 | The main game |
| Abandon, retire, reclaim and unretire settlements | Match | Post-1.0 | Data model ready from M4 (sites persist in history) |
| Several settlements in one world | Match | Post-1.0 | |
| Adventure mode | Match | Post-1.0 | See 00 non-goals |
| Arena mode (sandbox testing) | Match | M10 | Built: title button opens a sandbox colony (magic items for rings, amulets and a book; no save folder, so it never autosaves), plus the `arena` bin in `tools` |
| Raw-file modding | Improve | M2 onward | RON defs and mod folders (see 01) |
| Scripting (DFHack-style) | Match | Post-1.0 | Through `Command`s (see 01) |
| Save and load | Improve | M2 | Background autosave (see 01) |
| Tools players add on today (labor managers, stock screens, auto-labor, quick fixes) | Improve | M2 + M10 | Built in: work grid, stocks screen, standing orders, sensible default priorities (see 03, 06) |

## Ring Legends additions with no DF equivalent

- Books as a core knowledge system with drift and loss (04).
- Prosthetic limbs, from wooden pegs to masterwork metal hands and rare magic limbs (03, 05).
- Material-tier magic forging and the First Star (05).
- Machines and logic beyond pumps and drops (09).
- Rejection logs and "why" panels everywhere (03, 06).
- A storyteller that paces threats from real world state (03).
- Long-run world health checks (07).
- Stamps: saved multi-layer plans placed, repeated and captured in one order (11).
- Stools and ladders: wooden steps a worker carries to reach one or two levels up, so tall builds need no scaffolding (03).

## Keeping this list current

Any new system doc must update this table. A row only moves to "done" when its milestone's exit criteria pass.

## Sweep log

| Date | Milestones | Wiki pages read | Result |
|---|---|---|---|
| 2026-12-11 | M2 | Hauling, Furniture, Bedroom, Need, Food, Drink, Sleep, Bin, Wheelbarrow, Dining room, Item, Hospital | 18 rows added, 7 expanded. 4 flavour and 5 skip items to the backlog. Found that M2 promised hunger, thirst and sleep with no parity rows |
| 2026-12-11 | M1, M2 | Designations menu, Building, Construction, Stockpile, Zone, Labor, Manager, Workshop, Farming, Cooking, Brewing, Burrow, Cave-in, Fire, Water, Crutch | 26 rows added, 6 expanded. 8 flavour and 6 skip items to the backlog. Found that DF has no prosthetics |
