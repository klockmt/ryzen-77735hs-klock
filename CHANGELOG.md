# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Four power modes: `ryzen-klock low`, `balanced`, `performance` and `bench`, with matching fish
  commands. Performance allows 54 W for about 1 s and then holds 35 W with the memory clock pinned.
- Bench mode: 54 W without a time limit and a forced iGPU clock up to 2400 MHz that backs off from
  95 °C. Leaving it suspends for about 10 s, which releases the forced clock without a reboot.
- The mode is reapplied at boot, after resume and on plug/unplug; on battery the battery limits apply.
- `/etc/ryzen-klock.conf` with strict validation, `scripts/install` with `DRY_RUN=1`,
  `scripts/check-repo`.
- The installer refuses CPUs other than the Ryzen 7 7735HS; `RYZEN_KLOCK_ANY_CPU=1` overrides it.
- Measurements on the 7735HS in `docs/FINDINGS.md`.

### Changed

- The highest forced iGPU clock allowed is 2400 MHz (was 2600): 2500 MHz reached 119 °C.
- The installer replaces a config with the old `[ac]` section or `boost` key and saves it under a name
  that never overwrites an earlier backup (`.old`, `.old.1`, ...).

### Removed

- `ryzen-klock game on|off` and the adaptive iGPU clock, which scored below the driver's own clocking.
- The `boost` config key: the tuned profile owns CPU boost.

### Fixed

- Charger events without a plug or unplug no longer reapply everything; they only rewrite the limits.
- Unplugging and plugging back within a few seconds no longer leaves the battery limits on.
