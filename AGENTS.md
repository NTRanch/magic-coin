# AGENTS.md — magic-coin

## What this repo is

`magic-coin` — the `torogao-coin` workspace. A clean-room,
from-measurement reimplementation of the systems of **Magic Coin**
(DLsite RJ318915; Unity, Mono), built for the Torogao remake programme
by Nice Thoughts Ranch. No assets, text, or code from the studied game
are included: every constant in
`crates/torogao-coin/data/coin-dynamics.ron` was measured from the
original's behaviour and rebuilt as estate-authored data and Rust
systems.

## Layout

Standalone Cargo workspace (Owner ruling D-1568, 2026-11-16; the shape
mirrors the Torogao workspace, where this work was built and gated):

- `crates/torogao-coin` — the systems crate, carrying the `coin-smoke`
  and `coin-play` binaries, and the measured data file
  `data/coin-dynamics.ron`.
- `crates/torogao-coin-android` — the Android shell: the full playable
  game in a winit NativeActivity window (Torogao D-212 Route 1) with
  the presentation layer re-authored from the source's measured
  animation grammar (`STYLE.md` in the crate). Not the Torogao app.
- `docs/PHORGE-PLAN.md` — plan document in `docs/`.
- `rust-toolchain.toml` — toolchain pin.
- `flake.nix` / `flake.lock` — reproducible dev environment (fleet pin).

The Torogao graphical app host lives in the Torogao repository and
consumes `torogao-coin` from there; the dependency runs app → coin,
never the reverse, so the host is not part of this artefact.

## What the crate models

- The timed amplitude swing: points bank only on direction crossings,
  as (max displacement since crossing)² × 1.5.
- The three-stat preparation economy: gauge = points × (hp+1)(mp+1)(sp+1)
  × coefficient, with day-minute costs per preparation action.
- Level-scaled resistance as a table (gauge maxima
  0.5 / 4.8 / 15 / 30 / 70); the session timer is constant across levels.
- Day-frame sessions with saving only at day's end.

## Build / test / run

Workspace manifest (`Cargo.toml`): members are the two crates above,
resolver 3; workspace package edition 2024, `rust-version = "1.85"`,
version 0.5.0, license BSD-2-Clause. Build, test, and run through
Cargo for this workspace — the systems crate's binaries are
`coin-smoke` and `coin-play`. No Makefile, justfile, package.json, or
CI entry point is present in the evidence; do not invent one.

## Conventions

- Dual-target law: the remake programme ships every title on native
  Linux **and** Android from this workspace. Systems and data live in
  `torogao-coin` only; platform shells bind to the crate.
- Determinism: sessions are deterministic — a fixed input stream
  replays to a fixed outcome (see the README's Determinism section).
- Clean-room: measured constants only; no original assets, text, or
  code.

## Agent memory and skills

- Durable agent notes belong under `.agents/memory/` if that
  directory is introduced; check there before re-deriving facts.
- Repo-local skills, if added, live in the conventional skills slots
  (`.agents/skills/` for generic agents, `.claude/skills/` for
  Claude Code); none are present in the current tree.
