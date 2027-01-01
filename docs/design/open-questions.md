# Open questions

| # | Question | Options | Leaning |
|---|---|---|---|
| 1 | ~~What is the "Ring"?~~ | Decided: every world starts with the First Star, an indestructible ring. Other rings can be forged (see 05) | Done |
| 2 | Sim storage | Own generational stores (M0 uses these, `sim::Store`) / `bevy_ecs` standalone | Keep own stores until M2, then run the 10k-entity benchmark before components multiply |
| 3 | ~~Map size per embark~~ | Decided: player-chosen in chunks, presets plus custom, a warning past the tested size (see 02) | Done |
| 4 | Single settlement or several | One / several later | One for 1.0 |
| 5 | Sprite pipeline | Procedural (Wizard Ball style) / hand-drawn sheets / both | Procedural first, swap in hand-drawn |
| 6 | Repo visibility and license | Private now / public MIT | Private until M1 |
| 7 | Mod format | RON / TOML / Lua scripting later | RON data now, scripting later |
| 8 | ~~Which skill does the First Star max?~~ | Decided: the wearer's best skill not already maxed, at first wearing, locked to that wearer (see 05) | Done |
| 9 | ~~Can the First Star's decline be reversed?~~ | Decided: slow, partial recovery after removal. The longing never fully goes (see 05) | Done |
| 10 | Aptitude rate | 1 in 20 / 1 in 30 / 1 in 50 | 1 in 30, tune in playtests |
| 11 | How far the planner builds on its own | Always ask / opt in per need / fully automatic | Opt in per need, everything else lands as a blueprint for review (see 11) |
| 12 | ~~Who succeeds a ruler, and how?~~ | Decided: a succession law per faction, usually its people's (Men bloodline, dwarves and wildblood elders choose, elves named heir, orcs and goblins the strongest), 1 in 10 another (see 15, Rulers) | Done |
| 13 | Can a succession be fought over? | Same day, no dispute / rival claimants, a faction may split / claimants can ask the colony for help | Same day for now; rival claimants after raids (see 15, Later) |
