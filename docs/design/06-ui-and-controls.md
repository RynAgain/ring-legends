# UI and controls

Goal: a DF-depth game you can play with a mouse within 10 minutes.

## Principles

1. **Click anything, learn everything.** Every tile, citizen, item and building opens an inspect panel. Deep details are one level in, never in a separate mode.
2. **Every "no" explains itself.** Idle citizens, stalled jobs and unhappy moods all show their cause from the sim's own rejection logs and mood sources.
3. **Direct control when you want it.** Select citizens and right-click for context orders (RimWorld-style). Draft for combat.
4. **No menu mazes.** A bottom bar for the top-level categories (Orders, Build, Zones, Work, Knowledge, Legends). Designations are drag rectangles. Everything is searchable with `/`.

## Views

| View | Purpose |
|---|---|
| Map | Main play. Z-level slicing with a faded ghost of the level below and above, a toggle for x-ray cut-away |
| Work grid | Citizens x job types priority grid |
| Knowledge | Library catalogue, what the settlement knows, who knows what, what is lost |
| Legends | Timeline, world map overlays, figure and artifact pages, all limited to what you know |
| Overlays | Temperature, fluids, rooms, beauty, danger, paths, ley lines |

## Controls

- Mouse first. Left select or drag, right context menu, wheel zoom, middle-drag pan.
- Rebindable keys for everything, with DF-ish defaults available for veterans.
- `PgUp`/`PgDn` or `Shift+wheel` for z-levels.
- Every number on the HUD you might want to set (level, zoom) can be clicked and typed into. `Enter` applies, `Esc` cancels.
- Designations carry their options on the tile: a priority digit in the corner, and plans drawn as a border with no fill.
- Game speed: `Space` pause, `1` `2` `3` speeds.
- Undo for designations and build orders until work starts.
- Controller support later (Bevy input makes this feasible, see Wizard Ball).

## Alerts and logs

- Alert stack (RimWorld-style) for things needing action: starving, raid, idle, artifact inspired.
- Event log filterable by type, with every line linked to its entity.
- Combat log collapsed to one summary line per fight, expandable to blow-by-blow.

Status: a first alert stack is in, top right. It lists recent deaths (for 1,500 ticks), citizens urgently or critically hungry, thirsty or tired, food or drink below 10 units a citizen, and citizens idle for 300 ticks or more, so the gaps between jobs do not raise it. Urgent alerts are red, others amber, and clicking one with a place moves the camera and level there. The event log comes later.

## Art direction

- HD pixel art is the main look: 16x16 pixel tiles, readable silhouettes, a limited palette per biome.
- HD ASCII is a second render mode the player can switch to: the same map drawn as crisp glyphs, one per tile, coloured by material and state. Both modes read the same sim state, so the renderer has to keep what a tile shows separate from how it is drawn.
- Citizens are small, but equipment and state (wounded, drafted, inspired) read at a glance.
- Built on the `pixel-art` crate approach from Wizard Ball (procedural sprites and themes) until hand-drawn assets exist.
