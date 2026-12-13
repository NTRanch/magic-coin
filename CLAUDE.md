# CLAUDE.md — magic-coin

Read `AGENTS.md` first — it is the primary instruction file for this
repository. Do not assume another instruction file was auto-loaded.
If anything here conflicts with `AGENTS.md`, surface the conflict
instead of silently weakening the repo rules in `AGENTS.md`.

## Claude Code notes

- Skills discovery: Claude Code skills for this repo, if added, live
  under `.claude/skills/`; none are present in the current tree.
- Memory: durable notes belong under `.agents/memory/` if that
  directory is introduced; check there before re-deriving facts.
- Verification route: build and test the workspace with Cargo and use
  the systems crate's own binaries (`coin-smoke`, `coin-play` in
  `crates/torogao-coin`) as the crate-level check; determinism is a
  stated property — a fixed input stream must replay to a fixed
  outcome.
- Keep the dependency direction: the Torogao app host consumes
  `torogao-coin`; never make the coin crate depend on the host.
