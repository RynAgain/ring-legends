# Life and lineage

Status: step 1 is built (`sim::Register`, kept in `Atlas.people`). A world starts with 40 genesis Men, half of them women, aged 18 to 34, each with a family name of their own, and runs 250 years: adults die early at 0.4% a year and of age at 5% a year more for each year past 70; unpaired adults of 18 and over pair with someone not close kin (one couple in twenty of one sex); a woman of 45 or under with a man for a partner has a child at 30% a year, less for each child they already have (up to 4) and less as the living near 600. A child takes its mother's or father's family name, half and half; women's given names end on a vowel, men's on a consonant. A world ends with about 1,100 to 1,200 people, 330 to 420 alive, 11 to 12 generations deep, in about 4 ms on an M4. The world save is now version 2, so worlds made before it must be made again. Step 2 is built: Settle here opens the founding screen. It names the colony (from the site, editable), and the player picks a realm from a clickable list (every faction but the goblin warrens) and a number of founders, 1 to 12 with - and +. The founders are drawn at random (seeded from the site, `founding::draw`, `Register::party_from`) from the living adults under 70 whose home is one of that realm's towns, couples kept together where they fit, never the realm's ruler (nor a demon). Draw again rerolls; picking a realm or changing the count draws afresh. The drawn people are listed read-only with name, age and best skill, and nobody is picked one by one. The screen spends a budget of 1,500 points: the first 7 founders are free and each one after costs 100 (up to 12), 1 a unit of food, drink, wood or stone, 2 of seed, 5 of metal, 20 a pick or axe and 40 a tame animal. Default restores the usual embark: 7 people from the first realm, 150 food, 150 drink and 20 of each seed. Founders' goodwill with their realms works as before. Each citizen is a person from the register (`Citizen.person`); the colony keeps its own copy of the register in its save (save version 2), the year turns every 20,000 ticks and a citizen's death is written in it. Reclaim settlers are living adults under 70 not already in the colony, with partners kept together where they fit. The citizen list, the selected citizen and the hover show name and age, and the selected citizen's parents and partner. Step 3 is built: every person has a life stage (baby under 1, child to 16, adult to 70, elder after), and the selected citizen reads "elder" past 70. The world steps once a day (250 ticks). Each day an elder citizen may die of old age, at the yearly odds of the lineage pass spread over 80 days, and the death notice says "old age". At each turn of the year the rest of the register, everyone who is not a citizen, lives a year off the map by the lineage rules: deaths, pairings and births. Citizens are left to the colony, so the off-map world never pairs, kills or gives a child to one. Elders work slower since step 6 of 14: a quarter longer at 70, two points more a year up to 60% longer (`slowness`). Founders and arriving settlers start with skills from their years: one level per two years past 10, spread 50/30/20 over three labors drawn from the person's id and the world seed (`Register.seed`, `Skills::from_years`), so a person of 40 has 15 levels and an elder of 70 has 30 across three labors, none above 20. Step 4 is built: the colony runs its own people's lives each day at the lineage odds spread over the 80 days of the year. Two single citizens of 18 or more who are not close kin may pair (`Event::Paired`), one couple in twenty of one sex. A woman of 45 or under whose partner is a man in the colony may conceive (`Event::Conceived`), at the lineage birth odds (30% a year, less for each child, up to 4); the child is due three seasons later (`Citizen.expecting`, 15,000 ticks) and is born beside her (`Event::CitizenBorn`), named and added to the register with both parents. A baby needs no food, drink or sleep, takes no work and no bedroom, and is carried: it stands where its mother stands. A child eats, drinks and sleeps. Labors follow age (`Labors::for_age`): none under 6, hauling from 6, farming from 10, the rest at 16; a child starts with none and the player switches each on, `SetLabors` drops any the child is too young for, the labor buttons read "too young", and a citizen holding a labor past their age is an invariant violation. At 16 a citizen takes up the usual labors. A baby or child who would die is spirited away instead (`Event::CitizenSpiritedAway`): the notice and the alert say "spirited away by a higher power" and give no cause. The selected citizen reads baby, child or expecting, and the status line tells of births and new couples. Children leave the idle alert. Ages still turn with the year, so a baby born late in a year is a child after a few days; a birth tick waits for birthdays. The mother working less late in pregnancy, cradles and carers wait for furniture and relationships. Since 14 step 3 the genesis set is 10 people a town, each person has a home, pairing mostly stays within a town and births slow as a town nears 100 living rather than the world nearing 600 (see 14). Save version 3. Soak with `--births true` (250 citizens from the register, 60,000 ticks, 4 seeds): 2 to 6 couples and 16 to 23 births a seed, nobody spirited away, p99 1.46 to 1.56 ms against 1.43 to 1.52 ms without, and the same final hash with saves and reloads every 7,000 ticks. Since 12 (lifespans) the ages above are men's: each folk has its own adult and old age (dwarf 30/200, elf 60/600, orc 12/50, goblin 10/40), and the child stages (6, 10, pairing 18), the last child age (45), the elder slowdown, the learning age and the death odds scale from them (`Folk::hauling_age`, `farming_age`, `pairing_age`, `last_child_age`, `age_death_odds`, `slowness(folk, age)`). Save version 33, atlas version 15. Gate M3 additions: each folk has its own adult and old ages (men and wildblood 16 and 70, dwarf 30 and 200, elf 60 and 600, orc 12 and 50, goblin 10 and 40); early death and births scale with them. Up to 6 relationships per citizen (friend, rival, kin, partner) grow between nearby pairs, idle friends chat, and a friend's or kin's death is grieved at any distance; singles pair with friends first. The card shows friends, rival and partner. Not built: grief for raid-party and off-map deaths. While an elven ruler holds the First Star, elves do not die of old age (see 05). Save version 52, atlas version 21.

Every humanoid in the world is a person with a name, a people, a birth year and two parents. The exception is the genesis set: the first people of each species, who exist when the world starts and have no parents. Colony citizens are people from this register, so a founder's parents, siblings and cousins may be alive somewhere in the world, and children born in the colony join the same family trees.

## The register

Kept with the world and copied into each colony's save at founding. A colony adds its own births and deaths to its copy; worlds with more than one colony let the copies drift apart until the background world sim (see 07) runs.

| Field | Meaning |
|---|---|
| Id | Stable for the life of the world |
| Name | Given name from the people's syllables, plus the family name the person takes at birth |
| People | Men only until attributes exist (see 12) |
| Sex | Female or male |
| Born, gone | Year, and tick within the year in a colony; gone is a death or, for a baby or child, spirited away |
| Mother, father | Ids, empty for the genesis set |
| Partner | Id, while both live |
| Where | Off the map (a region), or the colony citizen they are |

## One clock

A colony year is 4 seasons of 10,000 ticks (40,000 ticks, about 67 minutes at normal speed). History counts in whole years. The lineage pass and the colony use the same rules for pairing, births and deaths, at a year at a time and a tick at a time, so a family looks the same whichever ran it.

## Life stages

Ages come from the people's lifespan in 12 (men: adult at 16, old at 70).

| Stage | Men | Does |
|---|---|---|
| Baby | 0 to 1 | Needs no food or drink. Carried by its mother, or laid in a cradle (built furniture) when she works and one is free; a carer takes her place if she is gone. Cannot be ordered |
| Child | 1 to 16 | Walks on its own, eats and drinks, sleeps more. Plays near adults. Works from 6, gaining labors with age: hauling at 6, farming at 10, then the rest at adulthood. Each is off by default and switched on per child by the player |
| Adult | 16 to 70 | Everything citizens do now |
| Elder | 70 on | Works slower (built with skills: 25% longer at 70, up to 60% longer). Each year past old age a rising chance of dying of age |

Orcs past 90% of their old age are different: see 12, old orcs seek a death in battle. They die in bed rarely (20% of the usual odds), and the history says it when one does.

Founders and settlers are adults. A reclaim party can bring a family.

## No child deaths

Babies and children never die. Anything that would kill one (hunger, thirst, a cave-in, a fall, an attack, a lost colony) instead has them **spirited away by a higher power**: they vanish where they stand, the register marks them spirited away, not dead, and the colony gets a notice. Nothing is shown of the cause. This keeps the game clear of depicted child death for ratings, Australia's included. The spirited away never come back: for the colony and the register they are gone for good, like the dead.

The same rule holds in the lineage pass: early deaths only take adults.

## Couples and births

- Nobody pairs before 18. Two unpaired adults of 18 or more who spend time near each other may pair. Until relationships exist (M3), pairing is a yearly roll between adults of the colony, weighted by age gap.
- A woman and man who are partners, she under 45, have a yearly chance of a child, falling as the family grows, up to the people's children per family (men: 4). Couples of any kind can pair; only a woman and a man have children.
- Pregnancy lasts three seasons. Close to the end the mother works less.
- A baby is born beside the mother, named, added to the register with both parents, and starts as a citizen in the baby stage.
- No close kin pair: parents, children, siblings, grandparents and first cousins are looked up in the register.
- A child's surname is chosen by the same rule in worldgen and in the colony: one parent's, or for some couples of one tongue a hybrid or a new one (see 12, Surnames). The choice depends only on the couple, and an elder sibling's surname stands, so full siblings match. An elf man's ear child keeps his surname.

## The lineage pass at worldgen

1. Seed the genesis set: about 40 Men, half women, adult ages spread, each with a family name of their own.
2. Run year by year for 8 to 10 generations (about 250 years): pairing, births and deaths of old age by the rules above, with a small yearly chance of an early death for adults so not everyone reaches old age.
3. Keep the dead in the register: they are the family trees. A few thousand people in all, a few milliseconds to make.

Founders are drawn at random from the living adults of a realm the player chooses; couples are drawn together. The founding screen shows who was drawn, with name, age and best skill.

## Order of work

| Step | Commit |
|---|---|
| 1 | Register, names, genesis and the lineage pass; world save version bump |
| 2 | Founding screen: colony name, founders from the register, points budget; citizens point to their person; panel shows name, age, parents |
| 3 | Ages in the colony: life stages, elders, death of old age |
| 4 | Couples, pregnancy, births; babies and children with their own behaviour |

Steps 3 and 4 are M3 work (children and aging) brought forward. Children count against the 250 citizen tick budget in 07, so the soak gets a `--births` flag in step 4.
