## What and why

## Checks

- [ ] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass
- [ ] Soak before and after (for sim changes): `cargo run --release -p tools --bin soak -- --seeds 8 --ticks 20000 --max-p99-ms 4`

## Contribution Terms

I agree to the Contribution Terms in CONTRIBUTING.md.
