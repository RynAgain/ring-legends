# Vision

## One line

Run a settlement in a world with real history. Every book your scholars write, every artifact your smiths forge, and every grudge your people carry comes from things that actually happened in the simulation. The game shows all of it on a clear, controllable screen.

## Pillars

1. **Deep simulation, legible surface.** Simulate as much as DF does, but every system must answer "what is happening and why" in one click. If the player cannot see a system, it is not finished.
2. **The world writes the story.** No hand-authored lore. Worldgen simulates centuries of civilizations, wars, migrations and discoveries. Play continues that same history. The setting *is* the generated history (see 02).
3. **The colony loop is the game.** Building, feeding, defending and growing a settlement in a living world is the main draw. Everything else serves it.
4. **The world stays healthy.** Year 50 must be as stable as year 1. Wars, sieges and migrations work reliably, and the world never decays into broken state (see 07).
5. **Runs well at scale.** 200+ citizens, thousands of items and decades of play without the game slowing down. Performance is a design constraint, not a polish pass (see 07).
6. **No tedium.** If the player does the same order ten times, the game should offer a standing order, a template or a machine for it (see 06, 09).
7. **Machines do real work.** Power, conveyors, mills, lifts and logic, not just pumps and rock drops (see 09).
8. **Controls that do not fight you.** Mouse first, RimWorld-style direct selection and context orders, rebindable keys, no menu trees to dig a hole (see 06).

Supporting systems that add depth and long-term goals:
- **Books and knowledge** (see 04): skills, history and magic travel in books that can be lost forever.
- **Rare, learned magic and artifacts** (see 05), including the First Star, an indestructible ring every world begins with.

## What we take from each inspiration

| From | Keep | Leave behind |
|---|---|---|
| Dwarf Fortress | Worldgen with history, z-levels, materials, strange moods, emergent stories, "losing is fun" | Hidden mechanics, keyboard menu mazes, late-game FPS death, buggy wars and sieges, worlds that break the longer they run, machines that do little, tedious micro-management, legends you can only read in an external viewer |
| RimWorld | Readable pawns, direct control, work priority grid, alerts, storage with filters and priorities, a storyteller paces events | Shallow history, small scale, a single flat map |
| High-fantasy epics | Tone: ancient ruins, lost lore, cursed rings and blades, long journeys, the weight of old wars | Any specific names, places or text (see IP) |

## Audience

Players who bounced off DF's interface but love its stories, and RimWorld players who want more depth and a living world.

## Scope

Ring Legends plans feature parity with DF fortress mode. Every DF system is listed in [10-df-parity.md](10-df-parity.md) with a milestone.

## Non-goals for 1.0

- Adventure mode (playing one person from the register in the same world). Planned after 1.0, so keep the data model ready for it: people, settlements and travelling parties (see 14) are what an adventurer walks among, and a retired fortress becomes a settlement they can visit.
- Multiplayer.
- 3D rendering. It is a 2D pixel game with z-level slicing.
- Hand-authored campaigns or quests.

## IP rules

Ring Legends is original work. We borrow genre mechanics, which are not protected, but never names, text, art, sounds or data from Dwarf Fortress, RimWorld, Tolkien's works or any other property. Never decompile or copy another game's code or data files. Generated names come from our own syllable and grammar tables. "The First Star" (elvish Anisylu, from our own roots) is our own name for the ring. Do not use any name or text from Tolkien or another author's world.
