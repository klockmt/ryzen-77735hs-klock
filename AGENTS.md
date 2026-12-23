# ryzen-77735hs-klock

Rust CLI and systemd units that set the power limits of a Ryzen 7 7735HS on Linux through ryzenadj.
The active tuned profile decides the mode (saver, balanced, gaming, compile); bench is the only manual
one. Never call `tuned-adm` or write what tuned owns (governor, boost, platform profile). Reply to the user in Portuguese; commits,
code and docs are in English.

Read `docs/STATUS.md` (what works), `docs/PITFALLS.md` (what broke) and `docs/FINDINGS.md`
(measurements) before changing behavior.

## Rules that always apply
- Run `scripts/check-repo` before every commit and push.
- No personal data (user names, home paths, serials, MACs) in any tracked file, log or commit message.
- Everything that changes the system honors `DRY_RUN=1`.
- Hardware tests that force SMU values can hang the GPU: warn before running them, step up slowly,
  stop at the first error, and never raise the hard caps in `src/config.rs` without a measurement.
- Only `src/tuner.rs` runs ryzenadj; tests use the fakes in `src/commands_tests.rs`.

## Tests for every bug
Add the regression test before or with the fix; watch it fail first. Add a row to `docs/PITFALLS.md`.

## Commits and branches
Small, one per change, `type(scope): summary`, body only for the why. No AI mention, no trailers.
Work on `beta`; `main` moves only with a release the user approved.
