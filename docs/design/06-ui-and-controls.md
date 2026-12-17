# UI and controls

Goal: a DF-depth game you can play with a mouse within 10 minutes. Every panel, menu and key follows the rules in [16-ui-style-guide.md](16-ui-style-guide.md).

## Principles

1. **Click anything, learn everything.** Every tile, citizen, item and building opens an inspect panel. Deep details are one level in, never in a separate mode.
2. **Every "no" explains itself.** Idle citizens, stalled jobs and unhappy moods all show their cause from the sim's own rejection logs and mood sources.
3. **Direct control when you want it.** Select citizens and right-click for context orders (RimWorld-style). Draft for combat.
4. **No menu mazes.** A bottom bar for the top-level categories (now Dig, Zones, Build, Orders, Animals and Stamps; Work, Knowledge and Legends later). Designations are drag rectangles. Search with `/` comes later. `Esc` always steps back one level (see 16).

## Views

| View | Purpose |
|---|---|
| Title | New world, continue the newest save (named with its colony and world), load, quit |
| Load | Worlds newest first with their save counts and age, then Older saves; a world lists New colony here and its saves |
| New world | The world map preview with the region under the pointer named; seed (type digits, Backspace, or New seed) and world map size; Create world |
| Site | The world map with a marker (arrow keys, Shift for 8, or click); what the site offers; play area presets, - and +, and the expected tick cost; Settle here |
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

Status: the top bar starts with the date in large type (for example "Spring 4, Year 251"), then a line with depth, citizens, food and drink (every good that meets each need, and "and water" after the drink count when a citizen can reach open water or a well). At its right are Pause (`Space`) and speed buttons 1, 2 and 3 (`1 2 3`), the current speed shown selected and Pause selected while paused, then the level field and the zoom field with a - and a + button. Zoom: one wheel notch or one button click changes the zoom by a fixed 20 percent, the wheel zooms toward the pointer (the buttons toward the middle of the screen), a trackpad counts every 40 pixels of scrolling as a notch so it zooms smoothly and a hard flick cannot jump more than 3 notches in a frame, and zoom stays between 25% and 400%. Before, the wheel zoomed about the screen centre, so the map slid away from what you were looking at, and a trackpad's many small pixel scrolls each counted as a full notch, so zoom raced. The bottom toolbar is one row: Select, six categories (Dig, Zones, Build, Orders, Animals, Stamps), the citizen list (`F2`), stock (`F3`), world (`F4`), work grid (`F6`: a row per citizen, a cell per labor showing its priority, click to cycle), help, save, load and Menu. `Esc` and right-click step back one level at a time: drag, help, panel, tools, Select, selection; on the menu screens `Esc` is Back. Menu autosaves and goes back to the title screen (if the save fails it says so and stays). A category opens its tools in a row above it; a tool button picks that exact tool, while its key still cycles kinds as before, and picking a tool by key opens its category. Options show only while the current tool uses them: priority for digs, set priority and stamps; ore or vein selection for digs; plan only for digs and stamps; box or paint for tools that paint; stamp, rotate and mirror for stamps; housing for zones. A box above the toolbar describes the tile under the pointer and the selected citizen, and hides when there is nothing to say. The citizen list shows what each citizen is doing and any need past fine; clicking one selects them and centres on them. The Build row has a Well button (placed only near water). The stock panel lists food and drink, a Water row (yes or no), materials and the state of the colony, which starts with one Wealth row (the colony's worth, see 15). The world panel lists the towns of the world, nearest first, with the days it takes to walk there, which way they lie and how many live there; a town cut off by water reads "across water". Towns are grouped under their faction with its standing, and parties on the road (migrants, envoys and caravans, on their way or going home) are listed first with how many, days away and direction. A faction row or a town row opens its page, titled with its name: a faction shows its standing, its towns and its treaties with the days left; a town shows the days away and direction, how many live there, its faction, the treaty on offer and the citizen who would go (each a button that moves to the next), and Send envoy, which says why it cannot be used ("Across water", "Needs an adult citizen", "No way to the edge"). Back or `Esc` returns to the list. On the site screen, a land site no town can walk to adds the line "No town can reach this site." under what the site offers, since no migrants will come; Settle here still works. Burrows panel (F7 or the bar button): a New burrow button, one row per burrow with its size and a Remove button, and a row per citizen whose burrow cell cycles none and each burrow. The Paint burrow and Clear burrow tools (Zones category) change the picked burrow, else the newest, and burrow tiles are hatched green on the map. Everything is reachable by clicking. The Pour water and Drain water tools (Zones category) put water on a dragged area or take it off; water is drawn blue, deeper darker. The Light fire and Put out fire tools (Zones category) light or put out fires on a dragged area; flames are drawn orange. A citizen who died in a fire reads 'Died of fire' in the alerts. History panel (F8 or the bar button, and History on a world's title page): see 02.

## Alerts and logs

- Alert stack (RimWorld-style) for things needing action: starving, raid, idle, artifact inspired.
- Event log filterable by type, with every line linked to its entity.
- Combat log collapsed to one summary line per fight, expandable to blow-by-blow.

Status: a first alert stack is in, top right. It lists recent deaths (for 1,500 ticks), citizens urgently or critically hungry, thirsty or tired, food or drink below 10 units a citizen, and citizens idle for 300 ticks or more, so the gaps between jobs do not raise it. Urgent alerts are red, others amber, and clicking one with a place moves the camera and level there. Six kinds of news are urgent and get a bright red banner with a pale edge, stronger than the rest: a raid seen on its way, raiders on the map, a raid left, a ruler dead (the faction's heir takes over), a citizen crushed or slain, and a fire started (a new outbreak, not a spreading fire). Each is a typed event from the sim. Each can pause the game: it is on by default for raid seen, raiders on the map and ruler dead, and off for the others; the game says "Paused: <kind>" in the status line. The News panel (F10 or the News button) has a row for every kind, ten in all, with a button that shows or hides that kind in the log and, for the six urgent kinds, a Pause on/off button. Below them is the news log, newest first, each line with its date; it holds the last 1,000 lines, and it records every event above, every death, and each hunger, thirst, tiredness, supply or idle alert when it first appears. A line with a place (raiders on the map, a fire, a death) jumps the camera and level there when clicked, in the log or in the banner; a line without one (a raid seen, a raid left, a ruler dead) does nothing. The pause and show settings are kept in the world's folder (alerts.txt) and carry over when a save is loaded; the log itself is not saved, so it starts empty after a load.

## Art direction

- HD pixel art is the main look: 32x32 pixel tiles, readable silhouettes, a limited palette per biome.
- HD ASCII is a second render mode the player can switch to: the same map drawn as crisp glyphs, one per tile, coloured by material and state. Both modes read the same sim state, so the renderer has to keep what a tile shows separate from how it is drawn.
- Citizens are small, but equipment and state (wounded, drafted, inspired) read at a glance.
- Built on the `pixel-art` crate approach from Wizard Ball (procedural sprites and themes) until hand-drawn assets exist.

Status: the pixel look is made in code. Soil under open sky is grass with blades and flowers, roofed soil is packed earth, rock walls are mottled with cracks and lit from the north, and walls shade the floor beside them. Trees cast a shadow and vary in hue, saplings have a trunk, and citizens and each animal species have 32 by 32 sprites, tame animals paler. Placing, digging and paths stay on the tile grid, but creatures are not drawn on it: each sprite glides across a step over the ticks the step takes (so pause and speed apply), faces the way it walks, bobs while walking and stands a few units off its tile centre, fixed per creature, so a group does not form a straight line. Clicking selects the citizen drawn nearest the pointer. The renderer draws through an `Art` trait (see 01), so HD ASCII or a tile set is a second implementation. Tiles are 32 pixels, baked from the code art at startup and on first use (see 01), so drawing cost stays flat as the art gets more detailed. Ground, tile shapes and sprites are all drawn at the full 32 pixels.
