# Findings on the Ryzen 7 7735HS

Measured on 2026-12-17 on a Lenovo IdeaPad Slim 3 15ARP10 (BIOS QBCN29WW, Insyde), Arch Linux,
kernel 7.3.8, ryzenadj 0.19.0 with `ryzen_smu`, SMU BIOS interface 20, PM table 0x450005.

## Power limits

| Setting | Result |
|---|---|
| Firmware default after boot (balanced) | 23 W fast limit |
| 33 W STAPM/fast/slow | All-core ~3.5 GHz at 33 W, 88 °C |
| 54 W STAPM/fast/slow | Accepted; 54.6 W for ~6 s, then tctl 90 °C pulls it down to ~34 W within 45 s |
| 54 W + Lenovo "performance" profile | ~37 W sustained, 3.6–3.7 GHz, 95–100 °C: the profile switch reset tctl to 100 °C |

The cooling holds about 33–37 W. Limits above that only buy a short burst.

## Curve Optimizer (undervolt)

- `ryzenadj --set-coall` (MP1 message 0x4C): `set_coall is rejected by SMU`, even for 0.
- `--set-coper` (0x4B) and `--set-cogfx` (iGPU, PSMU 0xB7): also rejected (2026-12-22).
- RSMU message 0x5D: accepted (status 1), but the core VID read from MSR 0xC0010293 did not move
  between 0 and −30 at the same load (raw VID 150–151 both). G-Helper sends 0x4C on Rembrandt and uses
  0x5D only for Strix Halo, so this may not be the Curve Optimizer message here at all.

Undervolt is locked. AMD lists the 7735HS as not unlocked for overclocking, and G-Helper users report
the same rejection on the 6800H while the 6900HS/HX accept it. The Smokeless UMAF menus of this
machine show no Curve Optimizer either.

## iGPU clock (680M)

`pp_od_clk_voltage` allows 200–2200 MHz. `ryzenadj --gfx-clk` (PSMU 0x89) forces any clock.
vkmark, 1920×1080, phong + effect2d scenes, 15 s each:

| Setup | Scores | Note |
|---|---|---|
| auto, 23 W | 3728, 3844 | |
| forced 2400, 23 W | 2941, 2575 | 25–35 % slower |
| forced 2200, 23 W | 2566, 3242 | slower than auto at the same clock |
| forced 2400 → 2700, 33 W | 4113 → 2713 | each step slower; clock reads back as set |
| forced 2800, 33 W | GPU hang | SMU stopped answering, ring reset failed, reboot needed |
| auto, 33 W | 4656, 4568 | |
| auto, 54 W | 4825, 4838 | +4.8 %, iGPU 90 °C |
| forced 2400, 54 W | 4906, 4839 | +0.8 % over auto 54 W, iGPU 100 °C |

A forced clock starves without power to spare: the chip keeps the reported clock and does less work.

The vkmark scenes above also depend on the CPU. The tables below use `effect2d` at 3840×2160, which
is GPU-bound, and were measured on 2026-12-22 with kernel 7.3.9 and 54 W set in the BIOS SMU menu
(without that, ryzenadj cannot go past 33 W).

### Short bursts (15 s, cool start)

| Setup | iGPU alone | iGPU with 2 CPU processes | Peak iGPU temperature |
|---|---|---|---|
| auto, 33 W | 767 | 750 | 72 °C |
| auto, 45 W | 817 | 818 | 87 °C |
| auto, 54 W | 817 | 764 | 91 °C |
| forced 2400, 45 W | 801 | 789 | 94 °C |
| forced 2400, 54 W | 866 | 836 | 101 °C |
| forced 2500, 54 W | 802 | 795 | 119 °C, 68 W drawn |
| forced 2300, 45 W, memory pinned | 852 | – | 88 °C |
| forced 2400, 45 or 54 W, memory pinned | stopped at the 95 °C cutoff | | |

- **Why a forced clock loses:** short of power, the firmware keeps the iGPU clock and drops memory from
  2400 to 1000 MHz (fabric 1800 to 500). Pinning the fabric clock in the driver prevents that
  (`pp_dpm_fclk` index 0 is the maximum, although it is printed last).
- A forced clock ignores the power limit and the tctl limit.
- S3 suspend releases a forced clock (tested once: 800 MHz before, 400–2200 MHz after 15 s of suspend).

### Heat-soaked (150 s of load, then 60 s scored; iGPU with 2 CPU processes)

| Sustained limit | iGPU | CPU (MB/s) | Real power | iGPU temperature |
|---|---|---|---|---|
| 33 W | 704 | 1453 | 33 W | 83 °C |
| 35 W, memory pinned | 736 | 1435 | 35 W | 85 °C |
| 35 W, memory pinned, boost off | 740 | 1489 | 35 W | 83 °C |
| 37 W, memory pinned | 753 | 1455 | 37 W | 88 °C |
| 40 W, memory pinned | 640 | 3560 | 38 W | 90 °C |
| 45 W | 611 | 3512 | 37 W | 90 °C |
| 45 W, boost off | 698 | 3046 | 35 W | 90 °C |
| 54 W | 607 | 3534 | 36 W | 90 °C |

Once the chip reaches 90 °C the CPU takes the extra power and the iGPU loses 10–15 %. 35 W is the
highest limit that kept a margin. The 33, 45 and 54 W rows ran without the memory pin.

### CPU only

| Threads | 33 W | 45 W | 54 W |
|---|---|---|---|
| 1 (MB/s, 10 s) | 2194 | 2203 | 2200 |
| 2 | 4310 | 4307 | 4311 |
| 4 | 8384 | 8392 | 8386 |
| 8 | 15464 | 16202 | 16203 |
| 16 (15 s) | 27291 | 28556 | 28409 |

Heat-soaked with 16 threads, 40 W scored 0.5 % over 33 W: both sit at 89–90 °C.

## Firmware limits per platform profile

| Profile | Fast / slow | Skin limit | tctl |
|---|---|---|---|
| `low-power` | 19 / 17 W | 44 °C | 100 °C |
| `balanced` | 33 / 27 W | 46 °C | 100 °C |
| `performance` | 33 / 27 W | 46 °C | 100 °C |

The skin sensor reads 0, so the skin limit should have no effect here. The slow limit is averaged over
about 5 s by default: a 54 W burst lasts 4.6 s. `--slow-time=1` cuts that to 0.8 s.

## How tuned reports a switch

Read in the source of tuned 2.29.0 and systemd (`src/core/path.c`), not measured:

- tuned truncates and rewrites `/etc/tuned/active_profile` in place, on every switch and on every start,
  and closes it. `PathChanged` fires on that close.
- It writes the file **before** it applies the profile, so the platform profile changes a moment later.
- systemd drops the watch of a path unit while its service runs; a write during that time starts nothing.

## Not measured yet

- `[compile]`: 54 W with 90 °C. The all-core runs above suggest only a short gain over 33 W: 54 W lasted
  about 6 s and fell to ~34 W within 45 s, and 40 W scored 0.5 % over 33 W once hot.
- The memory pin during a CPU-only compile. Without iGPU load the driver may leave memory at 1000 MHz.

## Memory speed (2026-12-23)

- Two 8 GB DDR5 modules, one per channel: one soldered (`Row Of Chips`) and one SO-DIMM. Both report
  5600 MT/s and run at 4800 (`udevadm info -e`, `MEMORY_DEVICE_*`).
- 2400 MHz is that 4800 MT/s (two transfers per clock), and AMD's maximum for DDR5 on the 7735HS.
- Linux cannot go higher: the firmware sets the speed while booting, and the driver only offers the two
  states it left (`pp_dpm_mclk`: 1000 and 2400 MHz). `pp_od_clk_voltage` covers the iGPU clock only, and
  ryzenadj has no memory clock option.
- Not tried: a higher speed from a hidden firmware menu (Smokeless UMAF). No report of it working on this
  CPU was found, and a memory speed that fails can keep the laptop from starting. One module is soldered,
  so swapping modules is no way out. An IdeaPad 3 was left dead by another clock changed in UMAF and
  needed its firmware chip rewritten with a programmer
  ([report](https://github.com/DavidS95/Smokeless_UMAF/discussions/65)).

## Fan

- The speed is readable: EC RAM byte 0x06 (`FANS` in the DSDT), in units of 100 rpm.
- Automatic control reaches 4000 rpm under sustained load; the maximum is 4500 rpm.
- `fan_mode` 0 is automatic (reads back 133). 1, 2 and 4 gave the same cooling, and 2 is dust cleaning:
  about 8 s at 4500 rpm, then a dip to 800 rpm. Restarting it every 6 s still oscillated (3529 rpm on
  average) and scored worse than automatic. The modes leave the fan automatic.
- The PWM register documented for the IdeaPad 3 14ALC6 does not apply: that EC is an IT8227, this one
  identifies as 0x5508.

## Other

- `gpu_metrics` `average_gfxclk` is not a reliable idle reading (it showed 2200 MHz while
  `pp_dpm_sclk` showed 400 MHz); use `pp_dpm_sclk` or hwmon `freq1_input`.

## Battery: lowest sustained limit (2026-12-22)

15 W peak, tctl 70 °C, tuned `Balanced`, four background workers at about 40 % of a core each. A short
task (a Python start with a few imports) ran every 0.6 s for 30 s; two runs of each limit in random
order, 96 tasks per limit. p95 is the mean of the two runs.

| Sustained limit | Median | p95 | Worst |
|-----------------|--------|-----|-------|
| 7 W | 76 ms | 91 ms | 111 ms |
| 9 W | 68 ms | 80 ms | 97 ms |
| 12 W | 60 ms | 67 ms | 78 ms |
| 15 W | 59 ms | 66 ms | 74 ms |
| 17 W | 58 ms | 64 ms | 73 ms |

- 12 W is the knee, so it is the battery limit.
- The battery's own reading moved between 16 and 24 W with no relation to the limit: what 12 W costs in
  battery life is not known. It can only cost under sustained load.
- Blind test by the owner in `Ultra-Saver`, 4 minutes each of normal use: no stutter at 7, 9 or 12 W, so
  light use does not show the difference.
