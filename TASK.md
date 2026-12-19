# Stream: compost (base a99b362, branch compost, worktree ~/.aki/aki_workspace/rl-wt/compost)
Read ~/.aki/aki_workspace/rl-wt/RULES.md first and follow it. CARGO_TARGET_DIR=/tmp/rl-compost-target. NO soaks and NO mutation checks.

Build sprint 6 C, soil and the compost bin, decided by Ryan. The full spec is in ~/.aki/aki_workspace/rl-wt/DEV-PLAN-PLAYTEST-1.md under "C. Soil and the compost bin". Read it. Summary:
- Digging soil still yields nothing (as DF).
- Compost bin: built in Build (wood or blocks; use the build materials way the other pieces now use, see build.rs BUILD_MATERIALS, and say which you chose), 1 tile, holds any amount of rotted matter; contents never count in wealth and never sit in stockpiles.
- Food that rots (hunt.rs rot and any other rot) leaves rotted matter that haulers take to a bin; with no bin it vanishes as now.
- After a few days (pick a number of ticks, flag it) the bin turns rotted matter into Fertilizer and Soil, stored in the bin without limit; haulers/farmers take them out when a job needs them.
- Fertilizer: spread on a farm plot by the Farming labor; raises yield and speeds growth for a season (pick numbers, flag them).
- Soil: spread on a stone floor (Farming or Construction labor) makes it a farmable soil floor (underground farms). Mouse first: a Spread soil tool (paint or box) in Zones or Orders, and a Fertilize tool or a plot option; pick one and flag.
- Hover and why text: bin contents, "needs soil", "fertilized (n days)".
Tests: sim tests for rot -> bin -> fertilizer/soil, spreading, yield and growth, no bin = vanish, wealth excludes bin, save round trip, state hash; game click tests for each new tool; mutation check.
Save: SAVE_VERSION +1. Doc 03 Status (farming) updated, and the plan's sprint 6 C marked built.
Final reply: send as a message to the lead: commits, what you built, tests, every judgment call.
