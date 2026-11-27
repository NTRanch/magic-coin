//! Hot-path benchmarks for torogao-coin (hand-rolled, std::time only, no new dependencies): the canonical measured fixture run, and the determinism twin-run cost.
use std::time::Instant;
use torogao_coin::run_measured_fixture;

/// Fixture repetitions per timing sample.
const REPS: usize = 201;

fn main() {
    let start = Instant::now();
    let mut checksum: u64 = 0;
    let mut steps: usize = 0;
    for _ in 0..REPS {
        match run_measured_fixture() {
            Ok(run) => {
                checksum ^= run.trajectory_hash;
                steps = run.steps_executed;
            }
            Err(e) => {
                eprintln!("bench failed: {e}");
                std::process::exit(1);
            }
        }
    }
    let elapsed = start.elapsed();
    println!(
        "measured_fixture: {} reps ({} steps each) in {:?} ({:.1} us/rep, checksum {:016x})",
        REPS,
        steps,
        elapsed,
        elapsed.as_micros() as f64 / REPS as f64,
        checksum
    );
    let start = Instant::now();
    let twin = (run_measured_fixture(), run_measured_fixture());
    let elapsed = start.elapsed();
    match twin {
        (Ok(a), Ok(b)) => println!(
            "twin_run_determinism: 2 fixture runs in {:?}, hashes_equal={} hash={:016x}",
            elapsed,
            a.trajectory_hash == b.trajectory_hash,
            a.trajectory_hash
        ),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("bench failed: {e}");
            std::process::exit(1);
        }
    }
}
