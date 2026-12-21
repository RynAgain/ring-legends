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

## Defence part
| Level | What it does |
|---|---|
| 1 Advise | "N ways in besides the main stair" (stairs and ramps down from the surface level, grouped where they touch); "No shelter"; "The alert does not raise itself" |
| 2 Plan | Queues a shelter burrow (a box of 17 x 17 on the dug-out level under the surface, else the surface) named Shelter, picks it, and turns the auto alert on |
| 3 Auto | Does the same at once, logged and undoable |
| (later) | Walls across the extra ways in, the main gate on a lever, a trap corridor behind it, then squads. Not built in M10. |

## How the director reads threats
- Sieges seen and raids seen are counted when a band first shows (a siege band, or a raid band that is not a sneak). The count is saved.
- Wealth (`World::wealth`) and people tell it the colony is worth defending before anything comes.
- The raid warning days (`under_raid`) already raise the alert through the auto alert; Defence only makes sure that is on and has a shelter.

## Success tests
Measured by `crates/sim/tests/director.rs` (Full auto, 7 founders on a surface map, seed 3, migration off, one year of 20000 ticks):
1. 0 deaths from hunger or thirst, and still 7 or more people. Met.
2. The phase leaves Found for Settle and reaches Grow. Met (Found, Settle, Grow; no raid or siege in the run, so no Fortify).
3. A shelter burrow with tiles exists and the auto alert is on. Met.
4. Defence L1 says "1 ways in besides the main stair" for a colony with two stairs down and "No shelter"; L2 queues the shelter for accepting; L3 sets it and logs it with an undo.
Not met or not measured yet:
- "N citizens in Y years": migration is off in the test, so growth is not measured.
- Beds: the test colony has no workshop or wood, so no bed gets furnished in a year (bedroom zones are made, beds are not). Found moves on once half the people have a bedroom zone.
- Only one way in after Fortify, and no auto dig inside the hazard gap: the rules exist (Defence advice, `near_hazard` in Dig and Mining) but the run has no raid to force Fortify, so they are not asserted.

## Open points for Ryan (siege.rs not changed)
Facts as they are today, in world/siege.rs:
1. A siege digs only on its own level (dig_step offsets z by 0). Should sieges dig down, slowly?
2. It digs built walls as fast as rock. Should a built wall take longer?
3. It gives up a tunnel when a mechanism, site or job tile blocks both straight steps. Is a mechanism stopping a tunnel intended, or a bug?
4. Then it tries ladders: they need a 2-level wall beside camp ground and a ledge joined to the colony.
5. Then it camps and starves the colony (20 days), then the siege ends.
Defence L3 walls and gates depend on the answers to 1 to 3.
