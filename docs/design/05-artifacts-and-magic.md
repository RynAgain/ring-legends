# Artifacts and magic

Magic is rare, learned, predictable and costly. It flavours the world and gives late-game goals, but the colony loop stays the main game (see 00).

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
| Foundation skill | Each school requires a base skill at a threshold, e.g. Embers needs Smithing 8, Wardings needs Masonry or Scholarship 8 |
| Source of knowledge | A teacher who knows the spell, or an arcane book in a language the reader knows (see 04) |

Reading is slow, and teaching is slower but has no risk of drift. Arcane skill rises with practice, like any other skill.

## Spread limits

- Arcane books are rare in worldgen and slow to copy. Only someone with the arcane skill can copy one, and a bad copy fails rather than producing a "wrong spell".
- Aptitude cannot be taught.
- Every caster draws on local charge (ley sites, charged materials). More casters in one place means less for each.
- Factions notice. Many casters or a dark school (Rot) shifts how neighbours treat you. That pressure comes from the world, not from a random event.

## Towers

Wizards write arcane books. A wizard with the arcane skill writes the spells they know into books over the years, and their apprentices copy them, so a tower is the main source of magical knowledge in the world. Books leave towers with apprentices, by gift or trade, and by theft or raids, so knowledge spreads along the roads people walk, slowly (see Spread limits). A book lost when a tower falls can be found later in its ruins.

Wizards and dark wizards live in towers, sites on the world map like towns and warrens (14). A tower has one named wizard from the register, and sometimes apprentices. A wizard studies one school. A dark wizard studies the Rot, and their neighbours treat them as the Spread limits say. A tower is not a faction: it stands alone, or serves a faction whose ruler it is close to. Arcane books are kept in towers, so a tower is where a colony goes to learn magic, by sending a citizen as an apprentice or bringing a book home. Towers come after raids in the playability path (14, step 8b).

## Schools (v1)

All original, defined in defs.

| School | Theme | Foundation skill | Example uses |
|---|---|---|---|
| Embers | Heat, the forge | Smithing | Fuel-free furnaces, tempering magic metals, fire wards |
| Deepstone | Earth | Mining or Masonry | Sensing veins, shaping stone, stabilising caverns |
| Wardings | Protection, binding | Scholarship or Masonry | Warded gates, binding artifacts, resisting the Rot |
| Rot | Decay, the dead | Medicine | Raising thralls, preserving bodies. High corruption, factions hate it |

## Casting cost

- **Charge** from a ley site or a charged focus item.
- **Strain** builds on the caster per cast and fades with rest. The UI shows the strain bar and the injury risk at the current level, so every risk is a known number.
- **Corruption** comes only from dark schools and heavy strain. It is slow, visible and partly curable through Wardings.
- Big workings (ward a whole gate, wake a ley site) are multi-day group jobs with a material bill.

## Forging magic items

Only a citizen with **both** a high craft skill (Smithing, Jewelcrafting, Carving...) **and** arcane skill can forge one. Such people are rare, so magic items are rare.

### Material tiers

| Tier | Materials (examples) | Max power |
|---|---|---|
| 1 | Wood, bone, copper | One weak passive (+small skill or resistance) |
| 2 | Silver, bronze, common gems | One passive |
| 3 | Gold, fine steel, flawless gems | Two passives |
| 4 | Star-iron, deep crystal (from ley sites or meteor falls) | Passives plus one active power |
| 5 | Mythic materials found only through history (a fallen titan's heart-stone, ...) | Legendary effects |

**Power = min(material tier, craft skill tier, arcane skill tier).** The tooltip shows which of the three is holding an item back.

### Legend growth

An artifact keeps its own event history: wielders, battles, named kills, theft, loss and recovery, books written about it. Legend can awaken extra traits, but only up to the material's ceiling. A tier 2 silver ring with a famous history becomes famous, not godlike.

### Identification

An artifact's full nature is hidden until an arcane citizen studies it or someone reads a book about it.

## The One

Every world begins with exactly one ancient ring called **The One**. At the start of history it is held by the **First Elven King**, the ruler of the first elf realm (15, Rulers). It stays with him until something in history changes that: his death, a theft, a loss, or giving it away. From then on, history decides who holds it and where it is at embark. A world with no elves has no First Elven King, and history alone places the ring.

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

### Keepers

An untouched wearer is a **Keeper**: the one kind of person the ring cannot corrupt. They are extremely rare, because maxing every skill takes a lifetime, and worldgen may produce none at all.

**Temperament: not aggressive, not passive.**
- A Keeper never starts a fight, joins a war or hunts anyone down.
- A Keeper does not stand by either. When someone attacks the Keeper, or attacks people near them, the attacker is **cast away**: moved instantly to a random safe tile somewhere else in the world. They are unharmed but far from home, and the event is recorded in history.
- Cast-away creatures must find their own way back. A goblin raiding party scattered across the world can become wandering bands, settlers in strange lands or new grudges, all of it emergent.

**Rules that keep it fair:**
- Casting away only answers violence. Theft by stealth, lies and politics still work on a Keeper, so the ring can still be taken from one.
- It only protects the Keeper and the people within sight of them. It is not a shield over a whole settlement.
- It only works on attackers **no bigger than the Keeper**. A goblin or a soldier can be cast away. A troll, a dragon or a siege engine cannot, so large threats are a real danger to a Keeper.
- It has no cooldown and no cost. That is what makes Keepers legendary, so their rarity is the limit.

**In history and play:**
- Keepers are natural guardians of The One. Factions who want the ring send thieves, envoys or tricksters, never armies, once they learn armies fail.
- Books and rumours about a Keeper record the strange disappearances, so scholars can work out what happened to a lost raid.
- If a Keeper lives in or near your settlement, raiders who know about them stay away, but raiders who don't may vanish mid-attack.
- A Keeper who dies leaves the ring wherever they fell, which usually starts a scramble.

**Keepers write.** A Keeper has a strong urge to write books (see 04), and what comes out is unpredictable:
- Sometimes **magical**: an arcane book teaching spells from a school the Keeper has mastered. These are among the rarest books in the world.
- Sometimes **banal**: a long treatise on the right way to stack firewood, a list of every bird seen from the porch, a book of mediocre songs. Real books with almost no value, except to collectors and historians.
- Sometimes in between: a history of what they have seen, including the attackers they cast away.

The mix is weighted by the Keeper's skills and recent events, so it is driven by the sim, not pure chance. A scholar can never tell which kind a Keeper's book is from the title, so every one is worth reading.

### Master wizards

A **master wizard** is a wizard whose arcane skill is at the maximum. The One has no power over a master wizard's mind: no decline, no longing, no breakdown when it is taken off. Unlike a Keeper, a master wizard still gets the ring's skill boost, and has no casting away, so a master wizard holding the ring is a real power that factions fear and want to stop. Master wizards are very rare, since the arcane skill needs aptitude, a foundation skill, a source of knowledge and a lifetime of practice.

### Recovery

- After removal, the decline reverses slowly, at a fraction of the rate it built up. Rest, friends and Wardings speed it up.
- Recovery is partial. The deeper the wearer fell, the more of the damage stays.
- The **longing** never fully goes away. Former wearers keep thoughts about the ring that can flare into stress or theft attempts, which is how the ring changes hands in history.

This is the trade-off: a master smith or general today, a broken person later.

### Why it works for emergent stories

The One links worldgen history, books, factions and a single citizen's mind. Wars over it, scholars tracing it, and a once-great wearer falling apart all come out of the simulation, never a script.

## v1 scope

- Aptitude, 4 schools, 5 spells each, strain, one corruption path (Rot).
- Magic item forging with tiers 1 to 4, 12 traits.
- The One with the full decline curve.
- Ley lines and sites of power in worldgen.
