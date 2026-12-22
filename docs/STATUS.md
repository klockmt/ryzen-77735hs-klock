# Status

What works, since when, and the evidence. Update it in the same change that verifies a feature.

| Feature | Since | Evidence |
|---------|-------|----------|
| `scripts/check-repo` (rustfmt, clippy, 43 unit tests, installer dry run, unit verify) | 2026-12-22 | All pass on Arch Linux. |
| Power modes `low`, `balanced`, `performance`, `bench` | not verified yet | Only `DRY_RUN=1` and unit tests. The values were measured with separate scripts (docs/FINDINGS.md), not through the installed binary. |
| Release of a forced iGPU clock by suspending | 2026-12-22 | By hand with `rtcwake -m mem -s 15`: 800 MHz fixed before, 400–2200 MHz after, no amdgpu errors. Not checked yet through `ryzen-klock`. |
