# Status

What works, since when, and the evidence. Update it in the same change that verifies a feature.

| Feature | Since | Evidence |
|---------|-------|----------|
| `scripts/check-repo` (rustfmt, clippy, 30 unit tests, installer dry run, unit verify) | 2026-12-17 | All pass on Arch Linux, Rust 1.100.1. |
| `ryzen-klock igpu` adaptive clock on real hardware | 2026-12-17 | 7735HS, `[game]` limits 45 W, binary run by hand (not installed): idle 10 s took the clock from 1500 to 1050 MHz; under vkmark it climbed +25 MHz/s up to 2015 MHz, then dropped when the iGPU passed `max_temp` (92 °C); `park` set 400 MHz (`pp_dpm_sclk`); 76 clock changes, no amdgpu kernel errors. vkmark 4649 and 4705: no better than the driver's automatic clocking (33 W: 4612; 54 W: 4832). |
| `apply`, `game on/off`, `park` | 2026-12-17 | Unit tests with fakes; `DRY_RUN=1` prints the expected ryzenadj and systemctl calls. Not yet run through the installed units. |
| `scripts/install` | — | Dry run only (`scripts/test-install`). Not yet installed on a machine. |
