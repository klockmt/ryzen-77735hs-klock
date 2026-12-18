# Changelog

All notable changes to this project are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- `ryzen-klock apply`: AC, battery or game power limits from the charger state, at boot, after
  resume and on plug/unplug (`ryzen-klock-apply.service`, udev rule).
- `ryzen-klock game on|off`: game limits plus the adaptive iGPU clock, and back.
- `ryzen-klock igpu`: adaptive forced iGPU clock (up to 2400 MHz by default, hard cap 2600),
  ported from Universal x86 Tuning Utility with three of its bugs fixed; parks the clock on stop.
- `/etc/ryzen-klock.conf` with strict validation, `scripts/install` with `DRY_RUN=1`,
  `scripts/check-repo`.
- Measurements on the 7735HS in `docs/FINDINGS.md`.
