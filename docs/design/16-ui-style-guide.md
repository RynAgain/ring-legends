# UI style guide

Rules every screen, panel and menu follows, so the game reads the same wherever you are. 06 says what the interface does; this doc says how any piece of it must look and behave. A new panel is not done until it passes the checklist at the end.

Look and feel (colours, spacing, sizes, art) is settled by playtesting once the playability path is done. The rules here are about structure and behaviour, and they hold whatever the look turns out to be.

## Core principles

1. **Two levels, never three.** A panel shows a list, and a row opens that thing's detail. A detail page links sideways to other things (a town to its faction, a faction to a treaty), never deeper.
2. **One way back.** `Esc` always steps back one level. Right-click does the same on the play area. Nothing needs a special key to leave.
3. **The same key opens and closes.** A panel's key opens it and closes it again, and the label says which key: "World (F4)".
4. **Fixed layout.** Title, then rows, then actions at the bottom. Actions are verbs: "Send envoy", "Settle here", "Back".
5. **Rows read the same everywhere.** Name first, then what it is doing or how it is, then numbers. Lists are ordered by what matters most: nearest, most urgent, newest.
6. **Anything named can be clicked.** A citizen, town or faction named on screen opens it, or will once it has a detail page.
7. **Every "no" explains itself** (06 principle 2). An action that cannot be done stays visible and says why, for example "No adult is free".
8. **Labels are the instructions.** No helper text, banners or tooltips that explain obvious things. If a label needs explaining, change the label.
9. **Plain words, plain ASCII.** Game words, not code words ("food", not "MaterialId"). The font has ASCII only.
10. **Pausing changes nothing.** Every panel works while paused, and orders show at once (`apply_pending`).
11. **The mouse can do everything.** Every action in the game has a button, a clickable row or a clickable field. Keys are shortcuts for players who want speed, never the only way. If something can only be done with a key, the screen is not finished. Hover text describes; it never lists keys as the way to act.

## Going back

`Esc` steps back through what is open, one step a press, most recent first:

| Where | `Esc` does |
|---|---|
| Typing into a field | Cancels the typing (Enter applies) |
| Dragging a box or painting | Drops the drag |
| Help (`F1`) open | Closes help |
| A side panel open | Closes the panel (a detail page goes back to its list first) |
| A category's tools open | Closes the tools |
| Any tool but Select | Picks Select |
| A citizen selected | Clears the selection |
| Menu screens (new world, site, founding, load) | Same as the screen's Back button |

Right-click on the play area does the same as `Esc`.

## Keys

| Key | Use |
|---|---|
| `Esc` | Back (above) |
| `F1` | Help: every key and what it does |
| `F2` `F3` `F4` | Side panels: citizens, stock, world. New panels take the next free F-key |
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
- **Back**: a detail page ends with a "Back" button, and `Esc` does the same.

## Menu screens

Title, load, new world, site and founding screens put their choices in a column or row of buttons with "Back" last. Choices that cannot be used yet show a status line saying why (founding: "Pick at least one founder"). `Esc` is Back.

## Checklist for a new panel or screen

- [ ] Everything on it can be done with the mouse alone; keys are only shortcuts.
- [ ] Opens and closes with one key, named on its button and title.
- [ ] `Esc` and right-click step back out of it.
- [ ] No more than list and detail.
- [ ] Rows: name, state, numbers; ordered by what matters.
- [ ] Every action is a verb, and a blocked one says why.
- [ ] No helper text or banners.
- [ ] ASCII only, game words only.
- [ ] Works while paused.
- [ ] A test checks the title line and at least one row.
