# Contributing to Ring Legends

Thank you for helping. Ring Legends is not open source: the code is all rights reserved (see [LICENSE](LICENSE)). Contributions are still very welcome, under the terms below.

## Contribution Terms

By opening a pull request, pushing a patch, or otherwise submitting code, art, text, data or design to this repository (a "Contribution"), you agree that:

1. **You can give it.** The Contribution is your own original work, or you have the right to submit it under these terms. Your employer has no claim on it, or has agreed in writing to these terms.
2. **Licence to the Owner.** You grant Ryan Satterfield (the "Owner") and his successors a perpetual, worldwide, non-exclusive, royalty-free, irrevocable licence to use, copy, change, distribute, sublicense, relicense and sell the Contribution, as part of Ring Legends or otherwise. This includes any patent rights you hold that the Contribution would otherwise infringe.
3. **You keep your copyright.** You still own your Contribution and may use it elsewhere. The Owner is free to use it, change it or leave it out.
4. **No payment, no warranty.** Contributions are voluntary and unpaid, and given "as is".
5. **Credit.** Contributors are credited in the git history and in [CREDITS.md](CREDITS.md).
6. **No borrowed IP.** The Contribution holds nothing taken from Dwarf Fortress, RimWorld, Tolkien's works or any other property: no names, text, art, sounds, data or decompiled code (see the IP rules in [docs/design/00-vision.md](docs/design/00-vision.md)). Genre mechanics are fine. Copying is not.

Put this line in your pull request description to confirm:

```
I agree to the Contribution Terms in CONTRIBUTING.md.
```

## Before you start

- Read [docs/design/00-vision.md](docs/design/00-vision.md) for the pillars, and the doc for the system you want to touch.
- For anything bigger than a bug fix, open an issue first, so we agree on the design before you spend the time.
- The roadmap is [docs/design/08-roadmap.md](docs/design/08-roadmap.md), and the near-term plan is [docs/design/14-living-world.md](docs/design/14-living-world.md).

## Rules the code keeps

- **The sim is deterministic.** `crates/sim` takes no wall clock, threads, hash map iteration order or unseeded randomness. Everything random comes from `sim::Rng`, seeded from the tick or the world seed. Replay and soak tests check that the same seed and commands give the same state hash.
- **The sim is headless.** No Bevy or graphics types in `crates/sim`. The client reads the world and sends `Command`s.
- **Everything the player changes is a `Command`.** Keys and buttons dispatch commands, never edit the world directly.
- **Performance is a design rule** (see [07-performance.md](docs/design/07-performance.md)). With 250 citizens the busy tick p99 stays under 4 ms. Run the soak before and after any sim change and put both numbers in the pull request.
- **Docs move with code.** When a design decision changes, update its doc in the same commit.
- **Keep it simple.** Extend the patterns already there before adding new abstractions. Comment why, not what.

## Checks

Every pull request passes all of these:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --release -p tools --bin soak -- --seeds 8 --ticks 20000 --max-p99-ms 4
```

New behaviour gets tests. A good test fails when the code it covers is broken: try breaking the line it tests and check the test catches it.

## Saves

The game is in development, and save and world formats change often. Old saves are not kept working. Raise `SAVE_VERSION` or `ATLAS_VERSION` when a format changes, so old files fail with a clear message, and write no migrations.

## Commits and pull requests

- One topic per pull request, with a message that says what changed and why.
- Commit with an email you are happy to make public. GitHub's noreply address works.
- Screenshots help for anything on screen.
- The game font is ASCII only. Keep player-facing text in plain, short English.
- Anything you add from outside, such as a font, sound, image or new crate with an unusual licence, needs its licence in [CREDITS.md](CREDITS.md) (and its text in `licenses/`) in the same pull request. Only add what its licence lets us ship in a closed game.

## Releases

The Owner tags releases. Pushing a tag `vX.Y.Z` that matches the version in `Cargo.toml` builds the game for macOS, Windows and Linux and publishes it on the [releases page](https://github.com/RynAgain/ring-legends/releases), with `LICENSE`, `CREDITS.md` and the third-party licences in every zip. There is no CI on pull requests: run the checks above yourself.
