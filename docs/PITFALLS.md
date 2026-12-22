# Pitfalls

Bugs and traps found, why they happened, and the rule each one left. Add a row when a bug is fixed.

| Symptom | Cause | Rule | Test |
|---------|-------|------|------|
| GPU hang at a forced 2800 MHz: SMU stopped answering, the ring reset failed, the screen froze until reboot. | The 680M is not stable there; the SMU accepts the clock anyway. | `max_mhz` is capped at 2400 in the config parser. | `config::tests::clock_above_hard_cap_is_rejected` |
| A forced iGPU clock scored 25–35 % below the driver's automatic clocking. | Short of power, the firmware keeps the iGPU clock and drops memory from 2400 to 1000 MHz. | Force the clock only in bench, with 54 W and the memory pinned. | None: hardware behavior (docs/FINDINGS.md). |
| After a forced clock, the iGPU never returned to automatic clocking; `manual` → `auto` in sysfs did nothing. | The SMU keeps the forced clock until S3 suspend or a reboot. | Stopping the watch service parks the clock (`ExecStopPost`); leaving bench suspends for a few seconds. | `commands::tests::leaving_bench_suspends_before_applying_the_next_mode`, `park_only_acts_on_a_forced_clock` |
| After boot the CPU ran at the firmware's 23 W until the charger was replugged. | A udev rule only fires on plug/unplug; the firmware resets limits at boot and resume. | `ryzen-klock-apply.service` runs at boot and after every sleep target. | `scripts/test-install` ("enables the apply service") |
| Switching the Lenovo platform profile (balanced/performance) reset the limits, including tctl to 100 °C. | The firmware rewrites them on a profile switch. | Set tuned first, wait 5 s, then the limits. A switch made outside ryzen-klock is not covered: run the mode again. | `commands::tests::balanced_sets_limits_after_the_platform_profile` |
| A forced 2500 MHz took the iGPU to 119 °C and 68 W under a 54 W, 90 °C limit. | A forced clock ignores the power and tctl limits. | Never force a clock without a temperature watcher; bench backs off from 95 °C. | `governor::tests::heat_drops_the_clock_fast_down_to_the_minimum` |
| The limits fell back to 33 W in the middle of a run, with the charger plugged in. | The firmware sends `ADP0` change events without a plug or unplug, and each one ran a full apply. | The udev rule starts `charger-event`, which only rewrites the limits when the charger state is the same. | `commands::tests::a_charger_event_without_a_plug_change_only_rewrites_the_limits` |
| Two CPU processes and the iGPU: a higher power limit made the iGPU slower. | At 90 °C the CPU takes the extra power. | Performance holds 35 W. | None: hardware behavior (docs/FINDINGS.md). |
| `fan_mode` 1, 2 or 4 made the fan stop briefly under load. | On this EC they start dust cleaning, not a faster curve. | Leave `fan_mode` at 0. | None: hardware behavior (docs/FINDINGS.md). |
| Unplugged and plugged back within 6 s, the machine stayed on the 15 / 7 W battery limits while charging. | systemd drops a start request for a unit that is still running, and applying takes about 8 s. | Check the charger again after applying, until the applied state matches. | `commands::tests::a_replug_while_the_battery_limits_are_applied_is_not_lost` |
