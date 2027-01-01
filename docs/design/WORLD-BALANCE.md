# World balance: beasts, warrens, borders, watch graph

Status: design note (Stage A). Numbers come from `cargo run --release -p tools --bin balance -- [seeds] [years]`.

## Measured baseline (3 seeds, 250 years)

Goblins at year 250 (year 0 in brackets):

| size | goblins by seed | camps standing |
|------|-----------------|----------------|
| 65   | 518 / 453 / 225 (62 / 42 / 21) | 1-4 |
| 129  | 648 / 657 / 833 (104-124)      | 2-8 |
| 257  | 1001 / 1231 / 1240 (124)       | 4-12 |

Goblins grow 3-10x and are the largest folk in nearly every world. Cause: warren
breeding 1.2 x 8 children per family, camps founded when a warren holds more than 50,
no demon death anywhere in history, and hunts stop once a warren has under 36 adults.
Beasts: 1-2 at size 65, 6 at sizes 129 and 257; all on the surface; none ever slain.

## Plan

- **A. Beasts**: each beast gets a layer (0 surface, 1.. cavern). Most are caged in
  caverns (layer 1 or 2); a handful (1 / 2 / 2 by size) stay on the surface. Caged
  beasts do not ravage or come. Digging into the cavern layer near their lair
  (colony `cavern_opened`) frees one; deep digging in a fort wakes the one under it.
- **B. Warrens**: no peace, treaty or standing gain with a warren realm while its demon
  king lives. When the demon dies, every goblin whose line came from that warren
  stops having children wherever they live. Hunts may finish a warren off. Breeding
  and camp growth are lowered so goblins stop outgrowing everyone.
- **C. Borders**: `Atlas.territory` gives each cell an owning realm, claimed around
  towns, regrown yearly, and taken in war. Included in `map_stamp`; the watch map draws it.
- **D. Watch graph**: per-folk population by year drawn under the map.

## Depth note

DF defaults to about 50 land and 15 sky z-levels. The embark `DEPTH` in game
`main.rs` is 2 chunks = 32 levels; it is not changed here. Caverns at layer 2 or deeper
are reachable only by embarks whose site generates that cavern layer (ground.rs
CAVERN_DEPTH); shallower embarks release a beast only through the first cavern.

## After (Stage B, 5 seeds, 250 years, `balance` tool)

| size | goblins at year 250 by seed | beasts (total / above ground) |
|------|-----------------------------|-------------------------------|
| 65   | 132 / 47 / 132 / 232 / 31   | 4 / 1 |
| 129  | 188 / 136 / 130 / 346 / 547 | 8 / 2 |
| 257  | 396 / 760 / 776 / 721 / 733 | 12 / 3 |

Goblin growth is 0.8x of the old warren breeding rate; hunts spare 24 and
kill a demon only when the warren loses decisively with its seat (else 8%).
A demon's death stills that warren's line everywhere (`Register.stilled`,
`Person.warren`). Warrens stay hostile; hunts can leave a realm with no
people. Bound beasts sit at cavern layer 2 or 3 (`Megabeast.layer`, 0 is
surface) and come out when `cavern_opened(layer)` (from `World::cavern_of`)
reaches layer-1 within BEAST_REACH. Territory reach: town 3, warren 2,
camp 1, +1 per 10 adults, held in `Atlas.territory` and stamped.

## Beasts by the hundred (issues 55 and 56)

A world holds 200, 240 or 320 megabeasts (sizes 65, 129, 257). One in ten wakes on the
surface (20, 24, 32); the rest lie bound at cavern layer 2 or 3, each in its own region
(2 apart; surface lairs 3 apart and 5 from a town). Names run out after 12, so later
beasts take goblin-tongue names. Slots draw a kind with room for a lair, trying the next
kind if there is none, so a world always reaches its count.

- **Roaming**: each year a beast that is loose (born on the surface, or freed) moves
  with odds 1 in 2, up to 3 regions along each axis, over land and not within 2 regions
  of a settlement or onto another beast's ground. Its lair is its current region, so a
  beast ravages and comes to the colony from where it has wandered by the end of
  history. Own draw (`roam_beasts`, tag 67), no deed written. Play does not move beasts.
- **Breaking into caverns**: each year a town of history breaks into a cavern with odds
  3 in 100 (about three a century), picking at random among towns with a bound beast in
  reach (`BEAST_REACH`, 20) that the dig's depth (layer 1 or 2) frees. The nearest such
  beast is freed (`Megabeast.freed`, `Happened::CavernBroken`), one to a break-in
  (`break_into_caverns`, tag 68; none while 45 roam). The colony's own first dig into
  a cavern layer also frees only the nearest beast (`beast_freed_at`), where it used
  to free every one in reach, which would be dozens at this density.
- A world at year 250 has 25 to 50 beasts above ground (20 to 32 born there plus about
  8 freed); a 500-year history stops freeing at 45 roaming.
- Beasts that are loose ravage a nearby town as before, so a world sees far more
  ravages (see the numbers in the issue 55 commit).

## The blessing of the First Star (issue 236)

While an elven ruler holds the First Star, full elves no longer fall ill (they already did not age). People alive at year 250 over 30 seeds, size 129, world generation only:

| folk | before | after |
|------|--------|-------|
| Men | 15646 | 15250 |
| Elves | 12386 | 13097 |
| Half-elves | 2427 | 2182 |
| Dwarves | 9280 | 9300 |
| Orcs | 9560 | 9909 |
| Goblins | 7619 | 9603 |
| Wildbloods (hare, boar, stag) | 9134 | 9039 |
| Worlds with the blessing unbroken | 29 of 30 | 30 of 30 |

Elves gain about 6% and crowd nobody out. Every world's history is redrawn by the change, so the other rows move by chance as well.


On 30 other seeds (101 to 130) goblins are 7436 without the blessing and 7475 with it, so the goblin rise above is chance.

## The rings of the elements (issue 237)

Same 30 seeds and settings. People alive at year 250:

| folk | before | after |
|------|--------|-------|
| Men | 15250 | 15342 |
| Elves | 13097 | 13023 |
| Half-elves | 2182 | 2160 |
| Dwarves | 9300 | 9286 |
| Orcs | 9909 | 9836 |
| Goblins | 9603 | 9412 |
| Wildbloods | 9039 | 9087 |
| Worlds with the blessing unbroken | 30 of 30 | 27 of 30 |

Rings, all 30 worlds together: 154 made, 152 held at year 250, 2 without an heir, 30 handed down, 1 taken up by an adopted orphan, 9 looted in battle (chance 0.5), none won back. The First Star was looted 4 times, which ended the blessing in 3 worlds; it came back in 1. A party of 7 drawn for a colony carries a ring 2 times in 100, and never more than 2.
