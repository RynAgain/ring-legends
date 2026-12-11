# Worldgen and history

The setting is not written. It is generated and simulated, and the player's settlement is one more actor in it. This is where the emergent narrative comes from.

## Pipeline

1. **Shape.** Heightmap (noise + tectonic plates), then erosion, rivers, lakes and seas.
2. **Climate.** Latitude temperature, prevailing winds, a rain shadow, then biomes.
3. **Deep layers.** Stone strata, mineral veins, caverns, magma, and **ley lines**: the world's magic network, feeding sites of power (see 05).
4. **Peoples.** Seed species (defined in defs, all original) with traits, values, languages and preferred biomes.
5. **History.** Run the simulation for a player-chosen length (100 to 1000+ years) at coarse resolution.
6. **Freeze.** Write the final state and the full event log, then let the player pick a site to settle.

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
