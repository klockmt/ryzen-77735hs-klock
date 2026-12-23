# Status

What works, since when, and the evidence. Update it in the same change that verifies a feature.

| Feature | Since | Evidence |
|---------|-------|----------|
| `scripts/check-repo` (rustfmt, clippy, 52 unit tests, installer dry run, unit verify) | 2026-12-22 | All pass on Arch Linux. |
| Following the tuned profile (path unit, saver, balanced, gaming) | not verified on hardware | Unit tests and `DRY_RUN=1` only. |
| `ryzen-klock status` | 2026-12-22 | Run on the 7735HS as a normal user: shows the active profile, mode and charger. |
| Compile limits and memory pin | not verified, not measured | Unit tests and `DRY_RUN=1` only. |
| `bench` until `bench off`, refused on battery, stopped by unplugging | not verified on hardware | Unit tests and `DRY_RUN=1` only. |
| Saver after plugging in with no profile switch | not verified on hardware | Unit tests and `DRY_RUN=1` only. The `[saver]` limits are written explicitly, so the 15 / 7 W battery limits should not stay. |
| `scripts/install` over the version with a command per mode | not verified on hardware | `DRY_RUN=1` and `scripts/test-install` only. |
| Real plug and unplug, resume from a normal suspend, reboot | not verified yet | Unit tests only. |

## Verified in the previous version

The same limits, applied by the old `low`, `balanced` and `performance` commands, which called tuned
themselves (2026-12-22, on the 7735HS).

| Limits | Evidence |
|--------|----------|
| saver (was `low`) | pm_table 19 / 17 W, skin 44 °C, set by the firmware then; `[saver]` writes the same values. |
| balanced | pm_table 33 / 33 W, tctl 90 °C, skin 46 °C; never above 33.2 W under load. |
| gaming (was `performance`) | pm_table 54 / 35 W, tctl 90 °C, skin 48 °C. Under iGPU load: 0.8 s above 38 W, then 35.0 W; memory stayed at 2400 MHz. |
| bench | 15 s of iGPU load: 49.6 W on average, clock between 2000 and 2400 MHz, iGPU at most 96 °C, memory at 2400 MHz, no amdgpu errors. |
| leaving bench | Suspended for about 10 s, then balanced; iGPU back to 400–2200 MHz on its own. The pm_table shows the old limits for some seconds after resume. |
| `charger-event` without a plug change | Run by hand: limits rewritten, memory still pinned, nothing restarted. |
