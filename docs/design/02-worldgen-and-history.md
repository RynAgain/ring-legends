# Worldgen and history

The setting is not written. It is generated and simulated, and the player's settlement is one more actor in it. This is where the emergent narrative comes from.

## Pipeline

1. **Shape.** Heightmap (noise + tectonic plates), then erosion, rivers, lakes and seas.
2. **Climate.** Latitude temperature, prevailing winds, a rain shadow, then biomes.
3. **Deep layers.** Stone strata, mineral veins, caverns, magma, and **ley lines**: the world's magic network, feeding sites of power (see 05).
4. **Peoples.** Seed civilizations from the peoples whose home biomes exist (see 12), with traits, values, languages and preferred biomes.
5. **History.** Run the simulation for a player-chosen length (100 to 1000+ years) at coarse resolution.
6. **Freeze.** Write the final state and the full event log, then let the player pick a site to settle.

## The world map

Status: built as `sim::Atlas` (steps 1 and 2 of the pipeline, without strata or ley lines). Every region has a height (0 to 1000, sea at 400), the water level over it, a temperature, rain, a biome and where it drains. Height is layered value noise, warped and pulled down towards the map edge into a continent, with ridged noise raising mountain chains, then shifted so 55% of each world starts under the sea; the outer ring is always sea. Water floods in from the edge lowest first, and each region drains into the one the flood reached it from, so basins fill into lakes and every river reaches the sea. Regions that enough rain drains through carry a river. Wind carries wet air west to east, picking it up over the sea and losing it over land, most where the land climbs, so the lee of a range is dry. Temperature falls from the middle row to the top and bottom edges and with height. Biomes: ocean, lake, meadow, forest, wetland, steppe, desert, tundra, hills and mountains. Only `+ - * /` and square roots are used on floats, so a seed makes the same world on every machine. Release timings on an M4: 2 ms for 65 by 65, 7 ms for 129 by 129, 19 ms for 257 by 257, so the preview is redrawn on every change. Each world gets a name from its seed, made of syllables of our own (Sevu, Brindmaethae), and is saved with it. Towns of Men are placed after the map (see 14): one for every 300 land regions, 3 to 24, best sites first (meadow 4, forest or steppe 1, wetland, desert or tundra 0, plus 3 on a river and 2 on a coast; never on water, hills or mountains), no two within 4 regions. A 65 by 65 world has about 6, 129 and 257 have 23 to 24. Each town gets 10 genesis people, so 65 by 65 worlds keep about 1,000 people, 300 alive, and the biggest about 4,700, 1,400 alive; worldgen with history takes 7 ms, 24 ms and 40 ms. The world save is version 3. Worlds differ more: each seed picks its own mountain style (how far apart the chains lie, how high they rise, how much the finer spurs count), chains rise only in patches and the plain land is capped so the tops come from the chains, which gives 2 to 13 separate ranges a world on a 129 world instead of mostly one big one (on a 129 world the largest range holds about 68% of all mountain, down from 79%, and the most seen is 13 ranges, up from 9). Each seed also leans wet or dry (up to 12 points of rain either way) and warm or cold (up to 4 degrees), so desert, forest and tundra shares swing from world to world. Ore is plentiful on every site (copper, tin and iron together never under about 1,000 tiles on a 4 by 4 chunk site, where the poorest used to hold about 230); what changes from place to place is the kind: copper, tin and iron each swell and fade over provinces of about a dozen regions with their total kept level, while silver and gold stay rare everywhere. The site panel names the metal a site holds most of ("Ore: rich, mostly iron"). The First Elven King is always an elven man: when the seat has none left (pairing moves people between towns) the oldest elven man living anywhere moves to the seat and is crowned; 300 seeds, 0 failures (8 before). A tool, `worldstats` (crates/tools), prints range counts, biome shares, rivers and ore per kind over any number of seeds. The world map is version 9 and the save version 15.

Worlds are kept apart: Create world writes the map into its own folder, named after the world (`~/.ring-legends/worlds/<name>/world.rlworld`), and every colony founded there saves beside it as `<colony> auto.rlsave` and `<colony> quick.rlsave`. A world can hold many colonies. Saves from before world folders show as Older saves.

Create world then opens the site picker, in two levels. Level one is the whole world map: towns are squares and warrens round dots, each in the colour of its realm; every region is tinted by the realm whose nearest town (in travel days) is closest, with a stronger edge on the border; a legend lists the realms; and roads are drawn. Pointing at a mark names it and its realm; pointing at bare land names the realm. Roads are display only (the sim has none yet): each town gets the quickest way to its realm's seat, and the seats of realms whose lands touch get the quickest way to each other, all with the same travel-day costs as `WorldMap::route`; no road crosses water. Towers do not exist yet; when they do they join the landmarks. A click on the world map picks that region (a click near a town picks the town) and opens level two, a zoomed view of 25 by 25 regions around it with names beside the marks, where a click picks the exact site. Back (or Esc) in level two returns to the whole map; in level one it leaves. A marker starts on the land nearest the middle; arrow keys move it (Shift moves 8 regions, the zoomed view follows). The panel says what the site offers: biome, temperature and rain, metres above the sea, tree cover (from the biome's cover times its rain), ore (vein noise plus height, so mountains run richer) and the nearest water within 2 regions (a river through the site, a lake, the coast, a river nearby, or none). Water regions cannot be settled. Settle here opens the founding screen (see 13): the colony's name, a realm to draw founders from, how many, and a points budget for supplies; Found the colony founds it in the world's folder and autosaves at once.

The ground comes from the site (`sim::Ground`, from `Atlas::ground`), and the same site always gives the same ground. Each biome sets how many levels the land rises (wetland 1, steppe and tundra 2, meadow and desert 3, forest 4, hills 7, mountains 12), how deep the soil is (1 to 4 levels over stone), and which animals live there and how many. Heights are smooth noise, then lowered until no column stands more than one level above the four beside it, so every slope is a walkable ramp and all the ground can be reached. Mountain tops above half their rise are bare stone. Under the soil the stone lies in six bands that rise and fall a little: two sedimentary (sandstone, limestone or shale) at the top, two metamorphic (slate and quartzite) in the middle and two igneous (granite and basalt) at the bottom, in an order set by the site. Veins wind through it, as many as the site's ore reading allows (a fifth to three times the flat map's share), each kind at its own depth: copper and tin ore near the top, iron in the middle, silver and gold in the deep middle, amethyst and garnet in the middle and sapphire, ruby and diamond near the bottom. Clumps of fine stone sit in each band: alabaster with the sedimentary stone, marble with the metamorphic and obsidian with the igneous. In the bottom 3 levels run a few short pockets of mythril thread, the most precious metal, at least one on every site. Dug, layer stone gives plain stone and the ores give ore, so recipes stay as they were, while fine stone, metals and gems keep their own material; a dug-out vein leaves a plain stone floor. Water follows the site: a river site gets a winding river 3 tiles wide across it, a lake or coast site the low ground along one edge. Water fills the ground level of its columns over the soil and nothing walks or digs it. Where water cuts some ground off, the shortest path across is left dry as a ford, so all the dry ground stays one piece. Ramps only lead up to dry ground. Trees grow on soil floors as often as the site's tree cover says. The embark camps on the flat patch nearest the middle, clear of trees, and the top line counts depth from the most common ground level. Making the ground takes 3 ms for 4 by 4 chunks and 24 ms for 16 by 16 on an M4. Animals now climb ramps, so herds roam the hills; stairs stay theirs to avoid. Still to come: flowing water, plants by biome, caverns and magma.

## Sizes

Two sizes are chosen apart: the world map on the new world screen, the play area on the site picker.

| Size | What it is | Choices | Cost |
|---|---|---|---|
| World map | The whole generated world, one cell per region | 65, 129 (default) or 257 regions square | Worldgen and history time only; the background world in play is coarse and budgeted (see 07) |
| Play area | The embark, the part of the world simulated tile by tile | Width and length in 16 tile chunks (3 to 16, default 4 by 4) and depth in levels | Every tick, so it is what a slow machine feels |

The play area picker shows presets (small 3 by 3, medium 4 by 4, large 6 by 6, huge 10 by 10), and - and + step one chunk at a time from 3 to 16 for a custom size. Under the size it shows the busy tick it expects with 250 citizens, read off the soak's p99 at 4, 6, 10 and 16 chunks (see 07) and scaled by tile count between them. Areas over the 4 ms budget are allowed with a warning, not refused, so a fast machine can go bigger.

## The history simulation

Coarse-grained (one step = one season), with agents at three levels:

| Level | Agents | Decisions |
|---|---|---|
| Civilization | Realms, tribes, cults | Expand, ally, declare war, trade, schism |
| Site | Cities, holds, towers, ruins | Grow, build, fall, get abandoned, get reclaimed |
| Figure | Rulers, heroes, scholars, smiths, monsters | Seek goals: power, revenge, knowledge, a lost artifact |

Figures have **goals and grudges**. Goals create events, events create new grudges and goals. That feedback loop is the narrative engine. Example chain:

> A smith forges a blade from a fallen star. A warlord takes it by force. The smith's apprentice writes an account of the theft. Two centuries later that account sits in a ruined library near your settlement. One of your scholars reads it, and the blade's location appears on your map.

## Events

Every event is a record with typed references (figures, sites, artifacts, books, civs). There is no free text. Prose is rendered on demand from templates and name grammars, so it is cheap to store, searchable and readable in-game in any "voice" (a chronicle, a song, a rumour).

Event kinds for v1: birth, death, battle, siege, founding, ruin, artifact created/stolen/lost/found, book written/copied/destroyed, marriage, betrayal, discovery, curse, migration, named master wizard (see 05).

## How history reaches the player

- **Legends view in-game.** Timeline, map overlay, figure pages and family trees. No external tool needed.
- **Arrivals carry history.** Migrants, traders and raiders are real figures with pasts and grudges.
- **Places carry history.** Ruins contain the items, books and bodies their history says they should.
- **Knowledge is gated.** The player only sees what their people know. Books, rumours and explorers reveal more (see 04). This turns history into something to discover, not a wiki.

## Play continues history

After embark, the same event log keeps recording. The rest of the world keeps running at coarse resolution in the background (budgeted, see 07). Your settlement's deeds become legends that other civs react to.

## Naming

Each species has a phoneme set and a grammar. Names are compounds of meaningful roots ("Ash-Gate", "the Third Drowning"), so the translated meaning is also a hook for story.
