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

Status: built as `sim::Atlas` (steps 1 and 2 of the pipeline, without strata or ley lines). Every region has a height (0 to 1000, sea at 400), the water level over it, a temperature, rain, a biome and where it drains. Height is layered value noise, warped and pulled down towards the map edge into a continent, with ridged noise raising mountain chains, then shifted so 55% of each world starts under the sea; the outer ring is always sea. Water floods in from the edge lowest first, and each region drains into the one the flood reached it from, so basins fill into lakes and every river reaches the sea. Regions that enough rain drains through carry a river. Wind carries wet air west to east, picking it up over the sea and losing it over land, most where the land climbs, so the lee of a range is dry. Temperature falls from the middle row to the top and bottom edges and with height. Biomes: ocean, lake, meadow, forest, wetland, steppe, desert, tundra, hills and mountains. Only `+ - * /` and square roots are used on floats, so a seed makes the same world on every machine. Release timings on an M4: 2 ms for 65 by 65, 7 ms for 129 by 129, 19 ms for 257 by 257, so the preview is redrawn on every change. The play area is not yet taken from the map: Start colony still builds the flat test map at the chosen size. The play area offers the four presets so far; the custom size and the cost estimate come with site picking.

## Sizes

Two sizes are chosen apart, both on the new world screen:

| Size | What it is | Choices | Cost |
|---|---|---|---|
| World map | The whole generated world, one cell per region | 65, 129 (default) or 257 regions square | Worldgen and history time only; the background world in play is coarse and budgeted (see 07) |
| Play area | The embark, the part of the world simulated tile by tile | Width and length in 16 tile chunks (3 to 16, default 4 by 4) and depth in levels | Every tick, so it is what a slow machine feels |

The play area picker shows presets (small 3 by 3, medium 4 by 4, large 6 by 6, huge 10 by 10) and a custom size up to 16 by 16 chunks, with an estimate of tick cost from the soak's measured cost per tile. Sizes past the tested limit are allowed with a warning, not refused, so a fast machine can go bigger.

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

Event kinds for v1: birth, death, battle, siege, founding, ruin, artifact created/stolen/lost/found, book written/copied/destroyed, marriage, betrayal, discovery, curse, migration, cast away (a Keeper of The One sending attackers elsewhere, see 05).

## How history reaches the player

- **Legends view in-game.** Timeline, map overlay, figure pages and family trees. No external tool needed.
- **Arrivals carry history.** Migrants, traders and raiders are real figures with pasts and grudges.
- **Places carry history.** Ruins contain the items, books and bodies their history says they should.
- **Knowledge is gated.** The player only sees what their people know. Books, rumours and explorers reveal more (see 04). This turns history into something to discover, not a wiki.

## Play continues history

After embark, the same event log keeps recording. The rest of the world keeps running at coarse resolution in the background (budgeted, see 07). Your settlement's deeds become legends that other civs react to.

## Naming

Each species has a phoneme set and a grammar. Names are compounds of meaningful roots ("Ash-Gate", "the Third Drowning"), so the translated meaning is also a hook for story.
