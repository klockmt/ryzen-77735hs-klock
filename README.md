# ryzen-77735hs-klock

Power limits, a game mode and an adaptive iGPU clock for the **AMD Ryzen 7 7735HS**
(Rembrandt-R, Radeon 680M) on Linux, built on [ryzenadj](https://github.com/FlyGoat/RyzenAdj).
Tuned on a Lenovo IdeaPad Slim 3 15ARP10; other Rembrandt laptops may work but are untested.

> **Warning.** This talks to the CPU's power management firmware (SMU). A bad value can
> freeze the machine until a reboot (see [docs/PITFALLS.md](docs/PITFALLS.md)). Nothing here
> survives a reboot, and the config refuses values past the limits measured as safe.

## What it does

| Command | What |
|---|---|
| `ryzen-klock apply` | Applies the `[ac]` or `[battery]` limits from the charger state (the `[game]` limits while game mode runs on AC). Runs at boot, after resume and on plug/unplug. |
| `ryzen-klock game on` | `[game]` limits, then starts the adaptive iGPU clock. |
| `ryzen-klock game off` | Stops the adaptive clock (parking it at `park_mhz`), then normal limits. |
| `ryzen-klock igpu` | The adaptive iGPU clock loop (run by `ryzen-klock-igpu.service`). |
| `ryzen-klock park` | Sets the iGPU clock to `park_mhz`. |

`DRY_RUN=1` prints the `ryzenadj` and `systemctl` calls instead of running them.

### Adaptive iGPU clock

The driver caps the 680M at 2200 MHz. The only way past it is forcing a fixed clock through the
SMU (`ryzenadj --gfx-clk`), which is what Universal x86 Tuning Utility (UXTU) does on Windows. A
forced clock is fixed, so a loop moves it with the load: once per `interval_ms` it reads
`gpu_busy_percent` and the GPU temperature, climbs when the GPU is more than 92 % busy, holds at
87–92 %, and drops when it is idle or above `max_temp`. The algorithm is UXTU's, with three of
its bugs fixed (see `src/governor.rs`).

Measured on the 7735HS (vkmark, details in [docs/FINDINGS.md](docs/FINDINGS.md)): a forced clock
only pays off with power to spare. At 23–33 W a forced 2200 or 2400 MHz scored 25–35 % *below*
the driver's own clocking; at 54 W a forced 2400 MHz matched it (+0.8 %, within noise) at 100 °C.
That is why the adaptive clock only runs in game mode, with the `[game]` limits.

Once a clock is forced, the driver's automatic clocking only comes back after a reboot.

## Install

Needs `ryzenadj` (AUR: `ryzenadj-git`), ideally the `ryzen_smu` module (AUR: `ryzen_smu-dkms-git`),
and a Rust toolchain.

```sh
DRY_RUN=1 scripts/install   # see what it would do
scripts/install             # build, install the binary, units, udev rule and /etc/ryzen-klock.conf
```

Edit `/etc/ryzen-klock.conf` (every key is required; power in mW, temperatures in °C, clocks in MHz).

## Develop

`scripts/check-repo` runs formatting, clippy, the tests and the installer dry run. It needs no root
and no AMD hardware.

## License

GPL-3.0-or-later. The adaptive clock algorithm is ported from
[Universal x86 Tuning Utility](https://github.com/JamesCJ60/Universal-x86-Tuning-Utility) (GPL-3.0).
