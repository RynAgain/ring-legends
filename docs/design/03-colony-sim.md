# Colony simulation

## Citizens

- **Body:** parts with tissues and materials, wounds, pain and bleeding. As deep as DF, but shown as a readable paper-doll.
- **Prosthetics:** DF stops at crutches. Here, lost limbs can be replaced. A prosthetic is a crafted item with a material and quality, fitted by a doctor in surgery.
  - Wooden pegs and hooks are cheap and restore some movement or grip.
  - Metal limbs from a skilled smith or mechanic restore more. Quality sets how much, and a masterwork hand can match a real one for most work.
  - Magic limbs follow the forging rules in 05, so they need a smith-mage and a strong enough material. A tier 4 star-iron arm might be stronger than the original.
  - Citizens have thoughts about their prosthetic (proud of a fine one, ashamed of a crude one). Prosthetics wear, can break in combat, and keep their own history like any item.
- **Mind:** personality traits, values, relationships, memories (tied to real events), and mood from recent thoughts. Every mood modifier is listed with its source.
- **Skills:** learned by doing, reading or being taught. Skills rust when unused.
- **Needs:** food, drink, sleep, social, faith, beauty, *knowledge* (scholarly types get unhappy without books).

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

## Fluids, temperature and environment

- Water and magma use cellular automata with sleep regions. Only chunks with moving fluid run.
- Temperature is coarse per region and fine only near heat sources.

## Less tedium

DF's depth often turns into repetitive orders. Every repeated chore needs a shortcut:

- **Standing orders:** "keep 20 meals", "keep 5 picks", "always tan hides". The work system queues jobs to hold the target.
- **Templates:** save a room or building layout (a bedroom block, a forge hall) and stamp it.
- **Bulk actions:** drag to assign beds, set work priorities by role, equip a whole squad from a loadout.
- **Sensible defaults:** new citizens get priorities from their best skills. New stockpiles get common filters.
- **Machines** take over fixed hauling and processing (see 09).

## War and invasions

DF sieges were notoriously unreliable: armies stalling at the map edge, broken pathing, wars that never resolved. Our rules:

- **One army model** used by worldgen history, background sim and on-map sieges, so behaviour stays consistent.
- Armies have a **goal** (loot, capture an artifact, destroy, conquer), a **plan** (march, siege, assault, retreat) and **morale**. Each state has a timeout and a fallback, so no army can get stuck.
- Siege pathing uses the same reachability system as citizens. If the settlement is sealed, attackers dig, build ladders or starve you out, and the player can see which.
- Wars end. Peace, tribute, surrender and exhaustion are real outcomes, recorded in history.
- Soak tests run sieges headless across seeds and fail if an army stalls for more than one in-game day without a state change.

## Threats and combat

- Raids, sieges and monsters are driven by history: who hates you, who wants your artifacts, who knows where The One is.
- A **storyteller** paces events (RimWorld-style) but only picks from what the world state allows. It never spawns threats from nothing.
- Combat is part-targeted with materials (DF-style), and the log is readable and collapsible.
