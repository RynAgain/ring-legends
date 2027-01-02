# Peoples

A world holds several peoples. Each is a set of data in defs (see 01), so a mod can add one without code. Every people can found a civilization in history (see 02), and every people the player has met can be played.

The five folk kinds below are common fantasy words, not anyone's property. Their looks, cultures, languages and names are ours (see the IP rules in 00): nothing is taken from Tolkien, Dwarf Fortress or any other work.

Status: languages and names are built (`sim/src/names.rs` and `names/`). Every folk, the demons and each wildblood stock has its own tongue: men from English and German name parts, elves, dwarves, orcs, demons and wildblood from our own root lists, and goblins from short hand-written lists of crude plain English (every list word is checked against the blocked list by a test). People, towns and realms are named in the tongue of their folk, children in the tongue of the people they take, and a town founded in history in its realm's tongue. Warrens and their realms take goblin names ("Gnawed Bone", "Warrens of the Mud Midden"). A name built from roots can say what it means: the Legends page of a person, town or realm shows a line such as "Aldric means old ruler" (goblin names have none). Left for later: names for artifacts, books and masterwork items, and places on the map named by whoever lives nearest. Names are unique in a world: no two realms share a name and no two towns or warrens do, whatever their folk. Each tongue has ten or more realm endings, and worldgen draws again from the same seeded stream (`names::realm_avoiding`, `names::place_avoiding`) when a name is already taken, so the same seed still gives the same names. Lifespans are built: every folk has its own adult and old age from the table below (`Folk::adult_age`, `Folk::old_age`; wildblood live as men do, demons do not age), and its own children per family (`Folk::children_per_family`). Everything else about a life scales from them: hauling, farming, learning and pairing ages by adult age over 16, the last age for children by old age over 70, the yearly odds of dying of age and of dying early by 70 over old age (so an elf at 600 follows the curve of a man at 70 stretched ten times), the elder slowdown over the folk's old age, the yearly odds of a child by the years a folk can bear them, and the skills a person has by their years of learning over adult age. Genesis people of each folk start between their pairing age and twice their adult age. In three test worlds the First Star went from 42 to 59 holders in 250 years down to 1 or 2. Gate M3 additions: each person has 8 attributes drawn from the seed, the folk and the parents' luck, and 6 personality facets. Strength shortens mining and hauling, Focus crafting, Agility the walking pace and Toughness softens wounds; Endurance, Wits, Will and Presence only matter for stress and a few posts. A person likes 1 or 2 foods and drinks, partly inherited; the card shows these in words.

## What a people sets

| Field | Meaning |
|---|---|
| Attributes | A modifier per attribute against men, in steps (one step = 10% of the base) |
| Body | Size class (small, medium, large), which sets carry load, food eaten and door/bed fit |
| Lifespan | Adult age and old age, in years |
| Growth | Years from birth to adult, and children per family over a life |
| Senses | Sight in the dark (none, dim, full) |
| Needs | Changes to hunger, thirst and sleep rates, and what counts as food |
| Home | Preferred biomes and whether they live above or below ground |
| Temperament | Starting weights for personality traits (see 03), and values the civ starts with |
| Skills | A learning bonus on a few skills, never a ban on any |
| Language | Its own tongue: sounds, roots and rules for names (see Languages and names) |
| Look | Body template, head shape, skin, hair and eye colours for the sprite |

## Languages and names

A blocked-terms list guards every generated name (people, places, realms): a name that holds a listed term, in any case and across spaces and joins, is drawn again from the same random stream, so a seed still gives the same world. The list is kept encoded in the code (`sim/src/names_block.rs`) and never printed. Any new language must pass the same test: its names are checked against the list, and one test per tongue draws a large sample (given and family names joined both ways, towns and realms) and must find no blocked term.

## Attributes

Attributes come with M3 (living people). Eight, each an integer around 10:

| Attribute | Drives |
|---|---|
| Strength | Carry load, mining and melee damage |
| Agility | Walk speed, dodging, fine crafts |
| Toughness | Wound and sickness resistance |
| Endurance | How fast need for sleep builds, long work |
| Focus | Work speed on skilled jobs, study |
| Wits | Learning speed, noticing danger |
| Will | Stress resistance, resisting fear |
| Presence | Leading, trading, teaching |

Balance rule: each people's modifiers add up to zero. A people is better at some things and worse at others, never better overall. Men are the exception, with all zero and a flat learning bonus instead.

## The five folk

| | Men | Dwarves | Elves | Orcs | Goblins |
|---|---|---|---|---|---|
| Attributes | All 0 | Toughness +2, Strength +1, Endurance +1, Agility −2, Presence −2 | Agility +2, Focus +2, Strength −2, Toughness −2 | Strength +2, Endurance +2, Toughness +1, Focus −2, Presence −1, Wits −2 | Agility +2, Wits +2, Strength −2, Toughness −1, Will −1 |
| Body | Medium | Small, broad | Medium, slight | Large | Small |
| Lifespan (adult / old) | 16 / 70 | 30 / 200 | 60 / 600 | 12 / 50 | 10 / 40 |
| Children per family | 4 | 3 | 2 | 6 | 8 |
| Dark sight | None | Dim | None | Dim | Full |
| Needs | Base | Sleep builds slower; drink need +25% | Hunger −25%, sleep builds slower | Hunger +25%; raw meat and spoiled food count as full meals | Hunger −25%; eat what orcs eat; hate daylight (mood) |
| Home | Plains, coasts, river valleys | Mountains, under ground | Old forest | Steppe, badlands | Caverns, under ground |
| Learn faster | Every skill +10% | Mining, masonry, smithing | Farming, animals, music, archery | Fighting, hauling, butchery | Traps, machines, theft |
| Temperament | Spread wide | Stubborn, loyal, holds grudges | Patient, proud, slow to trust | Bold, quick to fight, loyal to the strong | Curious, greedy, easily scared |
| Civ starts valuing | Trade, law | Craft, ancestors | Living things, memory | Strength, glory | Cleverness, wealth |

The numbers are a first pass, to be tuned against the soak once attributes do work.

Design notes:

- **Men** are the even choice and spread everywhere, so most histories are full of them.
- **Dwarves** live long enough that one citizen can master three or four skills, and their grudges last as long.
- **Elves** live so long that a death is rare and remembered for centuries. The ruler of the first elf realm, the First Elven King, holds the First Star at the start of history (05). Few children means each loss weighs more. They are not banned from felling trees, but cutting old trees angers them (a mood, and a grudge against whoever did it).
- **Orcs** grow up fast and come in numbers. Strong workers and fighters with a short life, so skills are spread over many hands. They are not evil by default: a civ's values come from its history.
- **Goblins** are small, quick and clever, see in full dark and dislike the sun, which makes them natural cavern settlers. Daylight is a mood penalty, not damage. A goblin realm exists because a demon rules it (15, Rulers). Goblins are generally disliked by the other peoples: a goblin among them starts with poorer opinions, which time and shared work can mend. A goblin can only join a founding group or another realm after leaving a warren, and goblins can only leave while their realm has no demon ruling it: under a demon nobody defects. Once the demon is gone, a goblin household that defects becomes independent (14, Defectors) and may then settle in a town of another faction or stay independent. Goblins still living in a warren, and demons, are never founders.
- **Old orcs seek a death in battle.** An orc at 90% of its folk's old age (45 of 50) goes looking for a fight to die in, and an old orc who dies in bed was denied it: rare (a fifth of the usual odds of dying of age) and the history says so. Only orcs do this; rulers and the last four adults of a town are spared. In history an old orc of a realm falls in the next battle of its realm with the odds of 9 in 10 (with the battle cause and a line in the history) and, when its realm is at peace, goes against a megabeast or a goblin warren it can reach (a realm at war sends it to its next battle against that enemy; with nothing in reach it waits, and may be denied). The history names the beast or warren. Orcs follow the strongest: when an orc ruler dies or is old, the seat goes to the winner of a challenge among the adults living in the orc capital, any folk but goblin (see 15). In play an old orc is never too old to fight: a citizen fights whatever the odds and does not flee, joins every squad fight and raid sortie, an old orc of a town at war with, or standing badly with, the colony rides with every band it sends against it, comes very armed (the best kit a band can field), fights to the end (no loot, no retreat until down), and one in a squad on a mission falls in any battle. The colony log tells a death sought or denied.

## Wildblood

The wildblood are men mixed with an animal (one of them is a wildblood). They have a man's body plan, needs, lifespan, children and skills, so every system treats them as men. The animal only changes their attributes, one or two senses or perks, and their look (head, ears, tail, fur colour).

Growth is capped against the living Men plus Elves: wildblood (the three stocks together) are born only while they number no more than half as many (`WILD_PER_MAN_OR_ELF`), orcs only while they number no more than as many (`ORCS_PER_MAN_OR_ELF`). Goblins and dwarves are not capped. So wildblood and orcs grow with the world but do not outpace the folk they live beside. The cap is on births only: a world with many wildblood towns can start over it, and then no wildblood is born until it is under. Births are the only way their number rises (settlers, new towns and conquest only move people), so the cap gates births in the yearly lineage pass and conception in the colony; nothing culls them if men and elves die off.

At year 0 Men and elves each start 200 strong, shared over their towns (worldgen adds towns beside a realm's own, one per 34 people), and the Men's nearest neighbouring realm is always elven.

Each mix is one def: an animal stock plus its modifiers, still adding up to zero. Worldgen makes wildblood tribes from animals that actually live in the world, so the wildblood you meet fit the land.

| Stock | Attributes | Perk |
|---|---|---|
| Bear | Strength +2, Toughness +2, Agility −2, Wits −2 | Sleeps long in winter, needs less food then |
| Wolf | Agility +1, Endurance +2, Focus −2, Presence −1 | Mood bonus when working near others of their tribe |
| Fox | Agility +2, Wits +2, Strength −2, Will −2 | Dim dark sight |
| Boar (tuskhog) | Toughness +2, Strength +1, Agility −1, Presence −2 | Eats raw food without a mood penalty |
| Stag (fernstag) | Agility +2, Endurance +1, Strength −1, Will −2 | Walks 20% faster on open ground |
| Hare (burrowhop) | Agility +3, Strength −2, Toughness −1 | Notices danger from further off |
| Owl | Focus +2, Wits +1, Strength −2, Toughness −1 | Full dark sight, sleeps by day |
| Ox | Strength +3, Endurance +1, Agility −2, Wits −2 | Carries 50% more |
| Tortoise | Toughness +3, Will +1, Agility −3, Endurance −1 | Lifespan ×2 |
| Cat | Agility +2, Focus +1, Endurance −2, Presence −1 | Lands falls with no injury from one level |

A mod adds a stock with one more def. Perks come from a fixed list in code (dark sight, speed on a ground kind, carry factor, sleep pattern, diet, lifespan factor, fall safety, warning range), so a new stock reuses them without new code.

## Languages and names

Every people names its people, its places and the things it makes in its own tongue, so a name tells you who made or named it (Ryan). Today every name comes from one shared syllable table (`people.rs` `word`); this replaces it with one language per folk.

| Folk | How names sound | Examples of the feel |
|---|---|---|
| Men | A mix of English and German roots and compounds: given names and family names from both, town names from plain compounds | Aldric Hollowmere, Greta Steinhof, Brackford, Eichenwald |
| Elves | A made-up tongue of our own: soft, flowing, vowel-rich, long names with meaning | (invented, see rule below) |
| Dwarves | A made-up tongue of our own: hard consonants, short heavy syllables, clan names that are compounds of stone and craft | (invented) |
| Orcs | A made-up tongue of our own: blunt, guttural, short | (invented) |
| Wildblood | A made-up tongue per stock, close to the sounds of the animal kin | (invented) |
| Goblins | English, crude: some joking, some just rotten (lore below) | Fartbucket, Snotgrub, Ditchlicker, Rotgut |

- **Our own tongues, never borrowed.** Elvish, dwarvish, orcish and the wildblood tongues are invented for Ring Legends: their own sounds, word roots and rules, never taken from Tolkien, D&D, Warhammer or any other setting, and no names lifted from them (see the IP rules in 00).
- **Syluvel**, the best metal there is, has an elvish name: *sylu*, star, and *uvel*, steel. Men may call it palesteel.
- **Each tongue is real enough to mean something.** A small dictionary of roots (stone, river, star, iron, home, old, red...) with rules for putting them together, so "Silverwater" in Men's speech has an elvish and a dwarvish form, and a translation can be shown on hover. Names are built from roots, not random syllables.
- **What gets named in it.** People (given and family or clan names), settlements, realms, the things they make (artifacts, books, masterwork items), and later places on the map named by whoever lives nearest.
- **Goblins.** Names are new to goblins and mean little to them. The words Men called them by stuck and became their names, so goblin names are crude English: some meant as jokes, some plain insults. Warrens and goblin realms are named the same way. Kept crude, not hateful: no slurs, nothing about real-world groups.
- **Demons.** Demons are named in a dark tongue of their own, the speech of the underworld: harsh, old and heavy, nothing like goblin English. It is invented for Ring Legends like the other tongues. Tolkien's Black Speech is his; we take neither its name nor its words (Ryan asked for black speech; this is our own version of that idea).
- **Mixed families.** A child is named in the tongue of the people they take (see Mixed families); a family name passes on as it is.
- **Surnames.** Founders of a tongue each get their own surname while there are enough. A couple of the same tongue may give their children a hybrid (the first part of one surname and the ending of the other: Silverberg and Steinhof give Silverhof or Steinberg) or a surname new to them both. Otherwise the children take one parent's surname. Full siblings of one tongue share it. A surname that is not built from the tongue's roots (goblin names, old odd names) is passed on whole. A surname is only handed out if a woman and a man can each be given a first name that joins to it cleanly (see the blocked-terms list).
- **Determinism.** Names stay seeded as now, from the history seed.

## Mixed families

Children take their mother's or father's people (chosen at birth, half and half). There are no half-people. Wildblood children of one wildblood parent and one man are wildblood of the parent's stock half the time and men the other half.

## Look

People are drawn on 32 by 32 frames (see 06) from parts (head, hair, beard, ears, torso, arms, legs, tail) placed for each people and side, so one table of poses serves them all. Raiders and visitors use the same art.

| People | Sprite change from the base |
|---|---|
| Men | Base body, the widest range of skin and hair |
| Dwarves | Body 4 rows shorter and 2 columns wider, beards on most adults |
| Elves | Body 1 row taller and 1 column narrower, pointed ears |
| Orcs | Body 2 rows taller and 3 columns wider, green to grey skin, tusks |
| Goblins | Body 8 rows shorter, large ears, green to yellow skin |
| Wildblood | Base body with a head, ears and tail layer per stock, fur in the animal's colours |

Each person has a front, a back and a side drawing; the side one is mirrored for the other way. Everyone faces the way they last walked, or their work, their seat's table, a foe or someone near they talk with. The flat and slanted views pick the drawing by the map (walking up the screen shows the back); first person picks it by where the eye stands. This is view state only: nothing is saved or hashed. A person's strip of frames is drawn when first wanted and at most 1280 are kept, which holds a fort of 200 with guests and a raid from all three sides without drawing any twice.

### How a person looks

`sim::Looks::of` is the one source of a person's features, for the drawings and for the words of their page. It is worked out from the register (id, folk, sex, age, parents) each time; nothing is saved or hashed and no other random stream is touched.

- **From the family**: hair colour, eyes, skin, build, height, face, nose, baldness, a mark such as freckles or heavy brows, and the colour of the trim on their clothes come from the mother or the father, who have them from theirs, up to a few generations. Now and then a child strays from both, but never in eyes or skin.
- **Their own**: hair style, beard, a mole or a birthmark, and the main colour and cut of their clothes. Winter clothes are a longer, thicker coat in the same colours with fur at the collar, hem and cuffs.
- **From the body**: strong, weak, tough, frail, commanding and easy to overlook are the same attribute limits the words of `Mind::words` use, so a drawing and a description cannot disagree.
- **From life**: hair greys from about two thirds of old age on and ends white; some men go bald; each child an elf man has given an ear for costs the drawing an ear.

Worn helms, mail, greaves and shields are drawn in their material's colour, and the worst wound of each body part shows as blood, a burn, a bruise or a bandage. A feature too small for 32 pixels (nose, eye colour, freckles, mole, gap tooth) is left to the large drawing of the person's page; `CitizenLook::seen` drops it, so that people drawn alike share a strip.

The large drawing (`render/body/portrait.rs`) and the words of the page (`peoplelore.rs`) both start from the same `CitizenLook`. Every feature the words name changes the drawing, and a test walks every value of every feature for all folk to hold that (see 06, Citizen page).

## Playing a people

The embark picker (M4) offers any people with a civ in the generated world. Migrants come mostly from the player's own people, with others according to which civs are at peace with them. A colony can hold several peoples; moods track how each feels about the others, from history, not from a fixed table.

## Roadmap

| Milestone | Peoples work |
|---|---|
| M3 | Attributes on citizens, with all citizens as men. Attributes drive work speed, carry load and walk speed. A `People` def with only the men entry |
| M3 | Body size, lifespan, aging and death of old age |
| M4 | All five folk and the ten wildblood stocks as defs, sprites from the shared body sheet |
| M4 | Worldgen seeds civs from the peoples whose home biomes exist, history runs them, embark picks one |
| M5+ | Mixed colonies tuned: moods between peoples, migrants from allied civs |
