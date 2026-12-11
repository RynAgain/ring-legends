# Ring Legends

A colony simulation game written in Rust: a deep colony loop in a living, simulated world.

## Layout

| Crate | Purpose |
|---|---|
| `crates/sim` | Headless, deterministic simulation: chunked 3D map, citizens, dig jobs, commands, invariants |
| `crates/tools` | `soak` harness: many seeds and ticks with random orders, invariant checks, tick-time percentiles |

## Build and test

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --release -p tools --bin soak -- --seeds 8 --ticks 20000 --max-p99-ms 4
```

## Design

See [docs/design](docs/design/README.md).

## License

MIT
