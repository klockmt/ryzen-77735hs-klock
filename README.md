# ryzen-77735hs-klock

Four power modes for the **AMD Ryzen 7 7735HS** (Rembrandt-R, Radeon 680M) on Linux, built on
[ryzenadj](https://github.com/FlyGoat/RyzenAdj) and [tuned](https://tuned-project.org/).
Tuned on a Lenovo IdeaPad Slim 3 15ARP10; other Rembrandt laptops may work but are untested.

> **Warning.** This talks to the CPU's power management firmware (SMU). A bad value can
> freeze the machine until a reboot (see [docs/PITFALLS.md](docs/PITFALLS.md)). Nothing here
> survives a reboot, and the config refuses values past the limits measured as safe.

## Modes

| Command | Power | Also |
|---|---|---|
| `ryzen-klock low` | the firmware's low-power limits (19 W, 17 W sustained) | CPU boost off (tuned `powersave`) |
| `ryzen-klock balanced` | 33 W | the mode after every boot |
| `ryzen-klock performance` | 54 W for about 1 s, then 35 W | memory pinned at its maximum, 90 °C limit |
| `ryzen-klock bench` | 54 W with no time limit | memory pinned, iGPU forced up to 2400 MHz, 100 °C CPU limit; for tests only |

With the bundled fish file the modes are plain commands: `low`, `balanced`, `performance`, `bench`.

- On battery every mode uses the `[battery]` limits; the chosen mode comes back with the charger.
- The mode survives suspend but not a reboot.
- `DRY_RUN=1` prints what would change instead of changing it.

### Bench and the forced iGPU clock

The driver caps the 680M at 2200 MHz. The only way past it is forcing a clock through the SMU
(`ryzenadj --gfx-clk`), and a forced clock **ignores the power and temperature limits**: 2500 MHz
reached 119 °C. Bench therefore caps it at 2400 MHz and runs a watcher that reads the temperature
4 times a second and drops the clock by 100 MHz per reading from 95 °C on.

The SMU has no known command to give the clock back, but S3 suspend clears it. Leaving bench
**suspends the machine for about 10 seconds** and then applies the new mode.

The numbers behind each value are in [docs/FINDINGS.md](docs/FINDINGS.md).

## Install

Needs `ryzenadj` (AUR: `ryzenadj-git`), `tuned`, ideally the `ryzen_smu` module (AUR: `ryzen_smu-dkms-git`),
and a Rust toolchain.

```sh
DRY_RUN=1 scripts/install   # see what it would do
scripts/install             # build, install the binary, units, udev rule, fish commands and config
```

Edit `/etc/ryzen-klock.conf` (every key is required; units are in the file).

## Develop

`scripts/check-repo` runs formatting, clippy, the tests and the installer dry run. It needs no root
and no AMD hardware.

## License

GPL-3.0-or-later.
