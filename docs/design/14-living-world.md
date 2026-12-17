# The living world

Status: steps 1 to 3, 4a, 4b, 5, 6, 7 and 8 are built. Steps 1 to 3: the daily step, ages and old age (13 step 3); couples, pregnancy, births, babies and children (13 step 4); and towns of Men with homes for their people, the date and a world panel. Step 3 places towns as in 02 (`sim::place_towns`), each with 10 genesis people. Every person has a home (`Person.home`: a town or the colony). People pair with someone of their own town, one search in five looks further and the one who pairs away moves to their partner's town, children are born at their mother's home, and births slow as a town nears 100 living (`TOWN_ROOM`). A citizen's home is the colony. A colony keeps a `WorldMap`: the days to cross each region (meadow, steppe, desert 1; forest, wetland, tundra 2; hills 3; mountains 4; a river one more; water cannot be crossed), the towns, its own site and the days to each town, the quickest way stepping to any of the eight neighbours (`travel_days`). The top line shows the day of the season, and the world panel (`F4`) lists the towns nearest first with days, compass direction and how many live there. Towns act through parties: since 4b friendly towns send families of migrants who walk to the colony (see 15). Save version 4. Soak: 250 citizens, 20,000 ticks, p99 0.52 to 0.89 ms; with `--births true` over 60,000 ticks, 7 to 8 couples and 15 births a seed, p99 1.27 to 1.32 ms, and the same hash with saves and reloads every 7,000 ticks. Steps 4a (factions) and 4b (parties and migrants): see 15. Step 5: a thirsty citizen with open water in reach (a river or lake tile; they stand on a tile beside it, on the same level or one level up the bank) or a well walks to the nearest such spot or drink pile, whichever is nearer in steps, and drinks, which meets thirst in full and uses no goods. A well is a piece (4 of stone, ore or block) that may only go on plain floor with open water within 8 tiles across and 6 levels down (`WELL_REACH`, `WELL_DEPTH`: the water is taken to run that far under the ground); citizens drink on it or beside it. Regions with water are worked out once and kept until reach or furniture changes, so each citizen still does one search. The top line reads "Drink 12 and water" when anyone can reach water, the stock panel has a Water row, and the low-drink alert is not raised then. Step 6 (skills): each citizen has a skill per labor, level 0 to 20, learned by working and kept with the citizen; higher levels shorten work, crafting skill lifts item quality, elders work slower, and founders and settlers start with skills from their age (see 03 and 13). Migrant waves: more wealth growth draws more migrants and larger waves, and a raid on the colony stops migrants setting out and makes arriving ones pass by to another town of their faction (see 15). Defectors and mixed settlements are built, described below. The rest is not built yet. Step 4c (envoys, treaties and caravans, see 15). Step 7 (goblins): worldgen places goblin warrens (`sim::place_warrens`) on hills and mountains, about one for every 120 such regions, at most 12, never within 3 regions of each other or on a town. A warren is a `Settlement` of kind `Warren`, listed after the towns, so routes, parties, `days_away` and the world panel work as they do for towns. Warrens group into goblin factions (about one per 3 warrens, named "Warrens of ...", folk Goblin). Their people are goblins in the register: they live, age, pair and breed there like anyone, goblins pair only with goblins, and the realms of Men's neighbours are the other peoples, never goblins. A goblin faction starts at -80 with the colony and with every realm of Men, and its standing with the colony does not ease back toward neutral; founders from a warren add no goodwill. Warrens send no migrants or defectors and no defector settles in one. Word spreads: once the colony's wealth (as written down each season) reaches 600 (`FAME_WEALTH`), word goes out, and a settlement hears 3 days for each day's walk away it is (`WORD_SLOWNESS`), so a far warren learns later than a near one; it keeps hearing while the colony stays worth speaking of, and forgets after 5 years of nothing. `WorldMap::knows_of_colony(settlement)` says whether one has heard, `WorldMap::hostile(faction)` whether a faction means harm, and `WorldMap::hostile_who_know()` lists the warrens (nearest first) that raids may set out from. The world panel lists warrens under their goblin faction like towns. Rulers (added to step 7): every faction has a ruler (`Faction.ruler`, a PersonId of an adult at its seat), chosen at worldgen, saved and in the state hash, and shown by name on the world panel head line ("ruled by Name"). When a ruler dies a successor takes power the same day (`Event::RulerSucceeded{faction, old, new}`; no contested successions). Each faction has a `SuccessionLaw` set at worldgen: Men Bloodline, Dwarf and all Wildblood EldersChoose, Elf NamedHeir, Orc and Goblin Strongest, then a seeded 1-in-10 roll gives one of the other three; goblin factions keep Strongest. Bloodline: eldest living child in the faction, then siblings, then the oldest adult of the seat. NamedHeir: the ruler names the adult of the seat with most skill in total on taking power (renamed the same day if the heir dies); if none, the oldest adult of the seat. EldersChoose: for now simply the most skilled adult of the seat. Strongest: the oldest adult of the ruler's folk at the seat. Stand-ins to replace later: off-map people have no skills, so "most skill in total" is `Skills::from_years` (grows with age), and there is no strength or martial skill off-map so Strongest uses age. Goblin factions start ruled by a demon (`Person.demon`: folk Goblin, family "the Undying", does not age or die of old age, only by violence). Worldgen guarantees an elf realm when there are two or more factions (faction 1 is made elven if none is); the ruler of the lowest-id elf faction is the First Elven King, male, named in `Atlas::first_elven_king` and `WorldMap::first_elven_king`, no ring item. Founders and defectors: a founder is never a demon and never someone whose home is a warren (`Register::party`; goblins living in a town or on the road may found). Goblin households may defect from a warren (becoming independent and seeking a town of another faction, the colony, or wandering, as any defector), but not while a demon rules their faction (`demon_rules`), so none do until a demon dies; none defect into warrens, and migrants never come from them. A warren faction never gains goodwill from founders or arrivals, so the colony is never attached to one. `Folk::disliked()` (true for goblins) is a seam for a later opinion system and has no effect yet. Step 8 (raids): each season, with no raid already out, a settlement whose faction stands at -20 or worse with the colony that can reach it, and that has heard of the colony (`WorldMap::knows_of_colony`) may send a band (`World::raid_sources` is the one place that picks sources, so warrens raid once word of the colony reaches them). Odds are 0.2, times 1 plus the colony's wealth over 3000 (at most 4 more), times how deep the hostility is (1 to 3 times the threshold), over 1 plus the days away over 30. A settlement needs 4 adults; the band is one adult in 4, from 2 to 12, picked from the register by a seeded roll, and a settlement rests a season after a raid, a year if half its band fell. The band walks as a `Purpose::Raid` party; at 2 days out the colony is told (`RaidSeen`), and `under_raid` is true from then until the band is gone. At the end of the road it comes onto the map as raiders at the edge facing home. Each citizen and raider has 10 health; citizens carry wounds that mend a day each and slow them at half health. Every 8 ticks anyone next to an enemy strikes it at 6 in 10 for 1 to 3 if a raider and 1 to 2 if a citizen; a healthy adult citizen fights when friends at least match the foes close by, everyone else runs for a spot away from raiders. Raiders go for the nearest loose goods or item, then the nearest citizen, pick up 20 units of goods or one item each and head for the edge they came by; they also leave when hurt to 4, when outnumbered 2 to 1, when half the band has fallen (the band routs), or after 4 days. The dead are written in the register (`Death::Slain`, `Gone::Died`); the ones who walk off become a party again and walk home, fewer than set out, with the value of their loot, which is added to `World::plunder` for that settlement. The soak has `--raids true`: every faction is hostile, any stalled party or band fails the run, and raids, raiders slain and loot are counted.  History (sprint 2, see 02): the register keeps `history`, a list of typed `Happened` events by year, saved with the register, in the state hash, and extended in play: the colony's founding (written the first day it has people), `RaidSeen`, `RaidArrived` and `RaidLeft` for raids, `TreatySigned` and `TreatyEnded` for treaties, and `Succeeded` whenever a ruler dies and a successor takes power (`rule::succeed`, shared with worldgen, which now runs it every year of the 250). While worldgen runs a ruler never leaves the seat to follow a partner and two rulers do not pair, so the seat keeps its ruler; the people who leave a town for another in numbers are recorded as `Moved`. The F8 panel shows the history in play. Save version 16, world version 10.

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

A goblin warren that knows of a colony (`WorldMap::hostile_who_know`) decides once a season whether to raid it.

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

Goblin households defect from warrens like any other household, but only once their realm is no longer ruled by a demon, and defecting is the only way goblins come to live among other peoples (12). The player's colony is never part of a warren faction: it is not founded from one, joins none, and its founders add no goodwill with one.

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
| 7 | Goblins: a second people in the register, warrens, word spreading; a ruler for every realm, demons for goblins (see 15) | M4 |
| 8 | Raids: will, size and march; simple combat, looting, retreat, going home | M3/M7 |
| 9 | M2 leftovers: priorities grid, burrows, fire, fluids (cave-ins are deferred for a rethink) | M2 |
| 10 | Mechanisms: levers, bridges, spike traps, piston walls (see 03) | M3 |

The soak grows with it: `--births` (step 2), a world clock run that steps settlements and parties for a century with invariants (step 4b), and a raid scenario that fails on any stalled party (step 8).

### Later

- **Travelers.** Single people who wander onto the map on their own: a peddler, a pilgrim, a wanderer. They do not act like migrants. How defectors bound for the colony behave during a raid is decided with this.
- **Wizard towers (was step 8b).** Moved to a new phase after the first playtest (Ryan): towers as sites on the world map, each with a named wizard who studies a school (05); dark wizards study the Rot. A tower is a real place that envoys, apprentices and raids walk to and from.
- **History seed, length and watching (Ryan, after DF).** Worldgen gets two seeds, one for the land and one for history, so a player can keep a map and roll a new history or the reverse. History length is a setting (50, 125, 250 or 500 years; 250 the default). Worldgen runs either instantly or at a watchable pace (250 years in about 10 minutes) with a progress bar, the year, the map changing as towns rise and the year's events scrolling by, and a "Use this world now" button that stops at the current year. History repeats exactly from its seed, so stopping at a given year always gives the same world.
- **Towns founded during history (Ryan).** Today every settlement is placed in year 0. Independents and migrants should found new towns over the years as they explore and move, capped so the map never fills up, and recorded in history as foundings in the year they happen.
- **Mountains spread across the land.** The continent is highest in the middle (the edge falloff in `atlas::shape`) and mountain chains are lifted most there, so the main range tends to sit in the centre. Chains should rise anywhere inland, and some worlds should be several landmasses.
- **Drawn family tree** in the history viewer (today a person's page links parents, partner and children).
- **Cave-ins.** Left out of step 9 on purpose, to be rethought rather than copied from Dwarf Fortress.
- Rulers, demons and the underworld: see 15, Later.
- **Alerts and announcements.** Raids are seen, arrive and leave with news lines only for now. Urgent events (a raid seen coming, raiders on the map, a raid left, a ruler dead, a citizen crushed or slain, a fire started) have an alert that stands out and a setting to pause the game, and a news log lists them all (built, see 06).
