# Management scaling

Goal: a colony of 250 is no harder to run than a colony of 20. The player's work grows with the number of *decisions*, not the number of citizens.

DF asks the player to place, furnish and assign every bedroom, and to set labours per citizen. That is fine at 7 citizens and miserable at 150. RimWorld caps colonies small partly for this reason. We want large colonies, so the tools change as the colony grows.

## Span of control

| Population | How the player works | Main tools |
|---|---|---|
| 1 to 20 | Hands on. You know everyone by name | Direct orders, per-tile designations, per-citizen work grid |
| 20 to 80 | You manage groups | Roles (miner, hauler, cook) instead of per-citizen labours, stamps, standing orders |
| 80 to 250+ | You set policy and handle exceptions | Districts, housing and work policies, the needs planner, alerts only when a policy cannot be met |

Nothing is locked by population. All tools exist from day one. The UI suggests the next tier when it notices repetition, for example "you placed 6 bedrooms by hand: save it as a stamp?".

## Stamps

A stamp is a saved plan for an area that does every step of a room or block, not just one designation.

### Layers

A stamp is a grid of cells relative to an anchor. Each cell can carry any of these layers, applied in order:

1. **Dig:** floor, stairs, channel, ramp, remove (the M1 dig kinds).
2. **Smooth and engrave:** which walls and floors to finish. A wall is worked from the floor beside it, or from the floor cornering it (the inside corners of a dug room).
3. **Construct:** walls, floors, doors, fortifications where there is no rock.
4. **Furniture:** bed, cabinet, chest, table, chair, light, and so on. Each is a request for "any bed of at least this quality", not one specific item.
5. **Zone:** bedroom, dormitory, dining hall, office, stockpile with its filter, and so on.
6. **Assignment rule:** who the room is for (see Housing policy). A stamp never names a citizen, so it stays reusable.

Every layer becomes ordinary jobs on the job board, with the stamp's priority. Later layers wait for earlier ones in the same cell (furniture waits for the floor to be dug), so one stamp is one order from the player.

### Placing stamps

- **Single:** click to place, `R` rotates, `F` mirrors. Cells that do not fit (an aquifer, a wall already there, another room) are shown in red with the reason before you commit.
- **Repeat:** drag out a line or a rectangle and the stamp repeats along it. The HUD shows the count ("12 bedrooms").
- **Fill an area:** select a region and a target ("30 bedrooms" or "as many as fit"). The planner lays out rooms and corridors, keeps a walkable path to every door, and shows the result as a blueprint. You edit or accept it.
- **Blueprint first:** placed stamps start as blueprints (M1 already supports this) unless you turn that off. You see the whole project, its cost in jobs and materials, and activate it when ready.
- **Material:** picking a piece in the Build menu, by click or key, opens the material page for it: Any, then what is in stock of what it takes, one list for each of its two parts. The choice holds until a piece is picked again and starts at Any each time. Pieces set up from a finished item have no page. Stamps and Fill an area share one material of their own. Builders bring only the chosen material, and the site waits for it. Floors can be laid on bare soil. A wall or floor that would leave a citizen in a pocket of 4 tiles or fewer, cut off from a region twice its size, is not finished: the site is dropped.

### Making stamps

- **Capture:** box-select a built room and "save as stamp". It records what is there: dug shape, smoothing, constructions, furniture types, the zone. It drops the specific items and the specific owner.
- **Stamp editor:** a small grid editor with the same tools as the map. Layers can be toggled. Set an anchor and the door cell.
- **Variants:** a stamp can list options per cell ("cabinet or chest"), so it works with whatever is in stock.
- **Library:** stamps are saved per player, not per world, in `~/.ring-legends/stamps/`. Each is a plain text grid, one block of rows per level, so it can be read, shared and modded by hand. Ship a starter set: bedroom, family suite, dormitory, dining hall, workshop bay, stairwell, corridor, tower level.

Status: the dig and stockpile layers, capture, rotate, mirror, repeat placement and the text library are in (`sim::Stamp`, `assets/stamps/`). A stockpile cell on rock waits for its dig. Beds, bedroom and dormitory zones exist (`sim::Furniture`, `sim::Zone`), with first-sleep claiming. Stamps have a `rooms` grid per level for beds and zones: a bed on rock waits for its dig and then becomes a construction site, and each connected patch of one zone kind places as one zone over its box, so two zones that touch capture as one. The starter bedroom, bedroom row and dormitory stamps carry beds and zones. A first housing policy is in (`sim::Housing`): an ordered list of rules, for now "citizens with a labor first" (roles stand in for rank) and seniority. Whenever rooms, rules, citizens or regions change, free bedrooms with a bed go to citizens without one in rule order, each to the nearest room they can walk to. Nobody is moved out for a higher-ranked citizen. A bedroom given by hand (`Command::AssignBedroom`) is locked to that citizen until freed. Citizens no longer claim rooms when they first sleep. Families, districts, workplaces and flagging unhappy moves wait for those systems. Construct layers (walls, floors) come next. Gate M3b: management scaling is built as an auto fort and a needs planner. The Needs panel (0) rates beds, food, drink, seats, workshops, stores, jobs, power and water against what the colony wants, per district for beds, and every gap has a Fix that previews its plan and applies on Accept. Stamps carry walls, doors, any furniture, smoothing and engraving; the Fill area tool packs a stamp over an area with corridors. Roles (9) bundle labors with bulk edits and box select. The Housing panel (;) holds ordered rules, the moves they would make and who is held out; burrows are districts with a name, a housing override and spare beds. Citizens eat at a seat when the colony has one, smoothing and clothes (wear, Ragged) affect mood. The Auto fort panel (') sets a level 0 to 3 for each part (Layout, Dig, Mining, Zones, Jobs, Production, Food, Clothing, Bedroom quality, Housing, Machines, Defence) or a preset: level 1 advises, 2 queues changes to Accept or Reject, 3 applies them and logs them, with Undo for each. A hand change always wins over auto. Alerts show gaps with a Fix; when auto is on it the gap reads "(auto)" and leaves the alert stack. M10 status: built. Stamp suggestions: when a box of 10 tiles holds 6 beds or bedroom tiles, or 4 of another kind, a card in the alert list offers Save as stamp or Dismiss; the offered box is outlined on the map. Save asks for a name (Save, Cancel). A Stamps tab lists the library with Use, Rename and Delete. Not built: a grid editor for stamps; edit a stamp by hand in its text file. The auto fort has a director (AUTOFORT-DIRECTOR.md): a phase (Found, Settle, Grow, Fortify, Deep) read daily that sets room and dig caps and spare beds, a Favour setting per room kind (Surface, Dug-in, Mixed) that orders the levels rooms go on, and a Defence part (L1 advises on ways in and a shelter, L2 queues, L3 sets the shelter and the auto alert). The Auto fort panel shows the phase and why, and the Favour buttons. At L3 Defence puts a hatch and lever on the main stair and spike traps behind it from Settle on, and walls off the other ways in from Fortify on; an auto alert shuts that hatch once the civilians are in and opens it when it lifts. Stamps plan each tile's steps from what is there (dig, floor, walls, door, roof), shared by the preview and the auto fort Layout; refused tiles show red with a reason. A wall, door or piece of furniture on a tree is not refused (#137, #178): placing the stamp marks that tree for felling and the piece waits until it is down (see Orders over a tree in 03). The colony's own layout search and way-in walls still keep off trees. A room outline also walls a ring tile that is rock under open air with a dig to floor still waiting; the wall goes up once the rock is out, and rock that stays or lies under rock is left as it is. Placing a Bedroom or Office stamp asks Assign to (citizens without one first, Leave for Housing). The Build tray has a Rooms group of the 17 starter stamps.

Towers: the Tower level stamp is one level (floor, walls, a door and a stair in the same corner of every copy). A stamp with a stair and walls on a floor of its own stacks: change level during the drag and it repeats upward, once for each of its heights the drag covers. It can also be placed one level at a time on a finished one. In open air the stair and floor are built, not dug, and a door above the ground is wall, so only the ground level has a way in. A level's floors and walls wait for the ones under it (its stair may go up first), and within a level floors go down before walls, so builders can always reach the work. A floor or stair with nothing under or beside it to hold it is refused.

## Housing policy

The player decides rules, the sim assigns rooms.

- **Who gets what:** by rank or position first, then families together, then everyone else. Each rule is a line in a policy list the player can reorder.
- **Where:** near a citizen's workplace, near family, or in a named district.
- **When:** new migrants, births that grow a family, deaths and departures all trigger reassignment through the same rules. Reassignments that would make someone unhappy (losing a better room) are flagged instead of done silently.
- **Manual wins:** a room the player assigns by hand is locked to that citizen until unlocked.

The same pattern covers offices, tombs, dining seats and workshop benches.

## Needs planner

A screen that compares what the colony has with what it needs, now and for the next migrant wave.

| Need | Shows | One-click fix |
|---|---|---|
| Beds | Beds and bedrooms vs population, plus expected migrants | Place N bedroom stamps in a chosen area as a blueprint |
| Food and drink | Days of stock at current use, trend | Add or raise a standing order |
| Seats | Dining and meeting seats vs peak use | Extend the dining hall stamp |
| Clothes | Citizens due a normal and a winter set vs spare ones, and the days to the cold once winter sets are short within 30 days of it | Turn a loom or tannery to them, and plan one where there is neither but cloth or leather lies in stock |
| Workshops | Queue length and idle time per workshop type | Place another workshop bay |
| Storage | Fill level per store tier | Expand a store |

Every fix produces a blueprint or a standing order the player can review. The planner never builds on its own unless the player opts in per need ("always keep 10% spare beds").

## Groups instead of individuals

- **Roles:** a role is a named set of work priorities ("Miner", "Hauler", "Cook"). Assign citizens to roles, and edit the role once instead of 40 rows of the work grid. Citizens can hold several roles in order.
- **Districts:** named areas (burrows in DF terms) with their own stores, housing and work. A district can run its own policies, so a mining outpost manages itself.
- **Bulk select:** box-select citizens or filter ("all idle", "all without a bed") and act on all of them.

## Management by exception

At 250 citizens the player should mostly see what is wrong, not what is fine.

- Alerts fire when a policy cannot be met ("3 citizens have no bed: no bedroom stamp area left"), each with a jump-to and a fix button.
- The citizen list sorts by "needs attention" first.
- Routine events (a room reassigned, a stamp finished) go to the log, not the alert stack.

## Performance

The 07 targets hold at 250 citizens: sim tick p99 under 4 ms. The management tools add little cost because:

- Stamps and plans turn into ordinary jobs. There is no per-tick stamp logic.
- Layout planning ("fill this area with 30 bedrooms") runs once when asked, on the client, and its output is ordinary `Command`s. Replays stay deterministic because the commands are recorded, not the planner.
- Housing reassignment runs on events (arrival, death, room finished), not every tick.
- The needs planner reads counters the sim already keeps (stock screen, open jobs per priority).

## Milestones

- **M2:** stamps with dig, construct, furniture and zone layers; capture and the stamp editor; repeat placement; roles; bulk select; housing policy for bedrooms and dormitories.
- **M3:** smoothing and engraving layers, fill-an-area layout, the needs planner, districts.
- **M5:** policy rules for positions and nobles, offices and tombs.
- **M10:** suggestions ("save as stamp?"), polish, the starter stamp library.
