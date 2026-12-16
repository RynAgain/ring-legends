# The living world

Status: steps 1 to 3, 4a, 4b, 5, 6 and 8 are built. Steps 1 to 3: the daily step, ages and old age (13 step 3); couples, pregnancy, births, babies and children (13 step 4); and towns of Men with homes for their people, the date and a world panel. Step 3 places towns as in 02 (`sim::place_towns`), each with 10 genesis people. Every person has a home (`Person.home`: a town or the colony). People pair with someone of their own town, one search in five looks further and the one who pairs away moves to their partner's town, children are born at their mother's home, and births slow as a town nears 100 living (`TOWN_ROOM`). A citizen's home is the colony. A colony keeps a `WorldMap`: the days to cross each region (meadow, steppe, desert 1; forest, wetland, tundra 2; hills 3; mountains 4; a river one more; water cannot be crossed), the towns, its own site and the days to each town, the quickest way stepping to any of the eight neighbours (`travel_days`). The top line shows the day of the season, and the world panel (`F4`) lists the towns nearest first with days, compass direction and how many live there. Towns act through parties: since 4b friendly towns send families of migrants who walk to the colony (see 15). Save version 4. Soak: 250 citizens, 20,000 ticks, p99 0.52 to 0.89 ms; with `--births true` over 60,000 ticks, 7 to 8 couples and 15 births a seed, p99 1.27 to 1.32 ms, and the same hash with saves and reloads every 7,000 ticks. Steps 4a (factions) and 4b (parties and migrants): see 15. Step 5: a thirsty citizen with open water in reach (a river or lake tile; they stand on a tile beside it, on the same level or one level up the bank) or a well walks to the nearest such spot or drink pile, whichever is nearer in steps, and drinks, which meets thirst in full and uses no goods. A well is a piece (4 of stone, ore or block) that may only go on plain floor with open water within 8 tiles across and 6 levels down (`WELL_REACH`, `WELL_DEPTH`: the water is taken to run that far under the ground); citizens drink on it or beside it. Regions with water are worked out once and kept until reach or furniture changes, so each citizen still does one search. The top line reads "Drink 12 and water" when anyone can reach water, the stock panel has a Water row, and the low-drink alert is not raised then. Step 6 (skills): each citizen has a skill per labor, level 0 to 20, learned by working and kept with the citizen; higher levels shorten work, crafting skill lifts item quality, elders work slower, and founders and settlers start with skills from their age (see 03 and 13). Migrant waves: more wealth growth draws more migrants and larger waves, and a raid on the colony stops migrants setting out and makes arriving ones pass by to another town of their faction (see 15). Save version 11, world version 6 (the register keeps the world seed; every person has a folk and an allegiance). Defectors and mixed settlements are built, described below. Step 8 (raids): each season, with no raid already out, a settlement whose faction stands at -20 or worse with the colony and that can reach it may send a band (`World::raid_sources` is the one place that picks sources, so step 7's warrens plug in by being hostile settlements). Odds are 0.2, times 1 plus the colony's wealth over 3000 (at most 4 more), times how deep the hostility is (1 to 3 times the threshold), over 1 plus the days away over 30. A settlement needs 4 adults; the band is one adult in 4, from 2 to 12, picked from the register by a seeded roll, and a settlement rests a season after a raid, a year if half its band fell. The band walks as a `Purpose::Raid` party; at 2 days out the colony is told (`RaidSeen`), and `under_raid` is true from then until the band is gone. At the end of the road it comes onto the map as raiders at the edge facing home. Each citizen and raider has 10 health; citizens carry wounds that mend a day each and slow them at half health. Every 8 ticks anyone next to an enemy strikes it at 6 in 10 for 1 to 3 if a raider and 1 to 2 if a citizen; a healthy adult citizen fights when friends at least match the foes close by, everyone else runs for a spot away from raiders. Raiders go for the nearest loose goods or item, then the nearest citizen, pick up 20 units of goods or one item each and head for the edge they came by; they also leave when hurt to 4, when outnumbered 2 to 1, when half the band has fallen (the band routs), or after 4 days. The dead are written in the register (`Death::Slain`, `Gone::Died`); the ones who walk off become a party again and walk home, fewer than set out, with the value of their loot, which is added to `World::plunder` for that settlement. The soak has `--raids true`: every faction is hostile, any stalled party or band fails the run, and raids, raiders slain and loot are counted. The rest is not built yet.

Everyone who walks onto the play area comes from somewhere on the world map, and it takes them time to get there. Migrants leave a town of Men and walk to the colony. A goblin raid is a band of named goblins from a real warren, which marches region by region, arrives at the edge facing its home, and walks back afterwards carrying what it took and fewer people than it set out with. Nothing appears from nowhere. This is the background world sim promised in 02 and 07, built small first and grown with each milestone.

## Settlements

A settlement is a place on the world map where a people lives.

| Field | Meaning |
|---|---|
| Id, name | Name from the people's syllables |
| People | Men first, goblins next, the other folk once they have attributes (see 12) |
| Region | Where on the world map it stands |
| Kind | Town of Men, goblin warren; more kinds later (fortress, forest hall, camp) |
| Residents | Register ids of the living who call it home |
| Stores | Coarse wealth and food, in whole units, for raids and trade to draw on |
| Knows of | Colonies it has heard of, with the year it heard and how |
| Grudges | Settlements and colonies it holds something against |

Each person in the register gets a **home**: a settlement, a colony, or on the road with a party. The genesis set is spread across the first settlements, and children are born at their mother's home, so families are rooted in places.

Placement follows 12's homes. Towns of Men go on meadows, river valleys and coasts, one every so many land regions and never two within 4 regions of each other. Goblin warrens go under hills and mountains, since goblins dislike the sun and the world map has no caverns yet. A world starts with a few of each, and the lineage pass may found new ones when a settlement outgrows its land.

## One world clock

The world steps once a **day**. A day is 250 colony ticks, so there are 20 days in a season and 80 in a year. That is about 25 seconds at normal speed, and a whole year is about 33 minutes. History uses the same daily steps in a faster loop. Each step looks at every settlement and every party on the move. Dozens of settlements and a handful of parties cost microseconds, well inside the 07 budget. A colony's save holds its copy of the world (settlements, parties, register), as it does the register now.

## Parties and travel

A party is a group of people on the move with a purpose: migrants, a raid, later traders, envoys, messengers and squads sent out by the player.

- **Route.** When it sets out, the party plans a path over the world map grid. Each region costs days by biome: meadow, steppe and desert 1; forest, wetland and tundra 2; hills 3; mountains 4. Rivers add a day unless a ford is known. Open water cannot be crossed until there are boats. The route is fixed when it sets out and replanned only if a region on it stops being passable.
- **Pace.** A party moves at the pace of its slowest member. Goblins are quick, and a band carrying loot is slow.
- **Visible.** The world map panel shows the parties the colony knows of, with where they are, where they are going and how many days away they are.
- **Arrival.** A party arriving at the colony's region comes onto the play area at the edge facing the region it came from, the same edge-entry code reclaim settlers use now. Each member becomes a creature on the map: a citizen for migrants, a hostile for raiders.
- **Leaving.** Members who walk off the map edge, or are told to leave, become a party again and walk home. Raiders take their loot with them, and it goes into their warren's stores when they arrive.
- **Timeouts.** Each party state has a time limit and a fallback (03's army rules): marching, waiting, attacking, looting, retreating, going home. A party cannot stall. The soak fails any party that spends a whole day in a state with no change.

## Word spreads

A settlement only acts on what it knows about.

- A colony becomes known to a settlement when someone carries word there: migrants who left it, a raid that came home, a trader, a traveller passing within 3 regions.
- Word fades: a settlement that hears nothing more for 5 years forgets.
- The player hears of parties the same way. Settlers bring news from their home town, a hunter on the map edge sees a band coming, and later scouts and watchtowers see further. A raid nobody saw coming arrives as a surprise. That is how it should work, not a bug.

## Raids

A goblin warren that knows of a colony decides once a season whether to raid it.

- **Will.** It raids more when its stores are low, when it holds a grudge, when the colony looks rich (by what word says, not what is true), and when it has enough fighters. It raids less the further away the colony is, and after a raid that went badly.
- **Size.** A raid takes adults of fighting age, up to a share of the warren's adults, so a small warren sends a small band, and a warren that loses its band is weak for years.
- **Goal.** Loot first: food, metal, items. Later goals come with M7: capture, artifacts, destruction, conquest.
- **On the map.** Raiders go for the nearest loot they can reach. They fight whoever stands in the way, carry off what they can, and leave when they are loaded, when their morale breaks or when their time runs out. The reachability system tells them whether the colony is sealed; if it is, they wait, then give up and go home. They dig, climb or starve the colony out only once M7 adds those plans.
- **After.** Their dead are written in the register. Survivors carry home loot, a grudge if they lost kin, and word of the colony. A colony that beats a raid off with heavy losses on the goblin side may not see that warren again for a long time, and the next raid may come from a different, angrier warren.

Fighting needs bodies and health first (M3). The first raid ships with a simple combat model: hit chance and damage from weapon and attributes, wounds that slow and then kill, and a fighting labor for citizens. M7 replaces it with squads, armour and the full health model, and keeps the party model as it is.

## Migrants

A town of Men sends migrants when it is crowded or poor and it knows of a colony that is doing well. They are people from the register, often family of citizens already there. Like raiders, they walk the route and arrive at the edge facing their home. The colony can turn migrants away (later, with a policy), and those turned away walk home.

## Defectors and mixed settlements

World generation gives each realm a founding people. Families can mix during the history pass, and a child takes one parent's people. Ancestry follows the person throughout their life. Current allegiance follows their political home.

Each season a town may lose a household to defection. Larger towns are more likely to see a departure. The household leaves together and starts on the road with independent allegiance. It can seek room in a town of another faction or walk into the player colony, even if the colony has poor standing with the faction it left. If a destination fills or the colony has no open entrance, the family looks for another home and keeps wandering if there is none. On arrival its members join the destination's faction or the colony and keep their family records and ancestry. The world panel shows independent parties and their current destination.

## Order of work

These steps sit in the playability path agreed on 2026-12-15, between the milestones they draw from.

| Step | What | From |
|---|---|---|
| 1 | Ages in the colony: life stages, elders, death of old age (13 step 3) | M3 |
| 2 | Couples, pregnancy, births, babies and children (13 step 4) | M3 |
| 3 | Settlements of Men, homes for people, the world clock, a world map panel in play | M4 |
| 4a | Factions of towns, relations between them and with the colony (see 15) | M4 |
| 4b | Parties and travel; migrants from towns, arriving from their side of the map | M4 |
| 4c | Envoys and treaties: trade caravans, migration, alliance (see 15) | M4 |
| 5 | Drinking from rivers and lakes; wells | M2 |
| 6 | Skills: learned by doing, founders start with some from their years | M3 |
| 7 | Goblins: a second people in the register, warrens, word spreading | M4 |
| 8 | Raids: will, size and march; simple combat, looting, retreat, going home | M3/M7 |
| 9 | M2 leftovers: priorities grid, burrows, cave-ins, fire, fluids | M2 |

The soak grows with it: `--births` (step 2), a world clock run that steps settlements and parties for a century with invariants (step 4b), and a raid scenario that fails on any stalled party (step 8).
