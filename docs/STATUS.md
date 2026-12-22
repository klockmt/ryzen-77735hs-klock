# Status

What works, since when, and the evidence. Update it in the same change that verifies a feature.

| Feature | Since | Evidence |
|---------|-------|----------|
| `scripts/check-repo` (rustfmt, clippy, 43 unit tests, installer dry run, unit verify) | 2026-12-22 | All pass on Arch Linux. |
| `scripts/install` over the game mode version | 2026-12-22 | On the 7735HS: old config saved as `.old`, old service removed, `balanced` applied by the service. |
| `low` | 2026-12-22 | pm_table 19 / 17 W, skin 44 °C; tuned logged boost 0 for every CPU (the global `boost` file still reads 1). |
| `balanced` | 2026-12-22 | pm_table 33 / 33 W, tctl 90 °C, skin 46 °C; never above 33.2 W under load. |
| `performance` | 2026-12-22 | pm_table 54 / 35 W, tctl 90 °C, skin 48 °C. Under iGPU load: 0.8 s above 38 W, then 35.0 W; memory stayed at 2400 MHz. |
| `bench` | 2026-12-22 | 15 s of iGPU load: 49.6 W on average, clock between 2000 and 2400 MHz, iGPU at most 96 °C, memory at 2400 MHz, no amdgpu errors. |
| Leaving `bench` | 2026-12-22 | Suspended for about 10 s, then `balanced`; iGPU back to 400–2200 MHz on its own. The pm_table shows the old limits for some seconds after resume. |
| `charger-event` without a plug change | 2026-12-22 | Run by hand in `performance`: limits rewritten, memory still pinned, nothing restarted. |
| Real plug and unplug, resume from a normal suspend, reboot | not verified yet | Unit tests only. |
