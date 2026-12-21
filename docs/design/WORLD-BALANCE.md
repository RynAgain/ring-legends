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
