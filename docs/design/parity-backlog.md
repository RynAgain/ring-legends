# Parity backlog

DF features triaged out of the main parity table (see [10-df-parity.md](10-df-parity.md), "How parity is tracked").

## Flavour (later, mostly data)

| Feature | Source sweep | Notes |
|---|---|---|
| Vermin catcher's workshop and vermin pets | M1-M2 | |
| Gem and glass windows as decoration | M1-M2 | Data on the window construction |
| Wood furnace (charcoal and ash) as a separate building | M1-M2 | Could be a recipe on the kiln |
| Dirt vs paved roads | M1-M2 | One road construction with material |
| Booze cooking (cooking with drinks as ingredients) | M1-M2 | A recipe flag |
| Coins and minting | M1-M2 | Only if the economy uses currency (M5) |
| Toggle engravings, engraving fortifications | M1-M2 | |
| Sand and clay collection as separate zones | M1-M2 | May merge into one "gather material" zone |

## Skip on purpose

| DF behaviour | Why we skip it |
|---|---|
| Constructions built last-ordered first, sealing builders in | Replaced by dependency-ordered building |
| Workers picking the next designated tile by straight-line distance, ignoring path length | We pick by real path distance |
| Manager noble required before work orders can be used | Standing orders work from day one |
| Seeds cooked by default, wiping out a crop | Seeds are protected by default |
| Hunting through menus to find why a workshop is idle | Every stall explains itself (see 06) |
| Hidden cave-in risk | Support overlay before digging |
