# UI style guide

Rules every screen, panel and menu follows, so the game reads the same wherever you are. 06 says what the interface does; this doc says how any piece of it must look and behave. A new panel is not done until it passes the checklist at the end.

Look and feel (colours, spacing, sizes, art) is settled by playtesting once the playability path is done. The rules here are about structure and behaviour, and they hold whatever the look turns out to be.

Status: built. Every action has a mouse way, including the ones that used to be key-only. Clicking a workshop on the map opens its page in the side panel (title, what it makes, orders, standing order, next recipe, the two stockpile links, and the workers list); clicking a stockpile tile outside any room opens its store's page (how much it holds, and the boxes and barrels it wants, each with - and +); inside a room zone it opens the room's page, with the same two rows for the store clicked after the room's own; clicking a chest or wardrobe says whose it is and what is in it; clicking a bedroom opens its page (owner, "Free the room", and the "Assign to..." list). A click near a citizen selects the citizen; a second click on the selected citizen opens the room or site under them, so a sleeper's bedroom can still be reached. A bedroom, office, dormitory or hospital page lists what the room lacks ("Needs a bed inside it", "Has no owner yet"), and every other room zone opens a page with its kind, size and beds. Both pages end with "Back", and `Esc` or right-click closes them. A link button arms linking ("Link input stockpile: click a stockpile") and the next stockpile clicked on the map is linked or unlinked; `Esc` drops that first. The keys (`Shift` plus `=`, `-`, `[`, `]`, `R`, `J`, `K`, `L`, and `J` for a bedroom) still work as shortcuts and are in the key list. Hover text and tool names no longer name keys. Every list that can be longer than its box has a shared scrollbar (a track and a thumb beside the list): the history viewer, the side panel (citizens, stock, world and its pages, work, burrows, workshop and bedroom pages), the saved worlds and saves lists on the title screen, the realm list when founding a colony, and the help. Drag the thumb, click the track to move a page, or use the mouse wheel or a trackpad; the bar is hidden when everything fits. A list keeps its place when its panel redraws, and starts at the top when the panel's title changes. The Earlier, Later and Latest buttons of the history stay as shortcuts. The bottom bar groups tools into trays by category (Build workshops sit behind +N more and Fewer); the Menu (Esc, with nothing to step back) holds Save, Load, Settings, Help and Title screen; F12 turns on debug text, and without it the hover box shows no tick and no coordinates. The citizen card opens from a click and sets each labor's priority on its Work tab: a click steps off, 1 (first) to 7 (last), off, and a right click steps back. The same numbers show in the Work grid (F6). A priority set by hand stays when roles are applied. Gate M3 and M4: the toolbar groups tools in trays (Build workshops behind +N more and Fewer), the Menu holds Save, Load, Settings, Help and Title screen, and F12 shows debug text. Mouse-first holds for every action added since: each has a button or row. Gate M3b: Needs (0), Roles (9), Housing (;) and Auto fort (') are panels with a key and a bar or Menu button; the Fill area and Smooth tools, Fix, Accept and Cancel are buttons, and the Citizens and Work lists have a Sort button. KEYS holds 59 bindings. M10 status: built. Tab strips split every hub and the inspector, one fixed hover box replaces floating tips, icons sit beside words and never replace them, and a stamp suggestion shows as a card in the alert list. Every M10 action has a mouse way (right-click inspects, right-click lowers work, overlay buttons, z-strip, Undo button, key steppers). Not built: framed Help, History and alert list.

## Core principles

1. **Two levels, never three.** A panel shows a list, and a row opens that thing's detail. A detail page links sideways to other things (a town to its faction, a faction to a treaty), never deeper.
2. **One way back.** `Esc` always steps back one level. Right-click does the same on the play area. Nothing needs a special key to leave.
3. **The same key opens and closes.** A panel's key opens it and closes it again, and the label says which key: "World (F4)".
4. **Fixed layout.** Title, then rows, then actions at the bottom. The panels sit in fixed regions; the one exception is the page window of a map site, which floats over the map and can be dragged. Actions are verbs: "Send envoy", "Settle here", "Back".
5. **Rows read the same everywhere.** Name first, then what it is doing or how it is, then numbers. Lists are ordered by what matters most: nearest, most urgent, newest.
6. **Anything named can be clicked.** A citizen, town or faction named on screen opens it, or will once it has a detail page.
7. **Every "no" explains itself** (06 principle 2). An action that cannot be done stays visible and says why, for example "No adult is free".
8. **Labels are the instructions.** No helper text, banners or tooltips that explain obvious things. If a label needs explaining, change the label.
9. **Plain words, plain ASCII.** Game words, not code words ("food", not "MaterialId"). The font has ASCII only.
10. **Pausing changes nothing.** Every panel works while paused, and orders show at once (`apply_pending`).
11. **The mouse can do everything.** Every action in the game has a button, a clickable row or a clickable field. Keys are shortcuts for players who want speed, never the only way. If something can only be done with a key, the screen is not finished. Hover text describes; it never lists keys as the way to act.
12. **Every list that can be longer than its box has the shared scrollbar.** A list never just cuts off. It uses the one scrollbar (`scroll.rs`), whatever screen it is on; the bar is hidden while everything fits.

## Going back

`Esc` steps back through what is open, one step a press, most recent first:

| Where | `Esc` does |
|---|---|
| Typing into a field | Cancels the typing (Enter applies) |
| Dragging a box or painting | Drops the drag |
| Help (`F1`) open | Closes help |
| Linking a stockpile (after a link button) | Stops linking |
| A workshop or bedroom page open | Closes the page |
| A side panel open | Closes the panel (a detail page goes back to its list first) |
| A category's tools open | Closes the tools |
| Any tool but Select | Picks Select |
| A citizen selected | Clears the selection |
| Menu screens (new world, founding, load) | Same as the screen's Back button |
| Site picker | Zooms out one step, as "Zoom out" and a right-click on the map do; on the whole world, same as Back |

Right-click on the play area does the same as `Esc`.

## Keys

| Key | Use |
|---|---|
| `Esc` | Back (above) |
| `F1` | Help: every key and what it does |
| `F2` `F3` `F4` | Side panels: citizens, stock, world. New panels take the next free F-key; every F-key to F12 is taken, so the Units panel is on `F` |
| `F5` `F9` | Quicksave, quickload |
| `Space`, `1` `2` `3` | Pause, speeds |
| Letters | Tools; pressing a tool's key again moves to its next kind |
| `Shift` + letter | Orders for the thing under the pointer |

Every key lives in the one `KEYS` table, so help lists them all and tests check that no two share a key. A button that has a key names it in brackets at the end of its label, and a label never names a key it does not have.

## Panels

A side panel is a list of lines on the right.

- **Title line**: the panel's name and key, "Citizens (F2)". A detail page's title is the thing's name.
- **Rows**: one thing a line, following principle 5. A row that opens something is a button.
- **Empty**: a panel with nothing to list says so in one line, "No town is known".
- **Actions**: buttons at the bottom, verbs, each saying why if it cannot be used now.
- **People lists**: a list of citizens to choose from (workers at a workshop, who gets a bedroom) starts with an "Unassigned" section, citizens with no workshop allowing them or no bedroom, then an "Assigned" section. Workers are ranked by skill in the work, best first, ties by id; bedroom candidates keep the citizens panel's order. An empty section is left out.
- **Map pages**: clicking a workshop, room or machine on the map (with the Select tool) opens its page in a floating window, not in a region of the layout. The window has a title bar with the page's name and an "x" button; drag the title bar to move it. It stays between the top bar and the dock and keeps its place for the next page; it first opens left of the right column. Clicks on the window never reach the map. Clicking bare ground, "x", "Back", `Esc` or right-click closes it. Its buttons act on that site whatever is under the pointer.
- **Back**: a detail page ends with a "Back" button, and `Esc` does the same.

## Menu screens

Title, load, new world, site and founding screens put their choices in a column or row of buttons with "Back" last. Choices that cannot be used yet show a status line saying why (founding: "Pick at least one founder"). `Esc` is Back.

## Checklist for a new panel or screen

- [ ] Everything on it can be done with the mouse alone; keys are only shortcuts.
- [ ] Opens and closes with one key, named on its button and title.
- [ ] `Esc` and right-click step back out of it.
- [ ] No more than list and detail.
- [ ] Rows: name, state, numbers; ordered by what matters.
- [ ] Any list that can be longer than its box uses the shared scrollbar, and a test makes the list long and scrolls it by clicking the track.
- [ ] Every action is a verb, and a blocked one says why.
- [ ] No helper text or banners.
- [ ] ASCII only, game words only.
- [ ] Works while paused.
- [ ] A test checks the title line and at least one row.

## Layout rules

- Top bar: date, colony name, counts, speed, level, zoom, Menu.
- One bottom bar: tool categories on the left, panels on the right. Save, Load, Settings, Help and the debug toggle live in the Menu (Menu button, or Esc with nothing left to step back from).
- One tool tray above the bar for the open category, grouped under headings, with one thin options line. Extra workshops sit behind "+N more".
- The right column holds the alert stack (only what you act on: petitions, offers, alerts) with the "Next: ..." card under it and the inspector below. The combat log is not in that column: its Show/Hide button and latest blows sit at the bottom left, just above the hover box, in a region of their own (Layout.log) that the hub gives room to, so the three never pile up over the colony. The open log shows whole lines only, newest at the bottom, keeps its Hide button in sight, and grows up over the hub's room while no panel is open. Blows that do no harm are dim. Questions of one kind share one card: everyone asking to join is one card with a header (all of them) and a scrolling list of rows (one each).
- The citizen card is its own right-side panel (needs as bars and words, bedroom, skills, labor priorities, close x).
- The hover box sits above the dock and uses words only. It describes only what the pointer is on (up to four lines, wrapped to fit); the tool and status words have a panel of their own above it, so they no longer mix into the tile's description. Tiles, ticks and ids show only with the debug toggle (F12).
- Panels and buttons have fixed widths, and button text never wraps.
- Pages are width-checked by ui/fit_tests; wide columns squeeze, and a picture-only column head shows its name on hover.
- Menus, the top bar, the dock and the Build tray are also checked (ui/fit_chrome_tests) at every window size and UI scale. The play UI scale is cut so the window is never under 1000x600 UI pixels (screen::play_scale), the tray's groups scroll past 22% of the window height, and the hover box is capped to the window.
