# Artifacts and magic

Magic is rare, learned, predictable and costly. It flavours the world and gives late-game goals, but the colony loop stays the main game (see 00).

Status: built (M9). Aptitude, Arcane as the tenth skill slot, four schools and their foundations, 20 spells (5 per school) with cost and risk shown before casting, learning from an idle gifted teacher within 3 tiles or an arcane book, a ley charge pool shared by casters, strain with injury risk, corruption and Wardings cures, forging tiers 1 to 4 with 12 traits and rings and amulets, lore artifacts as items (unidentified until studied in a library, legend growth capped by material tier), strange moods, the First Star as an item (worn, skill lift and lock, decline, recovery, longing, theft, ring in the wider world), Keepers, master wizards and their order, curses and Rot thralls with faction opinion of casters. Not built: towers, wizards' apprentices and magic limbs, cursed history figures and raiders, werebeast and vampire day-night behaviour. Spells all centre on the caster (no targeting). Hunting needs no weapon.

## Design rules

1. **Learned, never random.** Nobody wakes up a wizard. Magic comes from skill plus study: a teacher or an arcane book.
2. **Hard to spread.** Unlike DF necromancy, where one tower's secret could fill a world with undead, magic here spreads slowly and stays scarce (see "Spread limits").
3. **Costs you can see.** Every spell and magic craft shows its cost and risk before you order it. No surprise curses from hidden rolls.
4. **Material sets the ceiling.** An item can only hold as much magic as its material allows. A magic wooden ring will never do much.

## Who can use magic

A citizen needs all three:

| Requirement | Detail |
|---|---|
| Aptitude | A rare trait (about 1 in 30 people), visible on the citizen sheet. Without it, nobody can cast, at any skill |
| Foundation skill | Each school requires a base skill at a threshold, e.g. Embers needs Smithing 10, Wardings needs Masonry or Scholarship 10 |
| Source of knowledge | A teacher who knows the spell, or an arcane book in a language the reader knows (see 04) |

Reading is slow, and teaching is slower but has no risk of drift. Arcane skill rises with practice, like any other skill.

## Spread limits

- Arcane books are rare in worldgen and slow to copy. Only someone with the arcane skill can copy one, and a bad copy fails rather than producing a "wrong spell".
- Aptitude cannot be taught.
- Every caster draws on local charge (ley sites, charged materials). More casters in one place means less for each.
- Factions notice. Many casters or a dark school (Rot) shifts how neighbours treat you. That pressure comes from the world, not from a random event.

## Towers

Wizards write arcane books. A wizard with the arcane skill writes the spells they know into books over the years, and their apprentices copy them, so a tower is the main source of magical knowledge in the world. Books leave towers with apprentices, by gift or trade, and by theft or raids, so knowledge spreads along the roads people walk, slowly (see Spread limits). A book lost when a tower falls can be found later in its ruins.

Wizards and dark wizards live in towers, sites on the world map like towns and warrens (14). A tower has one named wizard from the register, and sometimes apprentices. A wizard studies one school. A dark wizard studies the Rot, and their neighbours treat them as the Spread limits say. A tower is not a faction: it stands alone, or serves a faction whose ruler it is close to. Arcane books are kept in towers, so a tower is where a colony goes to learn magic, by sending a citizen as an apprentice or bringing a book home. Towers come in a phase after the first playtest (14, Later).

## Schools (v1)

All original, defined in defs.

| School | Theme | Foundation skill | Example uses |
|---|---|---|---|
| Embers | Heat, the forge | Smithing | Fuel-free furnaces, tempering magic metals, fire wards |
| Deepstone | Earth | Mining or Masonry | Sensing veins, shaping stone, stabilising caverns |
| Wardings | Protection, binding | Scholarship or Masonry | Warded gates, binding artifacts, resisting the Rot |
| Rot | Decay, the dead | Medicine | Raising thralls, preserving bodies. High corruption, factions hate it |

## Casting cost

- **Charge** from a ley site or a charged focus item, which can also be a magic item made of a fine gem or of demon ash (+10).
- **Strain** builds on the caster per cast and fades with rest. The UI shows the strain bar and the injury risk at the current level, so every risk is a known number. A strain injury is a bruise that never bleeds; a caster it kills is logged as `Death::Strained` ("ley strain"), and a beating in justice (a tantrum with nothing to smash) as `Death::Beaten` ("a beating"), not as `Bled`. Neither starts the director's recovery window, which only `Death::Slain` does. Save version 61.
- **Corruption** comes only from dark schools and heavy strain. It is slow, visible and partly curable through Wardings.
- **The rot** is corruption of 30 or more, shown as "sickened by corruption" and then "wasting from corruption". A citizen with it is sick, except the undead, who only rot away. The sick go to a free hospital bed in a Hospital zone before any bedroom or dormitory, like the hurt, and lie there while sick. A doctor (the Doctor flag, Medicine labor) walks to them and treats them where they lie: each treatment takes 10 off their corruption and one unit of medicine from the stores, or 2 with none. Medicine is a good the kitchen boils from 3 berries or 3 dimcap (one unit each); the doctor takes it from any stockpile with no hauling trip. The cured go back to work; with no doctor the sick keep their bed, and with no hospital they sleep in their own.
- **Healing** is the Bind and Mend spells, and how much they do is the caster's arcane level. A spell reaches injuries of severity 2 plus one per 5 levels (all of them from level 15), and a mend takes off one point plus one per 10 levels, so a beginner eases light wounds and only an adept binds or closes grave ones. A wizard who knows such a spell, is idle, and has no raider in sight walks to the nearest wounded citizen it can help (itself too) and casts it, taking one tick less per level (down to half the time at level 10). The marked doctors work as before.
- Big workings (ward a whole gate, wake a ley site) are multi-day group jobs with a material bill.

## Forging magic items

Only a citizen with **both** a high craft skill (Smithing, Jewelcrafting, Carving...) **and** arcane skill can forge one. Such people are rare, so magic items are rare.

### Wearing magic items

A citizen can put on a magic ring or amulet that lies free (`Command::WearMagic`; `RemoveMagic` sets it down where they stand). They wear up to two rings and one amulet, besides the First Star. The item leaves the ground while worn, and drops where the wearer stands if they die, leave, or lose it to the same routes that drop the First Star. Each trait works at the item's power while it is worn, and the powers of all worn items add up (`world/charms.rs`):

| Trait | What it changes |
|---|---|
| Smithing, Mining, Building | that skill's level, +power (never past the top level) |
| Fighting | fighting level at the blow, +power |
| Cold ward | the cold thought of snow is not felt |
| Fire ward | each step standing in flames is turned aside power times in 4 |
| Rot ward | corruption taken is lessened by power |
| Cheer | mood, +power while worn |
| Strain relief | stress eased 2 x power more at each mood look |
| Swiftness | each step takes a tick less, power times in 4 |
| Warding | a quarter less of the extra work time a curse or corruption costs, per point |
| Carrying | nothing: hauling loads are one constant for every hauler, so there is no number to change |

Remaking an item's magic (re-forging by a feat) reaches the wearer at once. The citizen card's Magic tab does it: "Take off" for each item worn, and "Wear" for the six free rings and amulets nearest the citizen, each with its traits underneath; with two rings or an amulet already worn, a note says to take one off first. No job puts magic on by itself yet.

Plain rings and amulets (#218, see 03) are goods for show. They have their own item kinds (`ItemKind::PlainRing`, `PlainAmulet`, `Crown`), names and pictures, take no magic slot, and no forging, spell or charge can use them. In lists the magic ones are always named "magic ring" and "magic amulet".

### Material tiers

| Tier | Materials (examples) | Max power |
|---|---|---|
| 1 | Wood, bone, copper | One weak passive (+small skill or resistance) |
| 2 | Silver, bronze, common gems | One passive |
| 3 | Gold, fine steel, flawless gems, demon ash | Two passives |
| 4 | Star-iron, deep crystal (from ley sites or meteor falls) | Passives plus one active power |
| 5 | Mythic materials found only through history (a fallen titan's heart-stone, ...) | Legendary effects |

**Power = min(material tier, craft skill tier, arcane skill tier).** The tooltip shows which of the three is holding an item back.

### Legend growth

An artifact keeps its own event history: wielders, battles, named kills, theft, loss and recovery, books written about it. Legend can awaken extra traits, but only up to the material's ceiling. A tier 2 silver ring with a famous history becomes famous, not godlike.

### Strange moods

A master craftsman may fall into a strange mood and ask for material. Any work can be made of anything: stone, metal, gem, wood, cloth or hide, never food, seed or ore. The colony gives the most valuable free material (syluvel before gold before tin before stone, by the goods value table), and the work is made of that exact material, so its value and magic ceiling follow it. The maker's skill sets its quality: a master of the top tier (skill 16) makes a masterwork, one below it superior work, and the quality also sets its value and magic. With nothing free the mood passes after six days.

### Identification

An artifact's full nature is hidden until an arcane citizen studies it or someone reads a book about it.

## The First Star

Every world begins with exactly one ancient ring called **the First Star**. At the start of history it is held by the **First Elven King**, the ruler of the first elf realm (15, Rulers). It stays with him until something in history changes that: his death, a theft, a loss, or giving it away. From then on, history decides who holds it and where it is at embark. If he dies and his realm still holds the ring, it passes to the next ruler of that realm (Ryan). A world with no elves has no First Elven King, and history alone places the ring. Status: built as a holder field only (`Register.ring`, no item yet); `RingPassed` is recorded when the holder dies and a successor is seated.

| Property | Rule |
|---|---|
| Indestructible | Immune to fire, magma, crushing, magic and decay. It can be lost, buried or hidden, never destroyed |
| Power | While worn, raises the wearer's best skill that is not already at maximum (judged the moment they first put it on) to the maximum. If their best skill is already maxed, the next best one is chosen. That skill is locked for that wearer, even if they take it off and wear it again later |
| Untouched wearers | If every skill the wearer has is already at maximum, the ring has nothing to offer them and no hold on them: no skill boost, no decline, no longing. They can wear it or put it down freely |
| Cost | Mental health declines the longer it is worn (below) |
| Pull on the world | Factions who know where it is want it. Its location is a high-value history fact, so books and rumours about it matter |

### The wearer's decline

Worn time accumulates and never fully resets.

| Worn time | Effect |
|---|---|
| Weeks | Small mood bonus, pride. Possessive of the ring |
| Months | Refuses to remove it. Distrust of anyone who comes near. Stress builds faster |
| Years | Paranoia, withdrawal from friends. Removing the ring forcibly causes a breakdown |
| Decades | The wearer's personality has been replaced by their attachment to the ring. Their worn time also lengthens their life, so the ring keeps them |

Taking the ring off is possible early and gets harder over time.

### The blessing of the First Star

The First Star's brightness is the life and the divine blessing of the elves. While the ruler of an elven realm holds it, no full elf falls ill or dies of illness or old age, in the world's history and in the colony (`Register::keeps_from_sickness`, the one check for both). Any elven realm's ruler counts. Half-elves are not kept, and elves can still die any other way: wounds, hunger, fire, the ring's own corruption and the rest.

In history, illness is the early death of a grown person in the yearly pass. In a colony the one sickness is the rot: a kept elf takes no corruption and sheds what they had the next day, so an elf already sick when the blessing returns is well at once. A curse that never lifts (the undead, vampires, necromancers) is not a sickness and runs its course.

The heir takes the ring the same day the ruler dies, and a holder who died this year still counts, so there is no gap in which the elves go unkept. The blessing ends when the ring is lost, in the colony's hands, held by someone who rules no elven realm, or its dead holder has no heir for a year. The history writes it once when the blessing is lost and once when it comes back, naming who held the ring and who has it now, and the colony's news says it too when it happens in play (`Register::weigh_star`).

### Lesser rings of the elements

The rings of the elements are a list that grows (`Register.rings`, `lesser.rs`, run with the succession). Each is of fire, water, earth or air, holds two of the twelve artifact traits at tier 3 rolled when it is made, and has no name of its own: "the ring of fire made for X".

- **Made** for every living child, elf or half-elf, of a living ruler of an elven realm: at birth, or, for children born before, in the year the parent is crowned. A child's ring is kept for them; it wakes (can be brought and worn) once they are grown.
- **Handed down** by one rule (`inherit.rs`, meant for thrones too): the eldest child who holds no ring; else brothers and sisters, their children, parents, cousins; else, after 10 years, an elven orphan is adopted, or, with none, another elf's house is raised to nobility.
- **Looted** in battle: a holder who falls on the losing side loses the ring to the winners' ruler at even odds (`LOOT_ODDS`), and the realm may win it back the same way. The First Star goes by the same rule.
- **In the colony**: a grown holder who joins brings it as a gold magic ring item; a child born or living there brings theirs when they come of age. Death, thieves and trade then treat it as any magic ring; history leaves it where it is.

Every ring has a legends page with its history, linked from its holder's page. Saves of version 102 and older had four single rings; they load as the first rings of the list. Living children of elven rulers without one get theirs at the next pass.

### Keepers

An untouched wearer is a **Keeper**: the one kind of person the ring cannot corrupt. They are extremely rare, because maxing every skill takes a lifetime, and worldgen may produce none at all.

**Temperament: not aggressive.**
- A Keeper never starts a fight, joins a war or hunts anyone down. They defend themselves and the people near them as anyone would, with their own skills, which are all at the maximum.
- A Keeper has no special protection. They can be beaten, robbed or killed, so the ring is safe with them only as long as they are.

**In history and play:**
- Keepers are natural guardians of the First Star, because it has no hold on them and they never want to use it.
- Factions who want the ring may send thieves, envoys or tricksters, or simply an army.
- A Keeper who dies leaves the ring wherever they fell, which usually starts a scramble.

**Keepers write.** A Keeper has a strong urge to write books (see 04), and what comes out is unpredictable:
- Sometimes **magical**: an arcane book teaching spells from a school the Keeper has mastered. These are among the rarest books in the world.
- Sometimes **banal**: a long treatise on the right way to stack firewood, a list of every bird seen from the porch, a book of mediocre songs. Real books with almost no value, except to collectors and historians.
- Sometimes in between: a history of what they have seen, including the people who came for the ring.

The mix is weighted by the Keeper's skills and recent events, so it is driven by the sim, not pure chance. A scholar can never tell which kind a Keeper's book is from the title, so every one is worth reading.

### Master wizards

A **master wizard** is a member of the order of master wizards. Meeting the requirements is not enough: a wizard becomes a master wizard only when an existing master wizard names them one, and only once their arcane skill is at the maximum. So a wizard at the maximum who is never named stays a wizard. Worldgen founds the order with its first few master wizards, and history decides who names whom after that. The order cannot die out. If the last master wizard dies, the living wizard with the highest arcane skill becomes a master wizard the same day and founds a new order (the oldest of them if several share that skill). If no wizard is alive, the first person whose arcane skill rises above zero founds it. A new order keeps no ties to the old one, which history records as a founding. The First Star has no power over a master wizard's mind: no decline, no longing, no breakdown when it is taken off. Unlike a Keeper, a master wizard still gets the ring's skill boost, so a master wizard holding the ring is a real power that factions fear and want to stop. Master wizards are very rare: the arcane skill needs aptitude, a foundation skill, a source of knowledge and a lifetime of practice, and then a master wizard must choose them.

### Recovery

- After removal, the decline reverses slowly, at a fraction of the rate it built up. Rest, friends and Wardings speed it up.
- Recovery is partial. The deeper the wearer fell, the more of the damage stays.
- The **longing** never fully goes away. Former wearers keep thoughts about the ring that can flare into stress or theft attempts, which is how the ring changes hands in history.

This is the trade-off: a master smith or general today, a broken person later.

### Why it works for emergent stories

The First Star links worldgen history, books, factions and a single citizen's mind. Wars over it, scholars tracing it, and a once-great wearer falling apart all come out of the simulation, never a script.

## v1 scope

- Aptitude, 4 schools, 5 spells each, strain, one corruption path (Rot).
- Magic item forging with tiers 1 to 4, 12 traits.
- The First Star with the full decline curve.
- Ley lines and sites of power in worldgen.
