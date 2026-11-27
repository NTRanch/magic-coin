# Benchmarks

Machine: primo, 13th Gen Intel Core i7-13620H, 16 threads, 62 GiB RAM; cargo 1.100.0 (Arch rust 1:1.100.0-1).
Harness: hand-rolled on `std::time` (`benches/hot_paths.rs`, `harness = false`), zero new dependencies. Benches run in the bench (release) profile; examples run in the dev profile.
Load caveat: primo was under heavy multi-lane load when these numbers were measured (2026-11-27 night). Treat every number as a baseline, not a peak figure.


Workload definitions (crate: `torogao-coin`; the crate's canonical measured fixture, `run_measured_fixture`: two preparation actions, then a synthetic swing stream against the level-0 gauge):

- `measured_fixture`: one fixture run = 22 sample steps, repeated 201 times.
- `twin_run_determinism`: two fixture runs plus a trajectory-hash compare.

Measured (2026-11-27):

- measured_fixture: 201 reps in 5.99 ms — **29.8 µs/rep**
- twin_run_determinism: 2 runs in 40.1 µs, hashes equal

Example (`examples/headless_run.rs`): `steps=22 hash=f1a2755750f2396b`, identical on re-run.
