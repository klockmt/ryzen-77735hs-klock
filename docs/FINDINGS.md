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
- RSMU message 0x5D (the path G-Helper/UXTU use on Rembrandt): accepted (status 1), but the core VID
  read from MSR 0xC0010293 did not move between 0 and −30 at the same load (raw VID 150–151 both).

Runtime undervolt is locked by this firmware. The BIOS setup (e.g. through Smokeless UMAF) is the
remaining route.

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

## Other

- `gpu_metrics` `average_gfxclk` is not a reliable idle reading (it showed 2200 MHz while
  `pp_dpm_sclk` showed 400 MHz); use `pp_dpm_sclk` or hwmon `freq1_input`.
- An `spd5118` hwmon sensor is present: the RAM is DDR5 SO-DIMM, not soldered.
