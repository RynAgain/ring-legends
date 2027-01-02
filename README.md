# Ring Legends

A colony simulation game in a living, simulated world, written in Rust. Run a settlement in a world with real history: every person has parents and a past, every raider comes from a real home and walks there and back, and every story comes from things that happened in the simulation. The game shows all of it on a clear, mouse-first screen.

Ring Legends started in the spirit of Dwarf Fortress. It never reached full parity with DF, and no longer tries to: there is enough of a base now to reshape it into its own game, with its own vision.

<img src="docs/images/fort-play.jpg" alt="Workshops and beds of an underground fort in the isometric view, with the game's toolbars">

> **Status: early development.** M2 to M10 are done: the colony loop, living people, the world and its history, society, books and knowledge, war, machines and fluids, artifacts and magic, and the polish pass. The game runs, but it is not yet a finished game, and save formats change often (save version 113). The stable release is 0.4.0. See [Releases](#releases) and [Roadmap](#roadmap).

## Releases

| Channel | Version | Built from | Where it is |
|---|---|---|---|
| **Stable** | ![stable](https://img.shields.io/github/v/release/RynAgain/ring-legends?label=stable) | a `v*` tag on `main` | v0.4.0: M0 to M10 done, promoted from beta v0.4.0-beta.61 |
| **Beta** | ![beta](https://img.shields.io/github/v/release/RynAgain/ring-legends?include_prereleases&sort=semver&label=beta) | every push to [`gate/integrate`](https://github.com/RynAgain/ring-legends/tree/gate/integrate) that passes the tests | M0 to M10 done, and the work since; see its [README](https://github.com/RynAgain/ring-legends/blob/gate/integrate/README.md) |

Stable is the [latest release](https://github.com/RynAgain/ring-legends/releases/latest). Betas are the [releases](https://github.com/RynAgain/ring-legends/releases) marked Pre-release; the three newest are kept. A beta's saves may not load in the next one.

## Screenshots

All from one played fort: Wildton, 41 citizens, summer of year 503. The winter picture is the same fort run ahead to winter.

| | |
|---|---|
| <img src="docs/images/fort-hall.jpg" alt="The dining halls and the library"><br>The dining halls and the library | <img src="docs/images/fort-tavern-citizen.jpg" alt="A citizen's page: looks, habits, past and friends"><br>A citizen's page: looks, habits, past and friends |
| <img src="docs/images/fort-surface.jpg" alt="Above ground, with the farm inside the wall"><br>Above ground, with the farm inside the wall | <img src="docs/images/fort-winter.jpg" alt="The same fort in winter"><br>The same fort in winter |
| <img src="docs/images/fort-bedrooms.jpg" alt="A floor of private bedrooms"><br>A floor of private bedrooms | <img src="docs/images/fort-stores.jpg" alt="Stockpiles next to the carpenter and the stonecutter"><br>Stockpiles next to the carpenter and the stonecutter |
| <img src="docs/images/fort-temple.jpg" alt="The temple, next to the halls"><br>The temple, next to the halls | <img src="docs/images/fort-workshops-top.jpg" alt="The workshops from straight above"><br>The workshops from straight above |
| <img src="docs/images/fp-farm.jpg" alt="First person: the farm"><br>First person: the farm | <img src="docs/images/fp-outside.jpg" alt="First person: haulers on the grass"><br>First person: haulers on the grass |
| <img src="docs/images/fp-temple.jpg" alt="First person: the temple"><br>First person: the temple | <img src="docs/images/fp-library.jpg" alt="First person: the library"><br>First person: the library |
| <img src="docs/images/fp-tavern.jpg" alt="First person: at a table in the hall"><br>First person: at a table in the hall | <img src="docs/images/panel-history.jpg" alt="The history the colony knows, with a map"><br>The history the colony knows, with a map |
| <img src="docs/images/panel-needs.jpg" alt="What the fort needs, with a Fix button"><br>What the fort needs, with a Fix button | <img src="docs/images/panel-beauty.jpg" alt="The beauty overlay"><br>The beauty overlay |

## Why another colony game?

| | Dwarf Fortress | RimWorld | Ring Legends |
|---|---|---|---|
| World | Deep generated history | One map, little history | Generated history that keeps running during play: settlements, families and parties on the move |
| Reading the game | Hidden mechanics, menu mazes | Clear and direct | DF's depth, but every system answers "what is happening and why" in one click |
| Controls | Keyboard menus | Mouse, direct orders | Mouse first, direct selection, context orders, rebindable keys |
| Scale and speed | Slows to a crawl late in a fortress | Small colonies | 250 citizens and decades of play inside a fixed tick budget, checked by soak tests on every change |
| Long games | Worlds and sieges break the longer they run | Short arcs | Year 50 as stable as year 1: every army and party has timeouts and fallbacks, and invariants are checked in tests |
| Tedium | Lots of repeated orders | Some | Standing orders, stamps for whole rooms, a housing policy, machines that do real work |
| Threats | History-driven, but often stall | Storyteller events from nowhere | Raids are real bands from real places: a goblin warren that knows of you, marching for days, coming home with loot or not at all |

The design pillars are in [docs/design/00-vision.md](docs/design/00-vision.md).

## What is in now

- **World:** a world map from a seed (continent, rivers, lakes, rain, temperature, 10 biomes), with 250 years of family history for its people at worldgen.
- **Sites:** pick a region on the world map, look closer, and place the play area square on the real land. The ground follows its biome, with banded named stone, ores, precious metals, gems, syluvel thread at the bottom, and rivers and shores.
- **Founding:** name the colony, choose a realm and how many founders, drawn at random from its people (couples come together) and spend a points budget on supplies, tools and tame animals (the usual embark brings two picks and two axes, since miners and woodcutters work only with one in hand).
- **Colony:** digging, stairs, channels and ramps, hidden rock, priorities and blueprints, stockpiles and hauling, constructions and walls, furniture, workshops that fill a 3x3 or 3x1 footprint with recipes, orders, profiles, skill limits, burrow-only input and linked stockpiles (including a mechanic's bench), compost bins that make fertilizer and soil, mud from water on bare rock, barrels that brewing fills, boxes and barrels that make a stockpile tile hold three times as much, chests and wardrobes for what each citizen owns, beds made as items, items with quality, trees and woodcutting, farming above and below ground with seeds and seasons, cooking and brewing, hunger, thirst and sleep, bedrooms, dormitories and a housing policy, and stamps for whole layouts.
- **People:** every citizen is a person with a name, age, parents and partner. People age; elders die of old age, and the rest of the world lives on off the map. Citizens pair and have children; babies are carried by their mothers, children take on hauling and farming as they grow, and a child is never shown dying. Each folk has its own lifespan, and wounds are tracked by body part: bleeding, treatment by a doctor, and healing in hospital beds.
- **World beyond the edge:** towns of Men on meadows, river valleys and coasts, each with its own families; the world panel lists them with the days it takes to walk there.
- **Animals:** wild herds that roam and migrate, hunting, butchering and curing, taming, grazing around home and breeding. Husbandry: tame animals get hungry and need pasture or hay, and give milk, wool and eggs; industries turn hide, cloth, leather and bone into goods.
- **Weather:** daily weather (rain, storms, snow, and lakes that freeze) that shows on the top line, falls over the open ground in every view and slows walkers in snow.
- **Blood:** whoever bleeds leaves a trail where they walk, heavier the worse the wound. It dries and is gone in a few days, sooner in rain; Settings can hide it.
- **Lands:** each of the eight lands has its own ground, in patches, and its own wild plants: reeds at a wetland's water, tall straw on a steppe, ferns in a forest, heather on hills. Where another land lies beside the site the two meet along a ragged edge. The land changes through the year with its own warmth: fresh with flowers in spring, yellow where it is hot and dry, leaves that turn and fall where it gets cold, and snow that builds up on ground, roofs and trees and melts again.
- **Water:** waves roll up the coast and leave foam, lakes ripple, rivers run along their course and a dug pond lies nearly still, in every view; shallow water shows its bottom and deep water is dark.
- **Caverns:** up to three sealed cavern layers under a site, with their own plants and animals, giant mushroom trees (up to three levels, felled for wood) in groves, wild mushrooms that sprout on rough underground floor once a cavern is broken into and are gathered for food (smoothing the floor stops them), and an alert when miners break in.
- **Site finder:** map layers (Realm, Ore, Trees, Water, Warmth, Danger, Ley), a finder with eight filters (including near a beast lair and no aquifer) and a Next match button, and a panel that gives the climate in words, the soil, plants and animals, and the days to the nearest town and goblin warren.
- **Deep world (M4):** two deep rock levels under every site with magma that flows and cools to obsidian, aquifers that seep into digging, ley lines and corruption, megabeasts with lairs, and a history that keeps running: once a year the world's wars, ruins and deeds play on in the background, and the news log tells what the colony hears of.
- **Legends:** the history screen (`F8`) lists what the colony knows with search, filters and clickable names; masterworks and engravings (Engrave order on natural stone) add to the colony's own record. Statues of stone and metal show its people, beasts and deeds, and make a room finer.
- **Colony tools:** replace a wall or floor in place (Build, Replace), and a 2.5D view (`` ` ``) that shows the first level below open air, darker the further down it is. An isometric view (`Shift` + `` ` ``, or the Iso button) shows the map as turned blocks cut at the viewed level with the levels under it, creatures standing upright and tree crowns showing above the cut away from the pointer; `Shift` + `,` and `Shift` + `.` turn it a quarter each way, and pan and zoom work as in top-down; the pointer, drag boxes, stamp ghosts, links, tags and overlays follow the iso frame.
- **First person:** become one of your citizens and look through their eyes: walk, take and carry things in nine slots, eat, drink, sleep, pull levers, lock doors, dig, fell trees, build and make things at a bench by hand, give the fort its orders, or leave them on auto and ride along. The left button does the likeliest thing, and work goes on while you hold it; the right one lists the rest, and Esc goes back to the fort.
- **Society (M5):** a leader the citizens elect once a year and posts you appoint (manager, bookkeeper, broker, sheriff and librarian, `4`), petitions from walkers at the gate, a trade depot where caravans come to trade with a broker (`5`), nobles who arrive as the colony grows rich and make demands, crime and justice with a sheriff, a jail, exile, pardon and an automatic judge that jails repeat offenders longer (`6`), temples and prayer, taverns with revels and performers, a wealth meter, diplomacy and treaties with the realms, guilds, visitors and vaults.
- **Books and knowledge (M6):** scriptoriums that write books on paper, parchment or slab, copying (with copyists' slips) and translation, libraries and bookcases where citizens read and learn, books whose worth follows the writer's skill, the subject, the author and the age, wet books that dry out, a librarian who carries, copies and has books translated, people who write of their own craft, life and losses, books lost to fire, flood, rot or theft, and knowledge that grows from what the colony has read; the history screen shows only what it knows.
- **War (M7):** squads (`7`) with arms, armour, drill at a barracks and an archery range, orders and stations, an alert with levels, fighting by body part with weapons and shields, siege armies that dig or climb, ballistae and catapults with assigned crews and guard shifts, missions to other towns (`8`), wars and tribute, and a storyteller (Menu, Storyteller; also chosen when founding) that spends a threat budget so raids, sieges and sneaks come at a pace set by difficulty.
- **Machines and fluids (M8):** power from water wheels, windmills and treadmills along axles and gears to motors, pumps and screw pumps (which lift water to cisterns), bellows, millstones, querns, saws and trip hammers; belts and chutes that carry goods (turned with `R` while the belt tool is held), warehouses (a zone with a goods filter and a priority), lifts between levels, tracks, motor tracks and carts; pressure with plumbing, floodgates, grates, doors and hatches; logic with levers, pressure plates and stockpile, enemy and water sensors; cage, stone-fall and weapon traps; and heat that rots food, evaporates water and casts metal. Click a machine for its page: what it carries, why it stalls, and its buttons.
- **Auto fort and needs planner (M3b):** a Needs panel (`0`) that counts beds, food, drink, seats, stores, workshops, power and water against the colony and says what is short, each with a Fix button that previews what the auto fort would do and lets you Accept or Cancel; the Auto fort panel (`'`, or Menu) with presets (Manual, Advisor, Architect, Overseer, Full auto) and a level 0 to 3 for each of its parts (layout, dig, mining, zones, jobs, production, food, clothing, bedroom quality, housing, machines): level 1 only advises, level 2 queues changes to Accept or Reject, level 3 does them and logs them with an Undo, and each part can be limited to a dragged area. Hand-made plans are left alone. Also roles with bulk edits (`9`), a Housing panel (`;`) with ranked rules and the moves they would make, districts (burrows) with housing and spare beds, a Smooth tool for rough stone, clothes that wear out and are replaced, seats for diners, Fill area to pack copies of a stamp into a box, a sort by attention in the citizen and work lists, megafauna that arrive, hunts and can be tamed, and the First Star in the history from year 0.
- **Artifacts and magic (M9):** one in thirty is born with the gift; four schools (Embers, Deepstone, Wardings, Rot) of five spells each, cast from a Spells panel that shows charge, strain and risk before the click; ley charge per region, strain and corruption; spells learned from a teacher or an arcane book; magic items forged in four material tiers; history's artifacts reach the colony through scholars, raiders and ruins, gain legend and are identified in a library; strange moods that make named masterworks; the First Star as a real ring that lifts a skill and slowly breaks its wearer, Keepers and the order of master wizards; curses (werebeast, vampire, necromancer, undead), Rot thralls and the Wardings cure; and realms that hear where the ring is send envoys, thieves or armies for it. A citizen's card puts the First Star on or takes it off, the envoy's demand is answered Give or Refuse, and a Recover mission goes to win it back. Workshop pages choose the recipe, the ingredients and the workers by click.
- **Polish (M10):** the side panel is three hubs (People, Colony, World) with a tab strip each, and a card has its own tabs. Right-click inspects what is under the pointer, and right-click on a Work cell lowers that priority. Eight map overlays (Temperature, Rooms, Beauty, Danger, Paths, Ley, Power, Fluids) from a button row or `\`, with a legend. A level strip beside the map, name tags on citizens, and `Ctrl`/`Cmd` + `Z` to undo dig marks and build plans. Settings has a Keys page: every key can be rebound, with a DF-style preset. The Build tray has groups and a Find box. Repeat a bed or room layout and the alert list offers to save it as a stamp (Stamps tab to use, rename or delete). A Debug panel, if you turn it on in Settings, starts events and changes the fort being played. A new colony starts paused with the camera on its founders and a next-thing row that points at the top unmet need. 46 kinds of alert. An Arena on the title screen to try things out.
- **Tools and labors:** miners need a pick and woodcutters an axe (the card says when none is free; when marked trees wait and every citizen who both mines and cuts holds a pick, one of them trades for a free axe); Smithing and Medicine are labors of their own.
- **The dead:** everyone who dies on the map leaves a body. Your own go to a tomb, where family and friends come to mourn, strangers to a burial pit if you mark one, or turn to bones and are gone in a month. A slain demon falls apart into ash that a jeweler sets like a gem.
- **Goblins:** warrens breed fast and spread camps, and the other folk hunt them to keep them in check.
- **Minds:** attributes, moods, thoughts and stress, and relationships between citizens.
- **Looks and clothes:** everyone has their own face, hair, build and clothes, taken after their parents, in a portrait and on the map. Where it gets cold people own a winter set beside the normal one and change by themselves.
- **Ranks:** five ranks from settlement to capital that need wealth, people and working places; a noble brings a household, and a capital with a court brings the monarch.
- **Crafts of worth:** cut gems set in furniture, weapons and jewellery, coins with the fort's name on them, bone work from animals and great beasts, and magma forges and smelters that work twice as fast.
- **Fighting:** swords cut, spears and arrows pierce, hammers and fists crush, and a squad can arm for the foe on the map. Demons and great beasts are hard to kill and turn on almost everything.
- **Rings and wars:** every elven prince and princess has a ring of the elements with its own history, and wars between realms have a reason and an outcome the legends tell.
- **Since M10:** an auto-fort director that plans by phase; Fort plan buttons in the Build tray that place a whole fort one phase at a time; per-tile stamp steps; a Tower level stamp that stacks into a tower when the level changes during the drag; a material for every build tool, and items that keep their exact material (sturdiness, finish and room value by material); siege digging and automatic defence; a deeper embark (64 levels, three cavern layers and a magma sea); arrivals dressed for the site; great beasts bound under the caverns until someone digs to them; great monsters whose bodies are made of something (flesh, scale, iron, ice, smoke, fire and more), which changes how they fight, and a page that pauses the game and describes one when it comes; and a world history with 200 first elves and half-elves among Men and elves, towns that dig too deep and become a demon king's warren (or let up three demons), demon kings who hold an artifact of random magic, and heroes remembered for slaying one. Warrens cannot be conquered: a won raid wipes one out and brings the demon's artifact home. A town the colony conquers is left alone by the realms' wars and moves. Men and elves start 200 strong each, the realm nearest the Men is always elven, and wildbloods and orcs are born only while they stay below a share of the Men and elves.
- **Saves:** quicksave, autosave and load, by world and colony, and a Worlds screen on the title to open or delete a world or a save.

## Roadmap

**Where the milestones ended up.** M0 to M10 were planned around parity with Dwarf Fortress's fortress mode. We never reached full parity. With M10 done we decided we had enough of a base to stop chasing it and begin reshaping the game into its own vision. What comes next is chosen for what makes Ring Legends better, not for what DF has.

The milestones and their exit criteria are in [docs/design/08-roadmap.md](docs/design/08-roadmap.md). The DF systems they were planned from are in [10-df-parity.md](docs/design/10-df-parity.md), kept as a record.

| # | Milestone | State |
|---|---|---|
| M0 | Headless core | Done |
| M1 | First pixels | Done |
| M2 | Colony loop | Done: priorities grid, burrows, fire, fluids, compost, multi-tile workshops, barrels and mud; cave-ins still to come |
| M3 | Living people: skills, moods, relationships, children and aging, health | Done: lifespans, injuries, doctors, a hospital zone, attributes, moods and thoughts, relationships and husbandry |
| M4 | Worldgen and history: five peoples, history, migrants, weather | Done: weather, caverns, deep rock, magma and aquifers, ley, megabeasts, the site finder and map layers, history that runs in play, legends and replace |
| M5 | Society: nobles, justice, religion, taverns, trade and diplomacy | Done: posts, petitions, trade, nobles, justice, religion, taverns, diplomacy, guilds, visitors and vaults |
| M6 | Books: writing, copying, libraries, lost knowledge | Done: scriptoriums, copying and translation, libraries, lost books and what the colony knows |
| M7 | Threats and war: squads, raids and sieges that never stall | Done: squads, arms, alerts, sieges, engines, missions, wars and the storyteller |
| M8 | Machines and fluids: power, conveyors, mills, lifts, logic | Done: power networks, pumps and cisterns, pressure, mills and workshops, belts and warehouses, lifts, tracks and carts, signals and traps, heat |
| M9 | Artifacts and magic: learned magic, forging tiers, the First Star | Done: four schools and twenty spells, ley charge and strain, magic items in four material tiers, artifacts and inspiration, the First Star with its wearers, Keepers and the order, curses and Rot, tools claimed by miners and woodcutters, workshop pages, and the ring in the world |
| M10 | Polish | Done: hubs and tabs, overlays, undo, rebindable keys, stamp suggestions, a first-ten-minutes start, an Arena, and the performance gate |

### What comes next

From the [open issues](https://github.com/RynAgain/ring-legends/issues), roughly in order within each row. There are no dates, and the order can change.

| Area | Planned |
|---|---|
| **Goblins and raids** | Goblins who look the part ([#276](https://github.com/RynAgain/ring-legends/issues/276)); rescuing people carried off in a raid ([#277](https://github.com/RynAgain/ring-legends/issues/277)); Horde Law, goblins who take towns ([#278](https://github.com/RynAgain/ring-legends/issues/278)); trolls ([#111](https://github.com/RynAgain/ring-legends/issues/111)) |
| **Fighting and wounds** | A combat log told blow by blow, and how everyone died ([#273](https://github.com/RynAgain/ring-legends/issues/273)); real body parts, lost limbs, pain and infection ([#269](https://github.com/RynAgain/ring-legends/issues/269)); replacement limbs and eyes ([#270](https://github.com/RynAgain/ring-legends/issues/270)); a Gear tab for squads ([#275](https://github.com/RynAgain/ring-legends/issues/275)); crossbows ([#251](https://github.com/RynAgain/ring-legends/issues/251)); hydras kept out of the shelter ([#81](https://github.com/RynAgain/ring-legends/issues/81)) |
| **People** | A page and portrait for every living thing ([#265](https://github.com/RynAgain/ring-legends/issues/265)); murder as its own crime ([#204](https://github.com/RynAgain/ring-legends/issues/204)); a new look at skills ([#107](https://github.com/RynAgain/ring-legends/issues/107)) and at needs ([#159](https://github.com/RynAgain/ring-legends/issues/159)) |
| **Trade and visitors** | Caravans with real cargo from towns with real stores ([#256](https://github.com/RynAgain/ring-legends/issues/256)); visitors and traders who walk on the map ([#266](https://github.com/RynAgain/ring-legends/issues/266)); a Village that needs only a tavern ([#260](https://github.com/RynAgain/ring-legends/issues/260)) |
| **Land and weather** | More art for each kind of land ([#203](https://github.com/RynAgain/ring-legends/issues/203)); smoothed and engraved stone that looks it ([#271](https://github.com/RynAgain/ring-legends/issues/271)); snow melted for water ([#258](https://github.com/RynAgain/ring-legends/issues/258)); weather for the whole world ([#238](https://github.com/RynAgain/ring-legends/issues/238)); rain that fills ponds and waters crops ([#162](https://github.com/RynAgain/ring-legends/issues/162)); rivers that flow one way ([#66](https://github.com/RynAgain/ring-legends/issues/66)) and falling water with mist ([#58](https://github.com/RynAgain/ring-legends/issues/58), [#90](https://github.com/RynAgain/ring-legends/issues/90)) |
| **Animals** | Animals for each kind of land ([#164](https://github.com/RynAgain/ring-legends/issues/164)); cats and dogs ([#146](https://github.com/RynAgain/ring-legends/issues/146)); riding ([#165](https://github.com/RynAgain/ring-legends/issues/165)) |
| **History** | Royal weddings and alliances ([#240](https://github.com/RynAgain/ring-legends/issues/240)); disputed thrones and civil wars ([#241](https://github.com/RynAgain/ring-legends/issues/241)); named ages ([#242](https://github.com/RynAgain/ring-legends/issues/242)); plagues, disasters, faith, heroes and discoveries ([#243](https://github.com/RynAgain/ring-legends/issues/243), [#244](https://github.com/RynAgain/ring-legends/issues/244), [#245](https://github.com/RynAgain/ring-legends/issues/245), [#246](https://github.com/RynAgain/ring-legends/issues/246), [#247](https://github.com/RynAgain/ring-legends/issues/247)); ruins and battlefields with real remains ([#248](https://github.com/RynAgain/ring-legends/issues/248)) |
| **Names and magic** | Spells that make more sense ([#103](https://github.com/RynAgain/ring-legends/issues/103)); names in their maker's language ([#148](https://github.com/RynAgain/ring-legends/issues/148), [#149](https://github.com/RynAgain/ring-legends/issues/149)); magic items and magic buildings only from those born with the gift ([#163](https://github.com/RynAgain/ring-legends/issues/163), [#166](https://github.com/RynAgain/ring-legends/issues/166)); gems and jewellery, the last part ([#218](https://github.com/RynAgain/ring-legends/issues/218)) |
| **Building** | Bridges that turn or lift as one building ([#147](https://github.com/RynAgain/ring-legends/issues/147)); mine and large tower stamps ([#160](https://github.com/RynAgain/ring-legends/issues/160), [#161](https://github.com/RynAgain/ring-legends/issues/161)) |
| **Auto fort** | A 250-person fort planned from the start and built in phases ([#131](https://github.com/RynAgain/ring-legends/issues/131)); work priorities by need and skill ([#207](https://github.com/RynAgain/ring-legends/issues/207)); enough drink on dry sites ([#186](https://github.com/RynAgain/ring-legends/issues/186)); gates that stay put ([#200](https://github.com/RynAgain/ring-legends/issues/200)) |
| **Speed and screens** | Smoother isometric view ([#173](https://github.com/RynAgain/ring-legends/issues/173)); fewer slow moments in large forts ([#214](https://github.com/RynAgain/ring-legends/issues/214), [#183](https://github.com/RynAgain/ring-legends/issues/183), [#140](https://github.com/RynAgain/ring-legends/issues/140), [#142](https://github.com/RynAgain/ring-legends/issues/142)); alerts that do not pile up over the map ([#15](https://github.com/RynAgain/ring-legends/issues/15)); panels that show more on small windows ([#184](https://github.com/RynAgain/ring-legends/issues/184), [#254](https://github.com/RynAgain/ring-legends/issues/254)); water depth in numbers ([#232](https://github.com/RynAgain/ring-legends/issues/232)) |
| **First person** | More to do as a citizen of your own fort ([#177](https://github.com/RynAgain/ring-legends/issues/177)) |
| **After 1.0** | [Adventure mode](#adventure-mode) ([#174](https://github.com/RynAgain/ring-legends/issues/174)) |

Also wanted, without an issue yet: several settlements in one world, retiring and reclaiming them, scripting, more schools and mythic artifacts, a grid editor for stamps, a framed Help and History, and undo for more than dig marks and build plans.

## Fortress mode

Fortress mode is the main game, and everything above serves it. You found a settlement on a site you pick, and you dig, build, farm, craft and defend it through the years, while the world around it carries on. The plan for 1.0 is no longer parity with DF's fortress mode, but a game with its own strengths: legible systems, a stable long game, real machines, books that carry knowledge, and learned magic. A lost colony is not the end: new settlers can be sent to reclaim the site, and the ruins of the old one stay where they fell.

## Adventure mode

Adventure mode, playing one person in the world, is planned for after 1.0. The world is built for it from the start:

- **Same world, same people.** You play someone from the register, with real parents, a home town and grudges, in the world your fortresses lived in.
- **Travel like everyone else.** You cross the world map over days by the same travel rules as migrants and raiding parties, and meet those parties on the road.
- **Your fortresses are places.** Retire a fortress and it lives on as a settlement in the world. Later you can walk into it as an adventurer, meet the grandchildren of its founders and read the books its scholars wrote.
- **Stories carry over.** What you do as an adventurer goes into the same history, so a later fortress may be raided by the warren you robbed, or welcomed by the town you saved.

## Play

Download the zip for your system from the [releases page](https://github.com/RynAgain/ring-legends/releases), unzip it and run `ring-legends`. The builds are not signed yet, so the first time macOS says it cannot check the developer (right click the file, then Open) and Windows shows SmartScreen (More info, then Run anyway).

Or build it from source with [Rust](https://rustup.rs):

```sh
cargo run --release -p game
```

On Linux, install `libasound2-dev`, `libudev-dev`, `libwayland-dev` and `libxkbcommon-dev` first.

The title screen starts a **New world**: pick a seed and a world size, then a site and play area, then name the colony and choose its founders. **Continue** and **Load** pick up a saved colony. Press `F1` in the game for the full key list; it is built from the same table the game reads keys from.

| Input | Action |
|---|---|
| Left drag | Use the current tool. Change level mid-drag for a 3D box |
| Left click (Select) | Select a citizen; their labor buttons appear |
| Toolbar | Pick a category (Dig, Zones, Build, Orders, Animals, Stamps) to show its tools; Build hides the rarer workshops behind "+N more". Land tools include fertilizing plots and spreading soil, and zones include the hospital. Options such as priority show only for tools that use them |
| Menu button, `Esc` | Menu: Save, Load, Settings, Help, Debug, Title screen. `Esc` steps back one level, and opens the menu when there is nothing to step back from |
| `F12` | Show or hide debug details (tile coordinates, ids) |
| Citizen card | Click a citizen for their card: injuries, needs, skills and labors; toggle Doctor there |
| `4`, `5`, `6`, `7`, `8` | Posts, trade, justice, squads and missions panels |
| Spells (bar button) | Each gifted citizen with their strain and spells; a Cast button shows its charge, strain and risk, or why it cannot be cast now |
| Citizen card, the First Star | Put on, Take off or Wrench off the First Star for the selected citizen; the envoy's card has Give and Refuse |
| Workshop page | Click a recipe to switch to it, ingredients to allow or forbid them, Choose workers to allow citizens, the kind of wood or stone an order takes, and the orders and keep buttons; recipes and ingredients show how much the bench can take now |
| Title, Worlds | Pick a world, then Delete to Manage it: delete one save or the whole world, each asked for twice |
| `0`, `9`, `;`, `'` | Needs, roles, housing and auto fort panels. Needs rows and alerts carry a Fix button that previews the change; Accept or Cancel it. The Work tray has the Smooth tool; the Stamps tray has Fill area |
| Menu, Storyteller | Difficulty, pause threats, the threat budget and the storyteller's log |
| `F8`, `F10` | History (legends) and the news log |
| `` ` `` (Backquote) | 2.5D view: show the ground below open air, darker with depth |
| `F2`, `F3`, `F4` | Citizen list (click a citizen to select and centre on them), stock, world (towns, how many days away and which way) |
| Right click | Cancel the drag, or back to Select; on the map with nothing to cancel it inspects the tile or person; on a Work cell it lowers the priority |
| Hubs (bar), tabs | People, Colony and World hubs, each with tabs; the old panel keys open the same pages |
| `\`, overlay buttons | Cycle the map overlay (Temperature, Rooms, Beauty, Danger, Paths, Ley, Power, Fluids, off); the legend shows what the colours mean |
| Level strip | Click a level beside the map to go there |
| `Ctrl`/`Cmd` + `Z`, Undo button | Take back the last dig marks or build plans that no one has started |
| Settings, Keys | Click a row then press a key to rebind it; Reset and DF-ish presets; clashes are marked |
| Settings, Name tags | Names over citizens: off, selected, all |
| Build, Find | Type to narrow the Build tray; groups split it by kind |
| Alert list, stamp card | Save as stamp or Dismiss when a repeated layout is offered; the box is outlined on the map |
| Title, Arena | A sandbox colony with a tool panel to place citizens, animals, items and goods, and to step time |
| Wheel, `G` / `Z` | Zoom; type a level or zoom percent |
| Shift + wheel, PgUp / PgDn, `.` / `,` | Change level |
| WASD, arrows, middle drag | Pan |
| `Space`, `1` `2` `3` | Pause, speed |
| `M` `U` `H` `R` `E` | Mine, stairs, channel, ramp, remove stairs and ramps |
| `X`, `P`, `V`, `B` | Cancel, set priority, activate plans, plan only |
| `-` / `=`, `O`, `T` | Priority for new designations, ore or vein selection, box or paint |
| `K`, `L` | Mark or clear stockpile tiles |
| `Y`, `]`, `C` | Stamp tool, next stamp, capture a stamp. With the stamp tool, `R` rotates and `F` mirrors |
| `Q` | Build; press again for the next piece: bed, workshops, wall, chair, table, depot, offering place, then the M8 machines (axles, wheels, pumps, belts, lifts, tracks) and traps. With a belt piece held, `R` turns it. The Build tray also has Replace, to swap a wall or floor for new material, and the Orders tray has Engrave |
| `I`, `J` | Zones (bedroom, dormitory, hospital, pasture, temple, tavern, jail, guildhall, library, barracks, archery range, warehouse, clear); give a bedroom to the selected citizen |
| Shift `X`, Shift `F`, Shift `T` | Fell trees, farm plots, animal orders (tame, slaughter, clear) |
| Shift `=` / `-`, Shift `]` / `[` | Workshop queue count of the last line, keep line of the recipe worked (the workshop page edits every line) |
| Shift `J`, Shift `K` / `L` | Workshop profile; link input or product stockpiles |
| `F5`, `F9` | Quicksave, load the quicksave. The game also autosaves every 5,000 ticks (about 8 minutes at normal speed). Worlds and their colonies live in `~/.ring-legends/worlds/` |
| `N` | Arena only: spawn a citizen |

## Build and test

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo run --release -p tools --bin soak -- --seeds 8 --ticks 20000 --max-p99-ms 4
```

| Crate | Purpose |
|---|---|
| `crates/sim` | Headless, deterministic simulation: world map, ground, people, the colony, commands and invariants. No graphics |
| `crates/game` | Bevy client: title, world, site and founding screens, map rendering with z-slicing, HUD, panels and tools |
| `crates/tools` | `soak` harness: many seeds and ticks with random orders, invariant checks and tick-time percentiles |

Releases are built by GitHub Actions when a version tag is pushed (see [CONTRIBUTING.md](CONTRIBUTING.md#releases)). Tests, clippy, soak runs and mutation checks run on GitHub Actions for every push to `gate/**` branches and `main`.

## Design

The design docs are in [docs/design](docs/design/README.md). Each one is a living proposal, updated in the same commit as the code that changes it.

## Contributing

Contributions are welcome: bug reports, ideas and pull requests. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first: it has the contribution terms, the rules the code keeps and the checks every pull request passes. Bigger changes start as an issue.

## Credits

See [CREDITS.md](CREDITS.md), also on the title screen. Ring Legends is built with [Bevy](https://bevyengine.org); the licences of every library it uses ship with each release.

## License

Copyright (c) 2026 Ryan Satterfield. All rights reserved. Ring Legends is not open source: the source is public so you can play it, read it and help make it. You may download the official releases or build from source, and play for personal, non-commercial use, and fork it to send contributions. Anything else, including sharing builds, needs permission. See [LICENSE](LICENSE).
