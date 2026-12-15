# Life and lineage

Status: plan, nothing built yet.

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

A colony year is 4 seasons of 5,000 ticks (20,000 ticks, about 33 minutes at normal speed). History counts in whole years. The lineage pass and the colony use the same rules for pairing, births and deaths, at a year at a time and a tick at a time, so a family looks the same whichever ran it.

## Life stages

Ages come from the people's lifespan in 12 (men: adult at 16, old at 70).

| Stage | Men | Does |
|---|---|---|
| Baby | 0 to 1 | Needs no food or drink. Carried by its mother, or laid in a cradle (built furniture) when she works and one is free; a carer takes her place if she is gone. Cannot be ordered |
| Child | 1 to 16 | Walks on its own, eats and drinks, sleeps more. Plays near adults. From 12, light labors only (hauling, farming), off by default and switched on per child by the player |
| Adult | 16 to 70 | Everything citizens do now |
| Elder | 70 on | Works slower (once skills and attributes exist). Each year past old age a rising chance of dying of age |

Founders and settlers are adults. A reclaim party can bring a family.

## No child deaths

Babies and children never die. Anything that would kill one (hunger, thirst, a cave-in, a fall, an attack, a lost colony) instead has them **spirited away by a higher power**: they vanish where they stand, the register marks them spirited away, not dead, and the colony gets a notice. Nothing is shown of the cause. This keeps the game clear of depicted child death for ratings, Australia's included. Whether the spirited away come back, and from where, is left for the magic and history work (see 05 and 02).

The same rule holds in the lineage pass: early deaths only take adults.

## Couples and births

- Two unpaired adults who spend time near each other may pair. Until relationships exist (M3), pairing is a yearly roll between adults of the colony, weighted by age gap.
- A woman and man who are partners, she under 45, have a yearly chance of a child, falling as the family grows, up to the people's children per family (men: 4). Couples of any kind can pair; only a woman and a man have children.
- Pregnancy lasts three seasons. Close to the end the mother works less.
- A baby is born beside the mother, named, added to the register with both parents, and starts as a citizen in the baby stage.
- No close kin pair: parents, children, siblings, grandparents and first cousins are looked up in the register.

## The lineage pass at worldgen

1. Seed the genesis set: about 40 Men, half women, adult ages spread, each with a family name of their own.
2. Run year by year for 8 to 10 generations (about 250 years): pairing, births and deaths of old age by the rules above, with a small yearly chance of an early death for adults so not everyone reaches old age.
3. Keep the dead in the register: they are the family trees. A few thousand people in all, a few milliseconds to make.

Founders are picked from living adults. The founding screen lists them with name, age and family, and picking both partners of a couple takes them together.

## Order of work

| Step | Commit |
|---|---|
| 1 | Register, names, genesis and the lineage pass; world save version bump |
| 2 | Founding screen: colony name, founders from the register, points budget; citizens point to their person; panel shows name, age, parents |
| 3 | Ages in the colony: life stages, elders, death of old age |
| 4 | Couples, pregnancy, births; babies and children with their own behaviour |

Steps 3 and 4 are M3 work (children and aging) brought forward. Children count against the 250 citizen tick budget in 07, so the soak gets a `--births` flag in step 4.
