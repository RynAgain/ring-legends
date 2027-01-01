# Machines and automation

In DF, machines mostly pump water and drop rocks. Here they do real work, and they are how a colony grows past the point where hand labour becomes a slog.

## Power

| Source | Notes |
|---|---|
| Water wheel | Needs flowing water (from the fluid sim) |
| Windmill | Output follows the weather sim |
| Animal treadmill | Needs fed animals |
| Ley engine | Late game. Needs a ley site and a Deepstone or Embers caster to start |

Power moves along axles and gears as a network. The overlay shows supply, demand and where it is lost.

## Machines that do jobs

| Machine | Replaces |
|---|---|
| Conveyor and chute | Hauling along fixed routes |
| Mill, saw, trip-hammer | Grinding, cutting planks, basic forging. Faster than hand work, lower quality cap |
| Bellows | Fuel-efficient furnaces |
| Pumps and sluice gates | Irrigation, cooling, moats |
| Lift | Moving goods and people between z-levels |
| Traps and gates | Defence, driven by the same logic network |

## Logic

Levers, pressure plates and simple sensors (stockpile full, enemy in zone, water level) wire into machines. That gives automation without a programming language: "when the grain bin is full, stop the mill".

## Rules

- Machines never act on hidden state. Every machine's inspect panel shows input, output, power and why it is stopped.
- Machines are entities in the same job and item systems, so performance rules (see 07) apply.

## Status (M8, built; save version 37)

Each section below says what is in and what is not. Every piece can be built, inspected and wired with the mouse; keys are shortcuts only.

- **Power: built.** Axles and gears join into networks (rebuilt only when a piece is built or removed; supply is read every 10 ticks, nothing is saved). Sources: water wheel 10 units (water 2 or deeper beside it), windmill (calm 0, breeze 4, gale or storm 10, none under a roof, one roll per day), treadmill 3 (a fed tame animal within 2 tiles on the same level). Loads: test motor 5, pump 5, screw pump 2, powered workshop 5, bellows 5, belt 1, lift 3, motor track 2. Short supply slows every machine on the net by the same share, never below 25 percent; with no supply they stand still. An axle or gear loses 1 unit per 10 tiles of it. An inspect page for each piece says supply, demand and why it is stopped ("No axle", "No power"), and the power overlay shows nets. Not built: ley engine (late game), per-tile rotation, fuel.
- **Pressure and plumbing: built.** Pipes form runs; water in a run rises to the top level of the lake, river, well or cistern touching it, with no loss over any length, and comes out at run ends. A frozen lake feeds nothing. Floodgate (shut cuts a run), grate (always passes water and always bars every walker: citizens, animals, giants, monsters and raiders; it has no open state and levers do not drive it), door and hatch (locked bars walkers and raiders; a hatch sits on a stair). Levers, plates and sensors shut and open them. Not built: true pressure and flow rates, and sealing an aquifer by wall is untested.
- **Signals: built.** Pressure plate (raiders and monsters, never citizens), stockpile sensor (on at 90 percent of what its tiles hold, boxes and barrels counted; a warehouse counts as one store), enemy sensor (raider or beast in a zone, else a 5-tile box), water sensor (depth at least a level, 1 to 7). Sensors poll every 20 ticks. A sink with several sources is on when any source is. Spike, cage, stone-fall and weapon traps fire on a rising edge; a trap can be set to rearm by hand. Not built: AND gates, a wire graph, a logic language.
- **Pumps and cisterns: built.** Pump (5 units, lifts 6 a pass) and screw pump (2 units, lifts 3, a citizen cranks it at half speed with no power) draw from a lake, loose water, a seep or a wet pipe and lift one level into a pipe run, a cistern or the tile above. A pump on a seep drains it. A cistern holds 100 units, is a well and a pipe source while it holds any, loses 1 unit per drink and 1 per 50 ticks to an open pipe end, and is saved. A plot beside a wet pipe end ripens faster. Not built: sluice-driven moats, evaporation of cisterns.
- **Mills: built.** Millstone (grain to flour), saw (logs to planks) and trip-hammer (metal goods, never better than Fine) are workshops on a power net: a citizen loads the order and leaves; the machine takes a third of the hand time at full power, needs no skill and gives none. A bellows beside a forge or smelter speeds it by half. The quern is the hand millstone. Not built: the trip-hammer's quality cap is not tuned.
- **Temperature: built.** One value per 16 by 16 chunk per level, every 100 ticks: open sky follows the day, underground sits near half the yearly average. Working forges, smelters, kitchens, smokehouses, fires and magma warm chunks within 5 tiles (cap +40). A pile in a chunk under 10 degrees rots half as fast (a cellar). Shallow water under open sky evaporates in summer. A forge or smelter within 2 tiles of magma works twice as fast and stacks with bellows; with magma and water within 2 tiles it also casts obsidian (1 magma and 1 water make 2 blocks). Magma forges and magma smelters need that magma to work at all (see 03). Not built: heat that harms people, cooling.
- **Conveyors: built.** Belt tiles carry one stack a tile every 10 ticks at full power and a chute drops it one level; a belt ends in a stockpile or in a workshop with a waiting order. Backed-up belts stall and never drop goods; empty belts cost nothing. A warehouse is a stockpile zone of 4 tiles or more with one filter and a priority (2 fills first). Not built: splitters, sorting, belts across levels except by chute.
- **Traps: built.** Cage (catches one raider or wild animal; a citizen carries a raider to a free jail cell, a beast is let go wild or tame by button; a released prisoner adds a history line and 2 standing), stone-fall (needs a stone, hits its tile and four sides), weapon trap (3 hits a trigger, wears out after 12 uses). A hauler loads them. A citizen on a trap's tiles when a raider, beast or lever springs it is hurt too; one it kills is logged as `Death::Trapped` ("a trap"), not `Slain`, so it does not start the director's recovery window, and one who bleeds out from the wound later is logged as blood loss, as any bleeding is. Save version 74. Not built: ransom, tuned damage numbers.
- **Lifts and minecarts: built.** A lift is a column of lift tiles on power; citizens step between running tiles at 20 ticks a level, and raiders, beasts and monsters pay the same. A cart (2 wood and 1 metal, taken from stockpiles at placement) holds 10 units and rolls on track; motor track moves it on power, plain track needs a citizen pushing. At a stop beside a stockpile it unloads and rolls back. A cart rides a running lift to the first other level with track. A moving cart hurts raiders it rolls onto, never anyone else. Not built: citizens riding, a return trip through a lift, a build job for carts.
