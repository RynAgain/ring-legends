# Auto fort director (M10)
Ryan 2026-12-21: the auto fort is "supposed to basically play the game and build/manage a fort automatically", not just defence. AUTOFORT.md gives the parts; this adds what decides what the colony should do next.

## Today (checked 2026-12-21)
- 11 parts (Layout, Dig, Mining, Zones, Jobs, Production, Food, Clothing, Bedroom quality, Housing, Machines), each fixing its own shortfall from the needs report. Nothing decides what the colony does next.
- Room sites come from the colony core (the citizens' average) in rings 6, 12, 20 and 30 over the 3 nearest levels. Dig goes down only when no level has 120 free wall tiles.
- No Defence part, though alert levels (Off, Ready, Fight; auto; shelter burrow), squads and mechanisms (doors, hatches, floodgates, bridges, levers, 3 traps) exist.

## Phases
One phase for the colony, read once a day (tick 5 of the day, before the first part), only while some part is on. At most one move a day.

| Phase | Aim | Layout rooms/day | Dig/day | Mining/day | Spare beds |
|---|---|---|---|---|---|
| Found | first beds, on the surface (every Favour reads Surface) | 1 | 1 | 3 | 2 |
| Settle | beds, food and drink for everyone | 1 | 1 | 3 | 2 |
| Grow | rooms ahead of migrants | 2 | 1 | 2 | 4 |
| Fortify | one way in, a shelter, an alert that raises itself | 1 | 1 | 3 (stone for walls) | 2 |
| Deep | settled and safe: dig down and spread | 2 | 2 | 2 | 3 |

The other parts keep their own caps. The director never changes a part's level, area or Favour; it only sets the caps above and the spare beds.

### Moves
| From | To | Rule |
|---|---|---|
| Found | Settle | people > 0 and no bed short (spare beds not counted) |
| Settle | Found | more than half the people have no bed |
| Settle | Grow | 3 days in Settle; food and drink each last 5 days or more (or no use yet) |
| Grow | Fortify | 3 days in Grow and one of: a raid or siege seen; wealth >= 4 x WAVE_WEALTH; 15 people |
| Fortify | Deep | 3 days in Fortify; at most one way down from the surface; a shelter burrow with tiles |
| Deep | Fortify | a raid or siege seen since Deep began; or a second way down is open |
| Grow, Fortify, Deep | Settle | food or drink has under 2 days left (at once, no wait) |

The phase, the day it began and the reason in words are saved and in the state hash. The Auto fort panel shows them.

## Favour
Where a kind of room goes: Surface (the surface level first), Dug-in (levels under it first) or Mixed (nearest the core, as before). Set per room kind: Bedrooms Dug-in, Dining halls Mixed, Workshops Surface (near the way in), Stores Mixed. The setting only orders the levels searched; the rings still grow outward on each level, nearest first. Levels the colony has dug count even before anyone stands on them. While the phase is Found everything reads Surface. If Bedrooms are Dug-in and the colony has no level under the surface, Dig opens one (stairs down) outside the 120-free-tiles rule. The player sets Favour with three buttons per room kind.

## Hospital
Layout plans the Hospital stamp (7 x 5, 6 beds in a Hospital zone) when the colony has no Hospital zone and someone needs care or it has 5 citizens or more. The wounded only rest and heal in a hospital bed, so without one they bleed out. It goes in the day's one room like beds, seats, bays and stores, waits 3 days like them, and is not a Needs panel fix.

## Housing advice
"N citizens have no bed" counts citizens with no bedroom past the dormitory beds, which nobody owns. Layout counts beds the same way, so the advice and the beds Layout plans agree; before, everyone in a dormitory was listed as having no bedroom and the line never went away.

## Food part farms
- Plots are counted only when they can grow now. A sunroot plot on frozen open ground, or a crop in the wrong light, does not count.
- The part farms when food runs under 10 days, or when a Kitchen or Brewery has under 10 sunroot and dimcap in store, however much else is stored (#6).
- In a frost (lakes iced over, or the day at or below -3 C) it plants no new sunroot.
- With no free roofed soil for dimcap, it digs a 3 by 3 soil cellar ("Farm cellar") nearest the core. Every tile must be a soil wall with rock or floor above it, and one tile must be seen and beside walked ground. It digs at most one cellar every 6 days.
- A brewery fills an empty barrel with each batch. When one with a standing order or queued brews has none free, barrels are queued at a carpenter, enough for that drink; barrels already made (full or not) and on order count, except those holding goods in a store (#221). They leave 40 wood for beds and doors unless drink is under 10 units or 10 days. With no carpenter, no wood, or only carpenters set by hand, it says so. Production does this when Food is off (#181).
- A brewery's standing order is on sunroot. With none in store and food for 10 days, it moves to the first other drink crop with 10 units in store, and back when sunroot returns. Brew never takes seeds. An order the player set is left alone. Production does this when Food is off (#185).

## Forge and smelter
- Layout gives the colony one of each starter bench: Carpenter, Stonecutter, Brewery, Kitchen, then a Forge and a Smelter once they are wanted. The Forge is wanted when picks or axes run short (one per miner and woodcutter) and there is metal or ore to make them from. The Smelter is wanted once there is a Forge, ore in stock and under 10 metal. Before, neither was ever planned, so picks and axes only ever came from the starting kit (#5).
- Production keeps picks and axes at a forge. One forge works one recipe at a time, so an idle forge (no orders, not hand-managed) is switched to axes when axes are the short tool; it was only ever asked for the recipe it already had, and the other tool was reported as "no forge".

## Ready for a fight (#65)
Readiness is ongoing work, not a lockdown step.
- Production keeps 3 spears, swords or war hammers between hands and floor. With no forge or no metal in stock they are wooden spears from the carpenter (2 wood each), so a few adults are armed early; once a forge and metal are at hand only metal ones count, and the forge is asked for metal spears. The same idle-bench switch as picks and axes applies, and "spears short, no carpenter" is advice when no bench can make them.
- Once a spear, sword or war hammer lies free and 4 able adults are about, Production forms a squad called Guard with a loadout of any weapon in the hand slot and the Off schedule (civilian work), puts up to 3 adults in it (hunters first), and sends it to fetch the arms (Equip). It tops the Guard up as members die and sends it again when new arms or members appear. Squads made by hand are never touched. Members already wearing a wooden spear keep it; new arms and new members take the best piece lying about.
- Arrows are only ordered once a bow exists (lying or worn) or there is an engine, not for any squad: a spear guard needs none.
- Traps, the gate and the hatch count towards readiness through their own parts; this one covers arms.
- The auto alert also sets the alert level, only while auto itself raised the alert and only if the player has not set a level. Against a raid or a wild giant that fights it sets Fight once a squad has 3 or more members who each hold a weapon. Against a great monster (megabeast, forgotten beast, demon) it sets Fight only for a full squad of 12 who each hold a weapon and wear armour. Otherwise the level stays Off and the Guard shelters with everyone else. Auto puts the level back to Off when it lifts the alert; a level the player sets by hand is never touched. At level Off a squad member held to the shelter does not go out to fight (#65).

## Furniture for rooms
Furniture a stamp or a room waits on (beds, chairs, tables, doors made at a bench) is ordered at an idle workshop that makes it from stock the colony has. A stamp placed without being a blueprint does this for its own area at once, leaving benches the player has set by hand alone. A room's page has a "Make missing furniture (N waiting)" button that does the same for that room and may use any idle bench. Items already free or on order count, so asking again orders nothing new, and furniture waiting on a dig is counted too (#32).

## Defence part
| Level | What it does |
|---|---|
| 1 Advise | "N ways in besides the main stair" (stairs and ramps down from the surface level, grouped where they touch); "No shelter"; "The alert does not raise itself" |
| 2 Plan | Sets the shelter burrow (a box of 17 x 17 on the dug-out level under the surface, else the surface) named Shelter and the auto alert at once, logged with Undo like L3. From Settle on it also queues the builds below for accepting (the walls only in Fortify or Deep) |
| 3 Auto | Does the same, and builds them, each logged and undoable |

What L3 builds (nothing while Found, one thing at a time, nothing twice). The gate and traps come from Settle on, because the first giants (dire wolf, cave bear) arrive before the colony fortifies; the walls wait for Fortify or Deep:
- Fortify and Deep only: walls across every extra way in, by a stamp (`stamp_plan.rs`, `place_stamp`) of wall tiles on the floor beside each stair. A way is closed only when the rest of its level stays joined to the main stair without it. A way with no walkable tile beside it, or one the Defence part closed and a wall now seals, no longer counts as a way in, so Fortify can move on to Deep. The way nearest the core is the main stair.
- A hatch on the main stair with a lever inside the shelter: the free shelter tile nearest the hatch on a walk that never crosses it (a corridor tile before a room tile at the same distance), so those shut in can pull it. Then a link from the lever to the hatch once both are built. With no such tile (no shelter, a shelter over the hatch, or nothing free) neither is planned yet. A hatch any lever drives is left as it is, wherever that lever stands. A hatch no lever drives, on the main stair or on any other stair down from the surface (one that was the main one before), gets a lever planned inside the shelter if none there is unused or waiting, one hatch at a time, the main stair's first.
- Up to 3 spike traps on free floor within 4 steps of the main stair.
- Metal first: when unreserved metal is in stock for the wall tiles, builders fetch only metal for them (the tiles are marked in `AutoFort.defence`). Otherwise stone or wood as for any wall. Metal walls cannot be dug by a siege.
- Bedrooms stay Dug-in by default.

- Giants. Traps and the shelter do most of the work; hunting is the backup. A wild giant that fights, within notice range of a citizen, raises the auto alert early. A shelter on open ground moves down to a dug-out level no walk from the surface reaches without a stair (animals never take stairs). Held citizens meet needs inside the shelter, leaving it for food or drink only when the need is critical. Once such a need is urgent the shelter's hatch opens, and the held may go out to pull its lever even when no great monster is about, or a gate shut by a giant would keep them in until they died of thirst. A party of able adults without a role (the giant's party size plus one) is set to hunting first; they go out after the giant and the rest shelter. When the giant is gone they stand down. Both are logged and undoable.
- Great monsters (a megabeast, a forgotten beast, a demon). The auto alert already raises when one is on the map. Its gate shuts by the rule for every auto alert gate, below. An urgent need no longer opens the gate while such a monster is about, only a critical one.
- Production marks up to 6 grown trees nearest the core when wood stock is under 40.

Saved data: `AutoFort.defence` (the ways closed and the wall tiles that want metal) is saved and in `state_hash`; `Command::MarkDefence` sets it.

## Sieges and digging
Set by the player: Siege digging Off, Level or Full, picked when founding or on the Storyteller page. The default follows the difficulty (Gentle Off, Standard Level, Harsh Full); a pick overrides it, and "follow storyteller" goes back. Saved and in `state_hash`.
- Off: a siege never digs; it tries ladders, then starves the colony.
- Level: diggers tunnel on their own level only.
- Full: diggers also dig down and up, slowly: a level step costs 4 times a sideways step (`LEVEL_COST`) and cuts a stair that a walker can use. The tunnel goes sideways toward the target first.
- In every mode metal walls and metal floors are never dug. Stone, block and wood walls dig as fast as rock. A colony cased in metal is not breached by digging (ladders and doors still apply).
- A tile with a mechanism, a site or a job on it is gone round (or dug past), never a dead end; the tunnel gives up only when no diggable tile is left.
- Rock a siege digs out (a tunnel tile, or a wall cut into a stair) drops one unit on the spot, as a miner's dig does (#30).

## How the director reads threats
- Sieges seen and raids seen are counted when a band first shows (a siege band, or a raid band that is not a sneak). The count is saved.
- Wealth (`World::wealth`) and people tell it the colony is worth defending before anything comes.
- The raid warning days (`under_raid`) already raise the alert through the auto alert; Defence only makes sure that is on and has a shelter.
- An alert raised by auto works the gates (`alert.rs` `work_hatches`, `gate.rs`). Each pass asks whether the hatches a lever drives should be shut, and the nearest free adult pulls what has to change. The threat is the ticks the soonest hostile the alarm answers needs to walk to a hatch (raiders of a seen band, great monsters, menacing giants); one with no way on foot, or a band still hidden, does not count. With no held citizen outside the shelter who can walk in, the gate shuts. With no threat on foot it stays open for them. Otherwise it stays open only while someone can walk in with 30 ticks to spare and the threat is further off than 30 ticks plus the time a pull takes. A shut gate opens again for those locked out only when one of them beats the threat by twice that room, so it does not flap; only a lever the player did not place is pulled for it. Babies, the jailed, those up a tree and those on an errand that leaves them outside are not waited for. When auto lifts the alert the levers are pulled again and the hatches open. A hand-raised alert leaves the levers to the player.
- Anyone shut off from food or drink, with or without an alert, has one adult (themselves if nobody there is free) pull a lever they can walk to that opens a door or hatch onto it, once the need is urgent (critical while a great monster is about). A lever that opens onto nothing they lack is left alone, so two shut gates in a row stay shut. A jailed citizen or a child never pulls. To lock someone in for good, put the lever where they cannot reach it. The alert keeps the gate open while anyone it holds, or anyone still on one of the shelter's levels, lacks what they need.

## Success tests
Measured by `crates/sim/tests/director.rs` (Full auto, 7 founders on a surface map, seed 3, migration off, 20000 ticks, half a year):
1. 0 deaths from hunger or thirst, and still 7 or more people. Met.
2. The phase leaves Found for Settle and reaches Grow. Met (Found, Settle, Grow; no raid or siege in the run, so no Fortify).
3. A shelter burrow with tiles exists and the auto alert is on. Met.
4. Defence L1 says "1 ways in besides the main stair" for a colony with two stairs down and "No shelter"; L2 and L3 set it at once and log it with an undo.
Not met or not measured yet:
- "N citizens in Y years": migration is off in the test, so growth is not measured.
- Beds: the test colony has no workshop or wood, so no bed gets furnished in a year (bedroom zones are made, beds are not). Found moves on once half the people have a bedroom zone.
- Only one way in after Fortify: now measured in the dug two-stair colony (`a_raid_in_a_colony_with_two_stairs_goes_to_fortify_then_walls_in_and_goes_deep`). The year-long run still has no raid, and no auto dig inside the hazard gap is asserted there.

## Open points for Ryan (answered 2026-12-21)
1. Sieges dig down and up, slowly: yes, as the Full siege digging setting (a player choice, by difficulty).
2. Built walls: stone and wood dig as fast as rock; metal never. Metal floors too.
3. A mechanism, site or job tile ending a tunnel was a bug: the diggers go round or dig past.
Still open: should Level also give up at once when the aim is on another level, rather than wander until its time limit?
