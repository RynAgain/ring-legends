# Open questions

| # | Question | Options | Leaning |
|---|---|---|---|
| 1 | ~~What is the "Ring"?~~ | Decided: every world starts with The One, an indestructible ring. Other rings can be forged (see 05) | Done |
| 2 | Sim storage | Own SoA stores / `bevy_ecs` standalone | Decide at M0 with a 10k-entity benchmark |
| 3 | Map size per embark | Fixed (e.g. 192x192x128) / player-chosen | Player-chosen within perf limits |
| 4 | Single settlement or several | One / several later | One for 1.0 |
| 5 | Sprite pipeline | Procedural (Wizard Ball style) / hand-drawn sheets / both | Procedural first, swap in hand-drawn |
| 6 | Repo visibility and license | Private now / public MIT | Private until M1 |
| 7 | Mod format | RON / TOML / Lua scripting later | RON data now, scripting later |
| 8 | Which skill does The One max? | The wearer's best skill / a fixed skill chosen in worldgen / the skill the wearer used most recently | Wearer's best skill at first wearing, then locked to that wearer |
| 9 | Can The One's decline be reversed? | Never / slowly after removal with Wardings / never fully | Slow, partial recovery after removal. Longing never fully goes |
| 10 | Aptitude rate | 1 in 20 / 1 in 30 / 1 in 50 | 1 in 30, tune in playtests |
