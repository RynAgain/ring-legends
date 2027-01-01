# Colony simulation

## Citizens

- **Body:** parts with tissues and materials, wounds, pain and bleeding. As deep as DF, but shown as a readable paper-doll.
- **Prosthetics:** DF stops at crutches. Here, lost limbs can be replaced. A prosthetic is a crafted item with a material and quality, fitted by a doctor in surgery.
  - Wooden pegs and hooks are cheap and restore some movement or grip.
  - Metal limbs from a skilled smith or mechanic restore more. Quality sets how much, and a masterwork hand can match a real one for most work.
  - Magic limbs follow the forging rules in 05, so they need a smith-mage and a strong enough material. A tier 4 star-iron arm might be stronger than the original.
  - Citizens have thoughts about their prosthetic (proud of a fine one, ashamed of a crude one). Prosthetics wear, can break in combat, and keep their own history like any item.
- **Mind:** personality traits, values, relationships, memories (tied to real events), and mood from recent thoughts. Every mood modifier is listed with its source.
- **Skills:** learned by doing, reading or being taught.

Status: learning by doing is in (step 6 of 14). A citizen has a skill for each labor (mining, hauling, building, crafting, woodcutting, hunting, farming, taming), level 0 to 20, kept in `Citizen.skills` and saved with the citizen. Every tick of a labor's work earns a point; for a trade, level n to n+1 costs 10 * (n+1) * (n+1) / 3 points (rounded down), so level 1 takes 3, level 10 about 1,300 and level 20 about 9,600 in all: a basic skill comes quickly and mastery takes years. Fighting and arcane stay on 40 * (n+1) (level 20 takes 8,400). A version 74 save has its trade experience converted on load, so each citizen keeps their level and the share of the next one already earned. Work takes `base * slow / (100 + 3 * level)` ticks, so level 10 digs, chops, builds, crafts, plants, harvests, aims and tames 30% faster and level 20 about 38% faster; a hauler of level 12 or more also walks a step faster with a load. Crafting adds one point to the quality roll for each level, so a level 20 maker makes far fewer plain things. The selected citizen shows their best three, such as "Skills: Miner 7, Farmer 3". Each citizen also has a priority from 1 to 7 for every labor they hold (default 4), set in the Work panel (`F6`): click a cell to step it off, 1, 2 ... 7, off. A citizen takes work of their priority 1 labors before priority 2, and so on; within one labor the order is still job priority and distance, and skill only changes speed and quality (picking by skill is not built). Skills do not rust, and reading and teaching are not built. Burrows are in: the player makes a burrow and paints tiles into it, and holds a citizen to it. A held citizen takes new work only when the place to work (the dig, the job tile, the pile, tree, site or workshop) is inside the burrow, and sleeps only in a bed inside it; work already under way finishes, and eating, drinking and sleeping errands go anywhere. A burrow's tiles and each citizen's burrow are saved and hashed. Removing a burrow frees its citizens. A workshop can be limited to fetch its input only from piles inside its burrow (no burrow, no limit; with a linked stockpile, only piles in both). Fluids are in, basic: the player pours water (7 deep) on open tiles and it flows level by level. A tile holds 1 to 7 units; water falls through open air and stairs, then spreads sideways one unit at a time until neighbours are within one unit of each other. Water does not cross walls, a wall built over water pushes it out, and a lake takes in any water that reaches it. A shore never floods. A space dug beside a lake or river at its level, or open straight up into it (a stair, ramp or channel under it), floods from it, 2 units a flow pass, so a channel cut from a river fills and flows on. A floor dug right under it keeps the lake bed as a ceiling and drips 1 unit every 50 ticks, like a light aquifer. Water only at the diagonal (beside, one level up) has rock in between and stays out. The dig preview shows in red the tiles that would leak or flood; the first dig that does raises one alert and turns the dig orders touching it into plans, and ordering the same dig over them goes on. A stamp leaves out only the digs that would let water in (or an aquifer, or magma or a cavern within 2 tiles); the auto fort still keeps 2 tiles from water. While the stamp or the dig drag would let water in, the box at the pointer says "Flood warning", and for a stamp near magma or a cavern "Too close to magma or a cavern", wherever in it the pointer is. Water in a dug channel stops at its lip: it runs on into the next dug tile but never onto the undug ground beside it. Only active tiles are worked, every 5 ticks; a settled tile sleeps, and every 500 ticks all wet tiles wake once so water finds a new way round a dug floor. Water does not yet slow, drown or soak anyone, and no one drinks from it. Magma is in the map (see the end of this paragraph). Pressure (water rising up a pipe) is built in M8: see 09. Fire is in, basic. A burning tile lasts 8 fire steps (10 ticks each) when it holds fuel, a tree, a piece of furniture other than a well or a pile of wood, and 2 steps when bare. Each step it may light each flammable neighbour at the same level (35 percent each), a pile of wood loses a unit, and on the last step a tree or a piece of furniture is gone. Water on a tile puts the fire out and keeps it from being lit; walls and lakes do not burn. A citizen standing in flames drops their work and burns; after 6 steps in flames they die of fire, and they heal a step for each step out of them. An animal in flames dies at once. Only burning tiles are visited, and nothing at all when nothing burns. Nothing lights by itself yet; the player lights fires. Citizens do not run from fire yet, crops and loose items do not burn, and fire does not jump levels. M2 close: water on a bare rock floor silts it to mud every 500 ticks, and a dimcap needs soil or mud (old stone plots stall). A compost bin (two bed stuffs) turns rotting food into fertilizer and soil in 3 days; fertilizer doubles a plot's growth for 5,000 ticks and adds half to the yield, and soil is spread only on bare rock, by standing order. Brewing needs an empty barrel and citizens drink from barrels; a workshop takes only the ingredients allowed on its page, and a seed is never one. Beds are made as Bed items (carpenter 3 wood, stonecutter 3 stone) and a bed site waits for one. Benches cover 3 by 3 or 3 by 1 tiles of free floor around one work tile (the rest are Annex furniture) and removing any tile removes the bench; a bench profile has a crafting-skill range (min and max, nobody qualifying shows 'Nobody qualifies'); a mechanic workshop makes mechanisms from metal or wood. Not built: granaries, cellars, pens, and food preferences. Save version 33. Gate M2 and M3 additions: a compost bin turns rot into fertilizer and soil in 3 days; fertilizer doubles growth for 5000 ticks, soil spreads only on bare rock; water silts bare rock to mud, and dimcap needs soil or mud. Brewing needs an empty barrel and citizens drink from barrels; workshops take only allowed ingredients; beds are made (carpenter, stonecutter, loom, tannery) and placed from Bed items; benches cover 3x3 or 3x1 around a work tile, profiles carry a crafting-skill range, a bench can fetch input from its burrow, and the mechanic makes mechanisms. Magma (see 02) is a fluid that flows a fifth as often as water; it costs about 8 to 25 us a tick steady and about 5 ms to quench at 16x16. Orders over a tree (#178): a wall, floor, ramp, furniture, workshop, door or other mechanism, or farm plot ordered where a tree stands marks every tree in the way, saplings too, and waits, shown as planned; it goes ahead by itself once the trees are down (felled, burnt or gone another way), with the material picked, and the wood is kept. Every other reason to refuse an order still holds at once. A zone or stockpile is placed at once and marks the trees inside it; pastures and burrows leave them. A tree an order waits for is felled before other marked trees and cannot be unmarked while it waits. Cancel or undo takes the mark off again unless the player set it or another order, zone or stockpile still wants the tree down. With nobody to fell it, the order waits. The colony's own searches keep to ground with no tree.

Dig order (#104): a stair or channel ordered on a tree marks the tree (it cannot be unmarked while the dig stands) and the dig waits until it is felled, so the wood is kept; with no woodcutter or axe it waits. A woodcutter takes the nearest marked tree a dig is waiting on before any other marked tree (#137). A stamp takes rock as its wall unless a dig is still waiting on that rock; then the wall order is kept and goes up once the rock is out (#137). A channel on floor is dug deepest tile first: each channelled floor tile is given its distance in tiles from the first ground beside the area (worked out when digs are ordered, not saved), and a tile waits while a tile beside it, north, south, east or west, that is farther in is still to dig. Channelling takes the floor out from under the tiles beside it, which are worked from the floor next to them, so nearest first left every second tile of a 5 by 5 box standing with no floor beside it; now the last tiles dug are the ones at the edge, worked from outside, and each dug tile leaves a ramp below it that joins the next. Channels on wall are not ordered (nobody can stand in them), and blueprints are left out until activated. Ground beside the area counts only north, south, east or west of a tile (#137): a diagonal step needs both tiles between to stand, and counting ground at a corner let the only way to a marked tree be dug first, after which the tree and its dig waited for good. A tree already cut off that way in a saved game stays cut off.

- **Needs** (drink is also met from rivers, lakes and wells, see 14 step 5): food, drink, sleep, social, faith, beauty, *knowledge* (scholarly types get unhappy without books).

## Visits and idle time

Built (#167). A visit to a tavern, temple or library takes its own tile: a free seat first, then a free tile, chosen among the tiles a visitor can reach. A tile is taken while someone stands there on a visit, is walking there for one, or dines there. A full place is shared, the least crowded tile first, so nobody waits for ever. A citizen on a siege post is not sent on a visit.

A citizen with nothing to do who shares a tile, or stands about in a tavern, temple, library or guildhall, strolls: near their bed, to a free chair or to a friend, at half pace and never far in one go. Each citizen is considered every 50 ticks, and at most two set off at once, so a large crowd thins over several days. A stroller still counts as idle, so work, needs and orders take them at once. Nobody strolls during an alert or a raid, and strolls keep off farm plots, doorways, stairs, others' bedrooms, jails and hospitals.

Justice. Stress only falls in a cell (25 a look, ten looks a day) and nothing is stolen or smashed from inside one. A term served to its end leaves them reformed for 3 days a day served (5% shorter per point of temper above the middle, longer below), in which they steal, snatch or strike a fifth as often; losing the cell early gives no spell. Jailed and pardoned offences are counted per person when judged, not when solved. The automatic judge (a switch on the Justice page, on in new forts) sentences a solved crime by the player's ladder (2, 5, 10, then 20 days) once the culprit is free and a cell is empty; it needs a sheriff and never exiles. Save version 86; older saves load with it off.

## Losing and reclaiming

The colony is lost when no citizen the player directs is left alive. Founders grow old and die, so outliving them is expected; only an empty colony is a loss. The map, buildings and goods stay. The player can then send a new group of settlers, who walk in at a random edge of the map with the embark's provisions and carry on from what is left, or start a new colony.

Status: in. `World::lost`, `Event::ColonyLost` at the last death and `Command::SendSettlers` (a group with provisions at the first walkable edge tile from a random point). The client shows a panel with "Send settlers to reclaim it" while the colony is lost; starting a new colony comes with the title screen.

## Bodies and tombs

- An adult citizen who dies on the map leaves a body where they fell. It lies on the floor below if they fell, and is washed to the nearest dry floor from deep water. Magma leaves none. Raiders, animals and beasts leave none yet.
- Bodies are a list of their own in the world, not items: a body has no material, quality or worth and is never stored, sold or stolen.
- A hauler carries a body to a free tile of a Tomb zone on any level they can walk to. A tile with a coffin comes first, and with the Family housing rule the tomb of their kin before that. Without a free tile the body waits. Nobody goes to a body, or to a grave, beside raiders, beasts, fire or magma.
- Coffins are made of wood at the carpenter, of stone at the stonecutter and of metal at the forge, and set up from the Build menu. Taking one down leaves whoever lay in it in a plain grave. Digging away or walling up a grave brings the body out, to be buried again.
- Grief, in mood lost and days from the death: for kin 12 for up to 20 days while the body lies, 6 for up to 10 in a grave, 5 in a coffin; for a friend 8 for up to 12, then 4 for up to 6, or 3 in a coffin. A burial replaces the grief of the death and never adds to it.
- The auto fort lays out its tomb as before and makes no coffins.

## Statues and fine rooms

- A statue is made of 3 stone at the stonecutter or 3 bars of any metal at the forge, and set up from the Build menu. Nobody is blocked by one. Taking it down gives the same statue back.
- Each shows a person in one of six poses, a beast, or a person against a beast, with one line about the deed. It is taken from the records the colony knows the way an engraving is, half the time from the years since the founding. It is chosen once, by the seed, and stays with the item (`World.statues`).
- A statue gives its room 3 points, 1 to 8 for its material and 2 for each step of quality. That beauty is felt 2 tiles around it. Its price counts as wealth like any item's.
- One word says what a room is worth, by the one room value for every kind of room: plain, fine from 12, grand from 60, splendid from 150. It stands on the pages of rooms, bedrooms, offices, libraries and warehouses. Nobles and the ruler ask for rooms, never for a value.
- A citizen who is in a fine room that is not their own bedroom, or passes fine statues or engravings outside one, is glad of it: 1 mood for a day, 2 in a grand or splendid place. Each citizen looks on one day in 3. It never pushes another thought out, and a jail or a pasture gives none.
- The auto fort makes no statues.

## Bones

- The butcher gives a bone with each carcass (`BUTCHER_BONES`). A big animal leaves more carcasses, so it gives more: a burrowhop 1, a fernstag 3, a tuskhog 4, a gloomback 8.
- A carcass rots into bones, one for each unit lost. One still lying off the stockpiles after 10 days (`CARCASS_PASSES`) is all bones.
- A slain great beast of flesh leaves 12 bones of its own kind (wyrm, giant, roc, hydra, titan, or beast bone for a forgotten beast). Demons, cave animals and beasts of ice, smoke and the like leave none.
- The carpenter works bone into arrows, bolts, carvings, helms, mail and greaves. Armour of bone is as strong as wood, of beast bone as copper: both are weaker than iron. Carvings are for trade and wealth.
- The colony keeps 80 plain bones (`BONES_KEPT`). Every 2 days half of those over it crumble, into the compost bin if there is one. Beast bones and carvings never crumble.
- A citizen's body is not goods: it never rots, is never butchered and leaves no bones.
- The auto fort orders nothing of bone.

## Jobs

- A **job board** of open jobs (dig, haul, craft, cook, write, ...). Each job has requirements, a location and a priority.
- Citizens pick jobs by a score: priority grid value, then distance, then skill. **Reservations** lock targets. A soak-test invariant checks that reservations never leak.
- Each citizen keeps a short **rejection log** ("skipped 'Mine vein': no pick available"). The UI shows it (see 06). This fixes DF's most common complaint: "why will nobody do X?"

## Pathfinding

- Hierarchical: chunk-level connectivity regions, then A* inside regions. Regions are recomputed only for chunks that change.
- Reachability check before any job is assigned, so nobody ever walks forever toward an unreachable target.
- Path caching for the hot routes (stockpile to workshop).

## Items and stockpiles

- Items keep material, quality, maker and wear. They stack where identical.
- Stockpiles are filters (category, material, quality), like RimWorld. Hauling is batched.
- Item counts are a known DF performance killer, so: decay, stacking, a "junk" designation that auto-disposes, and storage containers that act as a single entity (see 07).

## Storage

RimWorld gets storage right: every store is a filter plus a priority, and haulers keep moving goods toward better storage. We keep that and add bulk storage so a big colony does not need a sea of floor tiles.

### Two kinds of goods

| Kind | Examples | How it is stored |
|---|---|---|
| **Bulk** | Stone, ore, logs, grain, flour, sand, coal, plain bars | A quantity per material in a store, not separate items. 4,000 granite is one number |
| **Unique** | Tools, weapons, clothing, furniture, books, artifacts, prosthetics, anything with a maker or a quality above normal | A real item entity with its own history |

A bulk good becomes a unique item only when something makes it special: a masterwork, a named maker, an event. That is what keeps item counts low without losing stories.

### Storage tiers

| Store | Holds | Capacity per tile | Unlock |
|---|---|---|---|
| Floor stockpile | Anything | 1 stack | Start |
| Shelf and rack | Small and medium unique items, bulk in sacks | 3 stacks | Carpentry, M2 |
| Box and barrel (built, #221) | Box: dry goods and items. Barrel: food, seed and drink | 3 times the floor: 120 units or 12 items | M2 |
| Bulk bin and hopper | One bulk good | Large quantity | M2 |
| Granary and silo | Grain, flour, seeds. Slows spoilage | Very large, multi-tile | M3 |
| Stone yard and wood yard | Stone or logs | Very large, outdoor, multi-tile | M2 |
| Cellar and cold store | Food and drink. Uses the temperature sim to slow rot | Large, multi-tile | M3 |
| Armory, wardrobe | Weapons and armor, clothing | Racks and stands per tile | M7 (armory), M3 (wardrobe) |
| Vault | Valuables, artifacts, The One. Lockable, guarded, tracked by thieves | Small | M5 |
| Warehouse | Mixed. A building whose interior counts as one store with one filter: a kind of goods, or silver, gold, syluvel thread or coins of one metal | Large, multi-tile | M8 (with conveyors and lifts) |

Every store has a **filter** (category, material, quality, condition) and a **priority** (critical, high, normal, low). Haulers move goods from lower to higher priority stores when there is room. A store's inspect panel shows what it holds, what it accepts and why an item was refused.

### Boxes and barrels (#221)

- A floor tile holds 40 units of one good, or 4 items. With a box or barrel on it, it holds 120 units of one good, or 12 items, not both. `tile_holds` in `world/stores.rs` is the one place that says how much.
- A box takes dry goods and items. Big pieces (chair, table, bed, stool, ladder, barrel, coffin, statue, ballista bolt, another box) go in nothing. A barrel takes food, seed and drink, and is the same barrel a brewery fills.
- A box is 2 wood at the carpenter or 2 metal at the forge. Barrels are wood.
- Each store (stockpile tiles that touch) says how many boxes and how many barrels it wants, none at first. Haulers bring empty ones and fill those tiles first.
- While a brewery has orders and no empty barrel lies free, none is taken to a store, and an empty one standing in a store goes back to it.
- When a box or barrel is taken, burnt, smashed or falls with the ground under it, what no longer fits lies loose and is hauled again. A tantrum with no furniture near may smash one.
- Bones and carvings go in a box. Bones over the 80 the colony keeps crumble there as they do on the floor.
- Coins go in a box. A vault still comes first, with or without one.
- The auto fort neither makes nor asks for them. It counts the room of those the player sets.
- Not built: carrying a full box or barrel in one trip.

### Hauling

- Haulers fill a carry load (hands, sack, wheelbarrow, cart) from one source and drop it at one store, so one trip moves many units.
- Workshops pull from linked stores first, then the nearest store that has the input.
- Conveyors, chutes and lifts move bulk between stores and workshops without haulers (see 09).

### Stock screen

One screen lists every good the settlement has, where it is, how much is reserved by jobs and the trend over the last season. Standing orders read the same numbers.

### Metals

- Ore smelts into its own bar: copper, tin or iron (2 ore make 1 bar). Every metal item names its metal.
- Alloys are made when ordered: 1 copper bar and 1 tin bar make 2 bronze bars; 1 iron bar and 1 charcoal make 1 steel bar. The smelter burns 1 wood into 1 charcoal.
- A forge order takes any metal or one named metal. Swords, spears and war hammers are forged. Steel arms are better than iron or bronze, and syluvel better than steel.
- **Coins (#220).** The forge strikes one bar of copper, silver, gold or syluvel into one unit of coins, worth twice the bar (`sim::COIN_PERCENT`). Coins are goods like any other, 40 to a tile (120 in a box), so a tile of silver coins is worth 1,600 and a tile of silver bars 800. They are concentrated value, not money: nothing has a price in coins, nobody is paid, and a caravan takes them by value like all goods. Each pile says who struck it: the fort's name and the year, or the town's name. Coins of another year or town lie on their own tile. Haulers take coins to a vault first, also coins that lie in other stores, and to any store when there is no vault or it is full. Thieves take them from open stores, never from a vault. The auto fort strikes none.
- **Cut gems (#218).** A jeweler's workshop, built from 3 wood and 1 rough stone, cuts one rough gem into one cut gem. The cutter's skill sets how well: cut, fine cut or flawless, worth 1.5, 2 or 3 times the rough gem (`sim::CUT_PERCENT`), by the same roll that gives a made thing its quality. The work is the Crafting labor, like all other bench work with small tools. An order takes any gem or one named kind. Each gem and each cut lies on its own tile. The auto fort builds no jeweler and cuts nothing by itself.
- **Plain jewellery (#218).** The jeweler makes rings (1 bar), amulets (2) and crowns (3) of silver, gold or syluvel. They hold no magic and no charge, and are not worn in a magic ring's place (see 05). Each bar made to jewellery is worth two and a half bars at plain quality and twelve and a half at masterwork. Once a day each citizen past infancy puts on at most one free piece: one ring and one amulet each, and a crown only for the noble or the ruler who lives here. Those with the least go first, and what lies in a vault stays there. Each piece worn lifts their mood by 1. The citizen card's Gear tab wears and takes off pieces by hand. A dead wearer's pieces lie where they fell.

### Wood

- Each tree is of one kind, set by the site's climate and where it stands: oak, birch, pine or willow, and fungus wood from a cavern's mushroom trees. Felling gives that kind, and logs, planks, goods, walls, floors, doors and furniture made from it keep it.
- Anything that asks for wood or planks takes any kind, and kinds can share a batch at a bench. A wall or door can be asked of one kind.
- Kinds differ in looks only. Wood from older saves is wood of no kind.
- Each kind has its own colour and grain on trees, logs, planks, items, floors, walls, doors and placed furniture, flat and isometric; oak, birch, pine and willow also have their own crown. Placed furniture and doors of stone or metal show it too.
- Not built: choosing a wood on the carpenter's page. Workshop orders take any wood.
- A grown apple or pear tree can be felled for 4 logs of applewood or pearwood; its ripe fruit drops first. Clicking one with Fell trees marks it; dragging over an area leaves fruit trees alone. An order, zone, stockpile or dig on one marks it and waits, as for any tree. The colony's own play never marks one for wood.

## Fluids, temperature and environment

- Water and magma use cellular automata with sleep regions. Only chunks with moving fluid run.
- Temperature is coarse per region and fine only near heat sources.

## Less tedium

DF's depth often turns into repetitive orders. Every repeated chore needs a shortcut:

- **Standing orders:** "keep 20 meals", "keep 5 picks", "always tan hides". The work system queues jobs to hold the target.
- **Stamps:** save a room or block with its digging, smoothing, constructions, furniture, zone and assignment rule, and place it once, in a row, or to fill an area (see 11).
- **Bulk actions:** drag to assign beds, set work priorities by role, equip a whole squad from a loadout.
- **Sensible defaults:** new citizens get priorities from their best skills. New stockpiles get common filters.
- **Machines** take over fixed hauling and processing (see 09).

## Stools and ladders

Building up should not need scaffolding. In DF, reaching a spot one or two levels up means building stairs, ramps or a whole frame first and tearing it down after. Here a worker carries a step instead (Ryan).

- **Two items, made of wood at the carpenter.** A stool lifts the worker one level, a ladder two. They are ordinary items: stored in stockpiles, hauled, counted in wealth, and they can burn.
- **Fetched when needed.** When a job's spot is one or two levels above every tile a worker can stand on, the job asks for a stool or ladder. The worker fetches the nearest free one (a stool for one level, a ladder for one or two), carries it to the spot, sets it down, climbs it and works, at normal speed (carrying one does not slow them). When the job is done they climb down, pick it up and take it to the next such job, or back to a stockpile.
- **Never taken from under someone.** A placed stool or ladder belongs to the worker on it until they say they are done with it, which they only do once they are back on the ground. Nobody else may pick it up, haul it or burn it into nothing while anyone stands on it. Nobody is ever left stuck up a tree or a ladder (an invariant the soak checks): if the step is lost anyway, they climb down the way a tree climber does.
- **Tree climbing.** Citizens can climb trees, slowly, without a ladder: to pick fruit, to fell from above, or to get away from raiders. Climbing down always works. Ryan approved: half walking speed (6 ticks a level, a tree is 2 levels), and raiders cannot climb.
- **Safe to work from.** Stone, ore or anything else a job drops lands beside the worker and never hurts them, and the step never tips.
- **Not a way through.** A placed stool or ladder is only for the worker using it. It is not a stair: nobody paths over it, and raiders cannot use it. Sieges may bring their own ladders later (see War and invasions).
- **Planning shows it.** A job that needs a step shows it on hover and in the why panel ("needs a ladder"). If the colony has none, the job waits and says so; it is not dropped.
- **What it unlocks.** Digging out ceilings and the level above, building walls on the level above, picking fruit from fruit trees and berries from tall bushes (fruit trees and berry bushes are built with plants by biome, so what grows depends on where the colony is; berries are picked from bushes on the ground today in the Gather zone, and fruit on trees shows ripe in summer and is picked there too, from a free stool or ladder if the colony has one, else by climbing the tree, and fruit nobody picks falls to the ground in autumn, where the Gather zone or any hauler gets it; the zone may overlap farm plots, and the carrying is done by the farming labor), and building floors and roofs, which come in the same step (Ryan), since a vertical build needs somewhere to stand.
- Status: built (L1) for digging and walls. Stool and ladder are carpenter items (wood). A dig job or a wall site one or two levels above every tile a worker can stand on makes the worker fetch the nearest free step, set it down, climb, work, climb down, then reuse it for the next such job or carry it to a stockpile (or leave it where it stands with none). A step in use is owned by its worker through the item claim, so hauling and loot skip it; steps are not in pathing, so nobody walks over one. Goods dropped from a step land at the worker's tile. Hover says "needs a stool" or "needs a ladder" (and "none free, waits" with none); the citizen line says fetching, carrying or up on it. Invariant StuckOnStep. Still to build: berry picking from tall bushes. Steps do not burn yet because no item burns yet. Wall sites show no hover text yet. Floors and roofs are built (L2): the Floor or roof tool in Build plans a floor of one unit of any building material (stone, ore, block, wood or metal) on every open tile of the area, or open water, that is held up. A floor is held up by a wall, stair or ramp directly under it on dry land, or by touching, on one of its four sides (not a corner), solid ground, a wall, or a floor or floor site that is held up, so a span grows out from the shore or a wall a tile at a time with no limit on its length, and a box far from any wall takes only the tiles connected to support. Bridge tiles (a mechanism bridge, raised or lowered) never hold a floor, and nothing under water does: the lake bed does not hold a floor, so a span over a lake must reach out from land or from a wall standing in it. The same piece over air is a floor and over a room a roof, drawn with dark slats from above; a floor over a river or pond is a bridge, the tile stops being open water (a one-tile pond is gone for drinking, the rest of a river stays) and the water beside it stays. Stamps carry floor plans (an `f` grid after the rooms) and place them where they can be held. Builders work from the floor beside it, or from a step when none is, like walls. A floor site whose support is gone is dropped with what was delivered (checked with the building pass over the floor sites only, never the whole map); a floor already built stays up when its wall or the bridge it hung from is later removed or retracted, there are no cave-ins. A roofed tile counts as roofed everywhere sky is checked: a tree under a new roof is gone and wild plants there die at the next day step. A farm plot keeps its crop under a roof, like a subterranean farm: the crop stops growing while it is in the wrong light (a sunroot under a roof, a dimcap in the open), grows again when the light is right, and the hover says "sunroot stalled under a roof". An empty plot under a roof plants dimcap. There is no rain yet, and rooms are zones, so no room check changes. Steps do not burn yet because no item burns yet. Wall sites show no hover text yet. Vertical view basics are in (L5): see doc 06 for the faint level above and the plan markers. Built (L4) tree climbing: a grown tree or grown fruit tree can be climbed by anyone, at half walking speed (6 ticks a level, 2 levels to the top, `Citizen.perch`); climbing down is always allowed and is instant if the tree goes or the citizen is called away. The Gather zone now picks ripe fruit in summer (a free stool or ladder is fetched first, else the picker climbs; a picked tree bears nothing more until next year, and unpicked fruit still falls in autumn). A woodcutter fells a grown tree from above (climb, then chop at half the time). Trees are multi-level (#88): a grown tree stands on up to 4 levels (base, trunk, branches, crown; `World::tree_levels`), all derived from the one `Tree` record kept at its base, so nothing about the level above is saved. A tree rises only through open air: under a roof it stays short (a roof laid over a tree's own levels takes the tree down, a roof above its crown leaves it standing), and a sapling is one level. Nothing is planned or built on a level a tree stands on (`tree_base_at`). Felling at the base, a dig or channel under it, fire or a roof all go through one removal (`World::remove_tree`): every level goes at once, the feller stops, anyone up it comes down (a climber is only ever on the tree's own tile, so nobody is left standing in the air), and a felled tree drops one log a level (4 for a full tree, fewer when short). The tree climb is still the 2-level perch; real stair-like climbing of the branch levels is not built. A citizen who cannot or will not fight runs to a grown tree within 8 steps, climbs it and stays while raiders are in sight; raiders cannot strike or target anyone up a tree, and a fighter comes down to fight. The hover text says a ripe fruit tree in the zone is picked by climbing, and a climber shows as up a tree. A soak invariant checks nobody is up where there is no tree.
- **Built stairs and ramps.** Status: built (L3), made simpler after Ryan's review. Walls, floors, stairs and ramps all take any building material, as in DF: stone, ore, blocks, planks or metal, 2 units for a stair or ramp, and the piece is made of whichever the builders brought more of (blocks on a tie). There is one Stair tool, the stairwell: drag over the columns and the "Levels up" and "Levels down" buttons next to it stretch the drag above and below the level on view (both at 0 is the old single-level stair). The colony fills each column from the bottom: it digs a stair where there is rock, using a stool or ladder to reach, and builds one where it is open, and the order is forgotten when the column is all stairs. There are no up or down kinds to choose. One click of the Swap button over built stairs turns each into a ramp, if there is open space above, and each ramp back into a stair, for no material. A stair goes on a floor tile, or on an open tile directly above a stair; a ramp goes on a floor tile with open space above it and climbs to the next level one tile over. Both open the walk like a dug one (same shapes, regions join when finished, and anyone on the tile is not displaced), and a planned stair is dropped, with its goods returned, if the stair beneath it is levelled or dug away. Raiders never build, but walk built stairs and ramps like dug ones. Two citizens meeting on a one-tile stairwell pass without blocking. The soak has a tall-fort mode (ten levels, three stairwells, work on every level) that reports tiles visited per search and the slowest tick on which a stairwell tile was dug out.

## War and invasions

DF sieges were notoriously unreliable: armies stalling at the map edge, broken pathing, wars that never resolved. Our rules:

- **One army model** used by worldgen history, background sim and on-map sieges, so behaviour stays consistent.
- Armies have a **goal** (loot, capture an artifact, destroy, conquer), a **plan** (march, siege, assault, retreat) and **morale**. Each state has a timeout and a fallback, so no army can get stuck.
- Siege pathing uses the same reachability system as citizens. If the settlement is sealed, attackers dig, build ladders or starve you out, and the player can see which.
- Wars end. Peace, tribute, surrender and exhaustion are real outcomes, recorded in history.
- Soak tests run sieges headless across seeds and fail if an army stalls for more than one in-game day without a state change.

## Defences and mechanisms

The colony is a fortress and will be besieged, so it needs ways to hold.

- **Defences are self-contained systems** fed like workshops. A ballista is a 3 by 3 machine (built, picked and taken down as one piece) with two crew. The shooter stands on the middle tile of its rear row, behind the side of fire, and shoots; the loader fetches wood (2 for a bolt) from a stockpile, makes bolts at the machine (60 ticks each, up to 5 on the machine) and keeps the shooter supplied from the rear-row corner. With one hunter free the ballista is only loaded, never fired. No bolt, no loader or no shooter at its post, no shots. A catapult stays one tile with one operator who brings it a stone. Hunters man machines when raiders are near, unless people are assigned to one. Its menu puts a person on each post (shooter and loader, or operator); a person holds one post in the whole fort. An assigned person stays at the machine, raiders or not, ignoring squad orders and the shelter alert, and leaves only when a need turns urgent (critical with raiders near), coming back by themselves. Release sends them off but keeps the names; "Man it" calls them back. With Guards on, more people than posts can be assigned and take turns: a shift is half a day, a guard with a need is relieved early, and nobody leaves until the relief stands at the post, unless the need is critical. Raiders near wake the guards and put the best rested on the posts; then there are no shifts. With only two guards they go one at a time. Death or leaving empties a post, and taking the machine apart frees its people. Only adults who can work and are not jailed can be assigned.
- **Mechanisms** are built pieces wired to a lever: bridges that raise and lower, spike traps, and more later. Pulling a lever is a job a citizen walks to.
- **Piston wall** (new, no DF equivalent; the successor to dropping bridges on invaders). A wall piece wired to a lever that, when pulled, shoots out 1 to 3 tiles at once (set on its page) and crushes whoever stands there. The crushed leave only gore and the items they carried, pushed to the nearest free tile outside the crush zone. Pulled again, it slides back. Each piston wall has a Safety setting on its page, on by default: while it is on, the wall will not fire with a citizen in the zone and the lever's page says why ("Citizen in the way"). Turned off, it crushes anyone, as DF's bridges did (Ryan).
- **Status.** Levers, bridges, spike traps, piston walls, pressure plates, sensors, doors, hatches, floodgates, grates, cage, stone-fall and weapon traps are built (M8; the Status section of 09 lists each, with power, pumps, mills, belts, lifts and carts); ballistas and other defences wait for sieges. Raiders learn: when a trap fires on a raider or a piston crushes one, and any of that band walks off the map alive, the raiders' faction remembers those tiles (a piston's whole reach) for 3 years. Later raiders of that faction treat a remembered tile as 500 steps long, so they go round it when there is any other way and cross it when there is none; traps they have not seen fire stay unknown. The world panel's faction page shows how many tiles the faction knows, never which. Citizens still walk over traps and pistons as before.
  - The stonecutter makes a *mechanism* item from stone. A lever is one mechanism; a spike trap one mechanism and one metal; a bridge one mechanism plus a block or a plank a tile; a piston wall one mechanism and one block of any building material (stone, ore, block, metal or wood), whatever reach is set. A bridge goes over water, a gap or plain floor; a lever and a trap stand on floor.
  - On a lever's page, "Link to..." then click bridges, traps or piston walls (one lever drives several; Esc ends linking); "Pull lever" sends the nearest free adult citizen, ahead of normal work. A pull toggles the lever: linked bridges rise or lower, linked traps fire.
  - A raised bridge is a wall. It waits while a citizen stands on it, and tells them to step off; raiders, animals and goods are moved to the nearest walkable tile. Lowering never waits.
  - Citizens shut off from food or drink pull a lever they can reach that opens a door or hatch onto it, at an urgent need (critical while a great monster is about). One adult goes; never a child or a prisoner. A lever out of their reach keeps them locked in.
  - Sieging raiders pull levers. A siege band's raider with nothing it can walk to (a shut door or hatch bars the way) goes to the nearest lever it can reach whose throw would open a shut door or hatch, and pulls it on arrival; a lever behind the barrier is out of reach. Every raider of a siege band does this (there is no trait for it); raiders of an ordinary raid, monsters and animals never touch a lever. A lever outside the shelter is therefore an open invitation, so site it inside the defended area.
  - A trap unlinked fires when a raider steps on it (never a citizen); linked, only the lever fires it, and it hurts anyone on it. It resets after 300 ticks. Raiders do not avoid traps yet.
  - A piston wall faces east, west, south or north and slides over the floor tiles in front of it (stopping at the first tile that is not bare floor); the page sets reach (1 to 3), facing and Safety, only while it is drawn back. Extended tiles are walls for paths and reach and cannot be dug; drawn back, they are the floor they were. With the safety on it waits for citizens in the zone (and the lever page says "Citizen in the way"); off, it kills everyone there (citizens die of being crushed, raiders are slain), leaving a gore mark (the 200 newest are kept; a mark fades by itself after a season, and a Clean order, dragged over an area in Orders, sends a hauling citizen to scrub marked tiles in 20 ticks each; marked gore inside any zone, whatever its type, is ordinary work, and gore outside every zone is the lowest work there is) and moving what they carried and goods to the nearest walkable tile outside.
  - Citizens do not go round traps or piston tiles; they walk straight over them. The colony's own traps do not go off under its citizens, and a piston's Safety setting is the protection: with it on the piston waits while a citizen stands on its tiles, with it off it crushes them. Only a pulled lever hurts someone standing on a linked trap. Raiders still set off unlinked traps.
  - The soak's `--mechanisms true` places, links, configures and pulls them with raids on, and fails on a bridge, piston or pull left waiting for 4,000 ticks, or anyone inside an extended piston wall.

## Threats and combat

- Raids, sieges and monsters are driven by history: who hates you, who wants your artifacts, who knows where The One is.
- Monsters of every kind, megabeasts included, hunt only citizens they can see: within 8 tiles on the same level with no wall between. A great monster with no one in sight roams the map and turns on a citizen only once one comes within sight. Citizens react (fight or run) only to a monster they can see the same way. The "Beast comes" announcement stays fort-wide.
- A **storyteller** paces events (RimWorld-style) but only picks from what the world state allows. It never spawns threats from nothing.
- Combat is part-targeted with materials (DF-style), and the log is readable and collapsible.
- The weapon decides the blow (#215): a sword cuts, a spear, arrow or bolt pierces, and war hammers, fists, butts, stones, falls and a bow with no arrows crush. A cut and a pierce both leave a bleeding cut, a crush a break. What a beast is made of takes more or less from an edge than from a crush (`Stuff::def` in `beastform.rs`).
- An edge or a point of which less than a quarter gets through a beast's hide glances off, and the log says so. A crush that gets through at all does at least 1 point, and so does any blow through worn armour, so no fight goes on for ever. The weapon lines of the beast page are checked against these numbers by a test.
- A war hammer (#215) is forged from 2 bars of any metal and is as strong as a sword of that metal, so it is the better one against a body of iron, obsidian, ice or salt and the worse against gold. One raider in four who would carry a sword carries a hammer. A history's famed hammer is one when it is found; artifacts already in a save stay what they were.
- A squad's weapon is any, sword, spear, war hammer, bow, or "best for the foe": a soldier with nothing in hand takes the piece within reach that does the most to the raiders and monsters now on the map (`Kit::hurt_by`), and the strongest when there are none. Of two as good it takes the one that leaves a bleeding wound. Nobody swaps a weapon they carry.

## Tantrums in the first two years (measured 2026-12-21)

Ryan: tantrums "do seem a bit frequent", and perhaps people "not coming to the site already prepared with proper clothing". Measured with `soak --seeds 8 --ticks 40000 --births true` (two years, 8 seeds), tantrums per year (year 0 / year 1), before to after:

| Run | Before | After |
|---|---|---|
| 250 folk, no governor | 3801 / 7372 | 206 / 391 |
| 250 folk, auto fort + tailor | 1722 / 3489 | 16 / 275 |
| 250 folk, magic | 3150 / 4769 | 150 / 412 |
| 40 folk, auto fort | 1026 / 807 | 38 / 87 |
| 40 folk, auto fort + tailor | 336 / 274 | 72 / 26 |

Bad thoughts held at a tantrum, before: Ragged 11150, GuildSlighted 7028, Cold 6612, RivalNearby 5217, Hurt 3348. After: Ragged 313, grief (KinDied, FriendDied, SawDeath) about 400, GuildSlighted 99, Ring distrust 82. Neglect still breaks people: with no tailor, spare sets run out in year 2 and Ragged returns.

Five Whys. Why a tantrum? Stacked small bad thoughts. Why Ragged for all at once? Every founder started with one 30-day set, so all went ragged on day 30. Why no new sets? Nothing makes clothes before a loom exists. Why Cold? Snow chills anyone, whatever they wear. Why GuildSlighted so early? A guild formed with a 10-day hall deadline before there was stone or hands to build one. Why Rival? A cold-rolled pair counted as rivals each time they merely passed. Fixes: arrivals come dressed (leather where winter snows) with 5 spare sets and uneven wear, leather shrugs off Cold, a first guild hall gets 30 days and a 40-day rest after failing, a rival grates only when met face to face.
