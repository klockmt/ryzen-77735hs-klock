# Status

What works, since when, and the evidence. Update it in the same change that verifies a feature.

| Feature | Since | Evidence |
|---------|-------|----------|
| `scripts/check-repo` (rustfmt, clippy, 52 unit tests, installer dry run, unit verify) | 2026-12-22 | All pass on Arch Linux. |
| Following the tuned profile (path unit; saver, balanced, gaming, compile) | 2026-12-22 | On the 7735HS with tuned-next 2.0.0. pm_table about 10 s after each switch, by `tuned-adm` and by the power slider: saver 19 / 17 W, balanced 33 / 33 W, gaming 54 / 35 W, compile 54 / 54 W. Four switches 1.7 s apart ended on the last one. |
| `ryzen-klock status` | 2026-12-22 | Run on the 7735HS as a normal user: shows the active profile, mode and charger. |
| Compile limits | 2026-12-22 | pm_table 54 / 54 W, tctl 90 °C. The gain over balanced is not measured (owner's choice); the memory pin was not checked in this mode. |
| `bench` until `bench off`, refused on battery, stopped by unplugging | not verified on hardware | Unit tests and `DRY_RUN=1` only. |
| Saver after plugging in with no profile switch | 2026-12-22 | Unplugged and plugged in `Ultra-Saver`: pm_table 15 / 7 W, then 19 / 17 W. |
| `scripts/install` over the version with a command per mode | 2026-12-22 | Its steps, run on the 7735HS by a root script: old config kept as `.old.1`, new units active. The script itself: `DRY_RUN=1` and `scripts/test-install`. |
| Real plug and unplug, resume from a normal suspend | 2026-12-22 | Unplugged for 10 s: 15 / 7 W, back to 33 / 33 W 9 s after plugging in. Unplugged for 4 s, plugged in during the apply (the lost event of `61faac5`): the journal shows one apply, with `on_ac` true. Suspended in compile: 54 / 54 W after resume. |
| Battery limit of 12 W sustained | 2026-12-22 | pm_table 15 / 12 W on battery in `Ultra-Saver`; measurement in `docs/FINDINGS.md`. Rows above with 15 / 7 W are from before it. |
| Limits after a reboot | 2026-12-23 | Booted on battery and on the charger in `Ultra-Saver`: the journal shows one apply each, with the right `on_ac`. |
| Two applies at the same moment | 2026-12-23 | Three rounds of two `ryzen-klock apply` at once on the 7735HS: all succeeded, pm_table 33 / 33 W. |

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
