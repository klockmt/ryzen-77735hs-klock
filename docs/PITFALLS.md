# Pitfalls

Bugs and traps found, why they happened, and the rule each one left. Add a row when a bug is fixed.

| Symptom | Cause | Rule | Test |
|---------|-------|------|------|
| GPU hang at a forced 2800 MHz: SMU stopped answering, the ring reset failed, the screen froze until reboot. | The 680M is not stable there; the SMU accepts the clock anyway. | `max_mhz` is capped at 2600 in the config parser. | `config::tests::clock_above_hard_cap_is_rejected` |
| A forced iGPU clock scored 25–35 % below the driver's automatic clocking. | At 23–33 W a fixed clock starves: the chip keeps the reported clock and does less work. | The adaptive clock runs only in game mode, with the `[game]` limits. | None: hardware behavior (docs/FINDINGS.md). |
| After a forced clock, the iGPU never returned to automatic clocking; `manual` → `auto` in sysfs did nothing. | The SMU keeps the forced clock until reboot. | Stopping the iGPU service parks the clock at `park_mhz` (`ExecStopPost`). | `commands::tests::park_sets_the_park_clock` |
| After boot the CPU ran at the firmware's 23 W until the charger was replugged. | A udev rule only fires on plug/unplug; the firmware resets limits at boot and resume. | `ryzen-klock-apply.service` runs at boot and after every sleep target. | `scripts/test-install` ("enables the apply service") |
| Switching the Lenovo platform profile (balanced/performance) reset the limits, including tctl to 100 °C. | The firmware rewrites them on a profile switch. | Not covered yet: re-run `ryzen-klock apply` after switching. | None. |
| UXTU's adaptive loop never made its wake-up jump, never dropped the clock at 20–50 % load, and averaged the long window from the wrong queue. | Bugs in `iGPUControl.cs`. | Fixed in the port. | `governor::tests::wakes_up_with_a_jump_after_a_long_idle`, `mid_load_also_drops` |
