# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- The power limits follow the active tuned profile, whoever switches it: saver (19 W,
  17 W sustained), balanced (33 W), gaming (54 W for about 1 s, then 35 W, memory clock pinned) and
  compile (54 W, memory pinned, not measured yet).
  Stock tuned profiles and the tuned-next ones are recognized; any other means balanced.
- Bench mode: 54 W without a time limit and a forced iGPU clock up to 2400 MHz that backs off from
  95 °C. `ryzen-klock bench off` suspends for about 10 s, which releases the forced clock without a
  reboot, and follows tuned again. Bench refuses to start on battery, and
  names the tuned profile to switch to first when the active one is not a gaming one. The fish
  function is `bench`.
- `ryzen-klock status` shows the tuned profile, the mode, the charger state and whether bench is on.
- The limits are reapplied at boot, after resume and on plug/unplug; on battery the battery limits apply.
- `/etc/ryzen-klock.conf` with strict validation, `scripts/install` with `DRY_RUN=1`,
  `scripts/check-repo`.
- The installer refuses CPUs other than the Ryzen 7 7735HS; `RYZEN_KLOCK_ANY_CPU=1` overrides it.
- Measurements on the 7735HS in `docs/FINDINGS.md`.

### Changed

- The battery limit is 12 W sustained (was 7 W): short tasks under background load took 27 % longer at 7 W.
- The highest forced iGPU clock allowed is 2400 MHz (was 2600): 2500 MHz reached 119 °C.
- The installer replaces a config with an old section (`[ac]`, `[performance]`) or the `boost` key and
  saves it under a name that never overwrites an earlier backup (`.old`, `.old.1`, ...).

### Removed

- `ryzen-klock game on|off` and the adaptive iGPU clock, which scored below the driver's own clocking.
- The commands `low`, `balanced` and `performance`, and their fish functions: switch the tuned profile.
- The `[performance]` config section: it is `[gaming]`, so the sections match the modes.
- The `boost` config key: the tuned profile owns CPU boost.

### Fixed

- A profile switch and a charger event at the same moment no longer make one of the two fail.
- Charger events without a plug or unplug no longer reapply everything; they only rewrite the limits.
- Unplugging and plugging back within a few seconds no longer leaves the battery limits on.
- A profile switch or charger change while the limits are being applied is no longer lost.
