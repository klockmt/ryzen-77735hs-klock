# ryzen-77735hs-klock

Power limits for the **AMD Ryzen 7 7735HS** (Rembrandt-R, Radeon 680M) on Linux that follow the active
[tuned](https://tuned-project.org/) profile, built on [ryzenadj](https://github.com/FlyGoat/RyzenAdj).
Tuned on a Lenovo IdeaPad Slim 3 15ARP10; other Rembrandt laptops may work but are untested.

> **Warning.** This talks to the CPU's power management firmware (SMU). A bad value can
> freeze the machine until a reboot (see [docs/PITFALLS.md](docs/PITFALLS.md)). Nothing here
> survives a reboot, and the config refuses values past the limits measured as safe.

## Modes

tuned decides the mode. Switch profiles with `tuned-adm profile NAME`, the desktop power slider (through
`tuned-ppd`) or a script; ryzen-klock sees the switch in `/etc/tuned/active_profile` and writes the
limits about 8 s later, once the firmware has finished its own. Stock tuned is enough; the capitalized
profiles come from the optional tuned-next.

| tuned profile | Mode | Power on the charger | Also |
|---|---|---|---|
| `Ultra-Saver`, `powersave` | saver | the firmware's low-power limits (19 W, 17 W sustained) | |
| `Balanced`, `balanced`, `balanced-battery` | balanced | 33 W | |
| `Gaming-mode`, `throughput-performance` | gaming | 54 W for about 1 s, then 35 W | memory pinned at its maximum, 90 °C limit |
| `Kernel-comp` | compile | 54 W until the 90 °C limit lowers it (not measured yet) | memory pinned |
| any other | balanced | 33 W | logged |

- On battery every mode uses the `[battery]` limits (15 W, 7 W sustained) and leaves the memory alone.
- tuned owns the CPU governor, energy preference, boost and the platform profile. ryzen-klock owns only
  the watts, the temperature limits, `slow_time` and the memory pin.
- `ryzen-klock status` shows the tuned profile, the mode, the charger state and whether bench is on.
- `DRY_RUN=1` prints what would change instead of changing it.

### Bench and the forced iGPU clock

`ryzen-klock bench` (or `bench` in fish) is for tests only: 54 W with no time limit, memory pinned, iGPU
forced up to 2400 MHz and a 100 °C CPU limit. It keeps the active tuned profile, so switch to
`throughput-performance` or `Gaming-mode` first for the highest scores. It needs the charger and holds
until `ryzen-klock bench off`: a profile switch meanwhile pauses the forced clock for a few seconds, and
its power limits wait for `bench off`. Unplugging stops the clock watcher and uses the battery limits;
bench comes back with the charger.

The driver caps the 680M at 2200 MHz. The only way past it is forcing a clock through the SMU
(`ryzenadj --gfx-clk`), and a forced clock **ignores the power and temperature limits**: 2500 MHz
reached 119 °C. Bench therefore caps it at 2400 MHz and runs a watcher that reads the temperature
4 times a second and drops the clock by 100 MHz per reading from 95 °C on.

The SMU has no known command to give the clock back, but S3 suspend clears it. `bench off`
**suspends the machine for about 10 seconds** and then follows tuned again.

The numbers behind each value are in [docs/FINDINGS.md](docs/FINDINGS.md).

## Install

Needs `ryzenadj` (AUR: `ryzenadj-git`), `tuned`, ideally the `ryzen_smu` module (AUR: `ryzen_smu-dkms-git`),
and a Rust toolchain.

```sh
DRY_RUN=1 scripts/install   # see what it would do
scripts/install             # build, install the binary, units, udev rule, fish function and config
```

The installer refuses other CPUs; `RYZEN_KLOCK_ANY_CPU=1` overrides that at your own risk. A config from
an older version is saved as `/etc/ryzen-klock.conf.old` (or `.old.1`, ...) and replaced.

Edit `/etc/ryzen-klock.conf` (every key is required; units are in the file).

## Develop

`scripts/check-repo` runs formatting, clippy, the tests and the installer dry run. It needs no root
and no AMD hardware.

## License

GPL-3.0-or-later.
