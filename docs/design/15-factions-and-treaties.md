# Factions and treaties

Status: this doc is step 4 of the playability path (see 14), split in three: 4a factions, 4b parties and migrants, 4c envoys and treaties. 4a is built: worldgen groups towns into factions (`sim::form_factions`), the first towns placed are the seats, every town joins the faction with the nearest seat, and each pair of factions gets a relation that is stronger the closer their seats are. A colony's `WorldMap` holds the factions, their relations and its standing with each; every founder adds 10 with their town's faction, up to 50, and each season every standing eases one point toward neutral. The world panel lists factions with their standing and town count, nearest first, and their towns under them. World version 4. 4b is built: a party walks a fixed route over the world map (`WorldMap::route`, the quickest way), a day at a time, each region taking its crossing days, so it is a day nearer every day and cannot stall. Each season a town whose faction stands at 11 or better with the colony, and that can reach it, sends a family (`Register::family`: a couple and their children under 16 living with them, at most 6) with odds of 0.25 times how full the town is. While walking their home is the road. They come onto the map at the first ground along the edge facing the region they walk in from, and their arrival adds 5 to the colony's standing with their faction. If no edge tile is ground they turn back and walk home. The world panel lists parties on the road above the factions, with how many people, days away and direction. `check_invariants` fails any party that is not moving or has a member whose home is not the road, and the soak with `--births true` runs on a generated world so parties run in it. Migrant waves (after step 6): the colony's wealth (`World::wealth`) is the sum of goods in piles, items and furniture built rather than made, at the values in `world/wealth.rs`: per unit of material food, drink, wood and stone 1, cured meat, meals and brew 2, ore 2, blocks 3, fine stone 6, metal 8, silver 20, amethyst, garnet and gold 40, sapphire and ruby 60, diamond 80, syluvel 100, anything else 0; an item is worth 10 units of its material times its quality (plain 1 up to masterwork 5); a bed 10, a workshop 30, a well 20 (a placed chair or table counts as its item). Each season turn the colony writes its wealth down, keeping five records. The migrant odds are multiplied by wealth now over wealth a year ago (the oldest record, so the founding record in the first year; a colony worth less than 200 counts as 200 in that reckoning), kept between 0.5 and 3. A town may send one family a season, and one more for each 3000 of wealth, at most 3, each family rolled for separately. Under a raid (`World::under_raid`: true while a raid party is within 2 days of arriving or a band is on the map, set by step 8; tests use `set_raid_for_tests`) no migrants set out, and migrants who arrive do not come in: they walk on to the nearest other town of their faction they can reach and settle there (their home becomes that town, shown by `MigrantsPassedBy` and `PartyHome`), or turn back home if there is none. The stock panel has a Wealth row. Save version 10. 4c is built: the player sends an envoy from a town's page in the world panel (`Command::SendEnvoy`: an adult citizen, a town and a treaty). The citizen is given a walk job to the edge tile facing the first region of their route (`World::entry`, as arrivals); while they walk they are still a citizen and their needs run as with other jobs. If no edge tile can be reached the command is refused (`envoy_blocked`: "No way to the edge"); if the walk breaks (a need errand takes them off it or the path is lost) the job is dropped with `EnvoyStopped`. On reaching the edge they leave the map, become a party of one whose home is the road, and walk the world map to the town. There the faction answers: it never agrees below the treaty's need (friendly, 11, for trade and migration; warm, 51, for an alliance), agrees 6 times in 10 at the need, and more often for each point above it, for certain from 20 above. Every envoy that arrives adds 2 to the faction's standing. The envoy walks back, and the answer is known only when they walk onto the map again, as a citizen with fresh needs and skills for their years; an agreed treaty is signed that day and replaces any of the same kind. Treaties live on the `WorldMap` with the faction, kind and the tick they end: 2 years for trade and migration, 5 for an alliance. Each ends with a life news line. Migration makes that faction's towns send migrants twice as often. An alliance stops the faction's standing drifting toward neutral. Trade sends, each season, one trader from the faction's nearest town as a caravan party carrying 40 food, 40 drink and 20 wood; it drops them where it walks onto the map, adds 2 to the standing, and walks home. The world panel's faction and town rows open pages (a faction: standing, towns, treaties with the days left; a town: days away, direction, living, its faction, the treaty on offer, the envoy, Send envoy); `Esc` goes back to the list. Step 7 (see 14) adds goblin factions (warrens, hostile at -80, no drift) and a ruler and succession law for every faction (`Faction.ruler`, `Faction.law`, `Event::RulerSucceeded`); the laws are built as set out below, with off-map stand-ins: skill total is `Skills::from_years` and Strongest uses age. Raids (step 8) are described in 14; they set out only from hostile settlements that have heard of the colony, and each band that comes onto the map lowers its faction's standing with the colony by 3 (never below -100; goblin warrens keep their fixed standing), so raids feed a feud. The faction page lists "Traps known", how many tiles of the colony's traps and pistons that faction's raiders remember (see 03). Save version 13. Gate M5 (partial): migrants and defectors wait at the edge for the season's one join question (see 14), then have 5 days for Accept or Turn away (-2 standing for a migrant family); a caravan that reaches a depot waits 3 days and trades by value with a broker (no coin); nobles raise demands with a 10-day deadline and the colony can refuse them. Not built: war declarations and visitors. Later (M5 and M7): export requests, a Liaison, Declare Hostile and Make peace; hostile realms with 40 or more adults besiege a colony; each realm keeps a war state with terms and tribute; squads can be sent on missions to a town.

Towns do not stand alone. Each belongs to a **faction**, a realm of Men with a name, and factions get on with each other and with the colony well or badly. The colony deals with them through people it sends and people they send: envoys, migrants and caravans are all parties (14) that walk the world map and take days to arrive. Nothing is agreed at a distance by a menu.

## Factions

| Field | Meaning |
|---|---|
| Id, name | "Realm of" a name from the people's syllables |
| People | Men by default, other peoples for the later realms; goblin warrens form their own factions (built in step 7: hostile to the colony from the start) |
| Towns | The settlements it holds; its seat is the first |
| Relations | How it stands with every other faction, and with the colony |
| Treaties | What it has agreed with the colony, and until when |

- **At worldgen.** Towns are grouped by nearness: about one faction for every 3 towns (at least 2, at most 8). The best-placed towns seed the factions and every other town joins the nearest seed.
- **Founded later.** When the lineage pass founds a new town (14), it joins the faction of the town it came from. A town far from its seat may break away as a new faction; that comes with history in M4.
- **The colony** is not a faction member. It starts friendly with the factions its founders came from and neutral with the rest.

## Relations

A relation is a number from -100 to 100, shown in words:

| Score | Shown as |
|---|---|
| -100 to -51 | hostile |
| -50 to -11 | wary |
| -10 to 10 | neutral |
| 11 to 50 | friendly |
| 51 to 100 | warm |

- **Between factions.** Set at worldgen: neighbours have stronger feelings either way, distant factions are near neutral.
- **With the colony.** Each founder from a faction adds 10, up to 50. After that it moves with what happens: migrants who arrive safely, envoys well received, caravans that trade, treaties kept, and (later) raids and broken treaties, which pull it down. With no news it drifts back toward neutral by 1 a season.

## Rulers

Every faction has a ruler: one named person from the register who lives in the faction's seat. Worldgen picks the first ruler of each faction. When a ruler dies, the heir takes over the same day. The change is news and spreads like any other (14). The world panel shows each faction's ruler by name.

Each faction has a **succession law**, set at worldgen. A faction usually takes its people's law, with a 1 in 10 chance of one of the other laws instead, so two realms of the same people can differ.

| Law | Who takes over when the ruler dies |
|---|---|
| Bloodline | The ruler's eldest living child in the faction, then their siblings, then the oldest adult of the seat |
| Named heir | The adult the ruler named on taking power: the adult of the seat with the most skill in total. If the heir dies first, the ruler names another the same day. With nobody named, the oldest adult of the seat |
| Elders choose | The five oldest adults of the seat choose the adult of the seat with the most skill in total (later: the most respected) |
| The strongest takes it | The goblin or orc adult of the seat with the best strength and martial skill, the oldest if tied |

| People | Usual law | First ruler |
|---|---|---|
| Men | Bloodline | An adult of a founding family of the seat |
| Dwarves | Elders choose | As for Men |
| Elves | Named heir | An elven king or queen. The ruler of the first elf realm is the **First Elven King**, who holds the First Star at the start of history (05) |
| Orcs | The strongest takes it | As for Men |
| Goblins | The strongest takes it, once the demon is gone | A **demon**: one named being that does not age and dies only by violence. A goblin realm exists because a demon rules it. A demon is not a folk that realms are founded by. A goblin realm's law never changes while the demon rules |
| Wildblood | Elders choose | As for Men |

A succession is not fought over yet: the heir takes over the same day. Rival claimants, split factions and claimants asking the colony for help come later (see Later).

**Why a ruler died.** Every death of a grown person carries a `DeathCause` (`Person.cause`, set by `Register::die`; a child spirited away has none, and `Register::end` writes none for tests). The offsite causes are the ones the world makes: old age and early illness in the yearly pass, a battle (against the host of a named realm), a betrayal (by the traitor who took the seat), a megabeast's ravaging, a town digging too deep, the sack of a town and the putting of a warren to the sword by a colony party (by its hero where one is named), a colony mission's fallen, a raider slain by the colony, and the colony's own `Death`. A demon king slain by a hero or a battle names that hero or the realm. `Happened::Succeeded` and `Happened::Died` carry the cause and the history says it: "Y became ruler of the Realm of R when his father X died of old age." A realm's page also lists rulers of others whom its host or its people killed. Save version 61.

**Why a ruler was betrayed (issue 112).** A `Happened::Betrayal` carries a `Motive` and a `Method`, chosen in `deeds::betrayals` from what is true that year, never at random. Odds of a betrayal are unchanged; only the story is told, from its own stream (`hash(history_seed, 69, year, traitor)`), so the rest of the history is the same as before. Motives, each listed only when its fact holds: the **named heir** (`Faction.named_heir` is the traitor); **passed over** (a `RivalCrowned` grudge against the victim, naming the ruler the victim followed on the seat); **avenging** kin (a `KinSlain` grudge); **lost battle** (the realm lost a battle in the last 10 years, naming the town); **bribed** (the realm is at war, naming the enemy realm); and **ambition** when none of those holds. One is picked from those that hold. Methods: poison at a feast, a knife in the night, **open revolt** with the people of the traitor's own town (only if that is not the seat), and **in the camp** (only while the realm is at war). The sentence names both people and the realm, adds "his brother" and the like when the traitor is kin, and a second sentence for the motive, all linked to their pages. Save version 63. Not built: a plot that fails (the traitor caught or exiled), a regent usurping a young ruler (rulers are always grown).

Worldgen always makes at least one elf realm when the world has two or more factions, so the First Elven King always exists in those worlds. In a world with a single faction there is no First Elven King, and the First Star is placed by history alone (05).

## Envoys

The player sends an envoy from the world panel: pick a town, pick a citizen (an adult), and what to offer. The citizen walks off the map as a party of one and walks to the town.

- On arrival the faction answers. It agrees if the relation is at least the treaty's need, and the odds rise the more it is above that. The answer is known only when the envoy walks back in.
- An envoy to a hostile faction may not come back (step 8, when there is combat).
- Every envoy, whatever the answer, raises the relation a little if it gets there.

## Treaties

| Treaty | Needs | Terms | Lasts |
|---|---|---|---|
| Trade caravans | friendly | A caravan from the nearest of their towns every season, carrying food and goods to trade | 2 years |
| Migration | friendly | Migrants from their towns come twice as often and stay; the colony takes them in | 2 years |
| Alliance | warm | Relation held up; later they send help against raids and refuse to raid | 5 years |

- A treaty runs out at its end date unless renewed by another envoy.
- A broken term (turning away their migrants, raiding them later) ends the treaty and costs relation.

## Caravans

A caravan is a party with goods. It walks in from the edge facing its town, waits at the colony's trade depot (or the map edge until there is one) for a few days, and walks home. Trading itself needs a depot and values for goods (M5); until then a caravan brings goods the colony may take for nothing in return, which raises the relation less than a real trade.

A caravan from a town of Men brings some of its own coins (#220), stamped with the town's name, in place of the cheapest part of its load, so the load is worth no more than before. The seat of a realm brings silver coins for up to 60% of the load's worth, any other town copper coins for up to 40% (`sim::SEAT_COIN_PERCENT`, `sim::TOWN_COIN_PERCENT`). Goblin warrens and camps have none.

## Later

These are agreed ideas, not yet in the order of work.

- **Rulers shape raids.** A demon ruler makes a goblin realm raid more often and more boldly. A goblin who took over after the demon is more cowardly and raids less. A succession may split a faction or set its warrens against each other.
- **Killing the demon.** The demon lives in its realm's seat warren. The player can send a party to kill it, which ends the demon's rule and the realm falls to a goblin heir. This needs combat (step 8 of the playability path) and parties sent out from the colony.
- **The underworld.** Demons come from an underworld below the deepest caverns. Digging too deep can free more of them, and a freed demon founds a new goblin realm.
- **Contested successions.** Rival claimants, a faction splitting over a succession, and claimants who ask the colony to back them with envoys or fighters.
- **Rulers act in person.** A ruler answers envoys in person, and a ruler's death is a major history event that books and rumours record.

## Order of work

| Step | What |
|---|---|
| 4a | Factions at worldgen, town membership, relations between factions and with the colony; the world panel shows each town's faction and each faction's standing |
| 4b | Parties: route, daily travel, arrival at the edge facing home; migrants from crowded towns that know of the colony; known parties in the world panel; the soak fails any stalled party |
| 4c | Envoys sent by the player, the faction's answer, treaties with terms and expiry, trade caravans and migration agreements, relation changes; world panel pages for a town and its faction |

Orc succession by challenge: orc realms always follow the Strongest law (worldgen no longer swaps it). When an orc ruler dies, or is old and seeks death, `rule::succeed` seats the winner of a challenge among the adults (any folk but goblin, never the colony, another realm's ruler or an orc who seeks death) living in the seat town (`Register::challenge`). The strongest is by `Register::might`: skill total from years (`Skills::from_years`) plus a seeded natural 0 to 11, halved for an Elder; ties go to the older, then the lower id. History reads "X won the seat of the realm in challenge, defeating Y and Z". With nobody to challenge a dead ruler falls back to the oldest adult as before. Save version 64.
