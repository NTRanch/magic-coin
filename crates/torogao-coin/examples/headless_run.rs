//! Headless run: demonstrates torogao-coin's deterministic core — the crate's canonical measured fixture (`run_measured_fixture`), printing the fixture's step count and its trajectory hash. Expected output: one line `steps=<n> hash=<16 hex digits>`; running it twice prints identical hashes.
use torogao_coin::run_measured_fixture;

fn main() {
    match run_measured_fixture() {
        Ok(run) => println!(
            "steps={} hash={:016x}",
            run.steps_executed, run.trajectory_hash
        ),
        Err(e) => {
            eprintln!("headless_run failed: {e}");
            std::process::exit(1);
        }
    }
}
