# Status

What works, since when, and the evidence. Update it in the same change that verifies a feature.

| Feature | Since | Evidence |
|---------|-------|----------|
| `scripts/check-repo` (rustfmt, clippy, 30 unit tests, installer dry run, unit verify) | 2026-12-17 | All pass on Arch Linux, Rust 1.100.1. |
| `ryzen-klock igpu` adaptive clock on real hardware | 2026-12-17 | 7735HS, `[game]` limits 45 W, binary run by hand (not installed): idle 10 s took the clock from 1500 to 1050 MHz; under vkmark it climbed +25 MHz/s up to 2015 MHz, then dropped when the iGPU passed `max_temp` (92 °C); `park` set 400 MHz (`pp_dpm_sclk`); 76 clock changes, no amdgpu kernel errors. vkmark 4649 and 4705: no better than the driver's automatic clocking (33 W: 4612; 54 W: 4832). |
| `apply`, `game on/off`, `park` through the installed units | 2026-12-17 | 7735HS: `ryzen-klock-apply.service` logged `limits_applied` ac 33000 and the pm_table read 33/33/33 W; `game on` gave 45/45/45 W and an active `ryzen-klock-igpu.service` stepping the clock down at idle; `game off` stopped it, `ExecStopPost` logged `igpu_parked` 400 (`pp_dpm_sclk` 400 MHz) and the limits went back to 33 W. Not checked yet: after a reboot, after resume, on plug/unplug. |
| `scripts/install` | 2026-12-17 | `sudo scripts/install` on the 7735HS: built as the calling user (`target/` stays theirs), installed binary, units, udev rule and config, enabled and ran `ryzen-klock-apply.service`. |
