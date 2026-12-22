//! The subcommands, written against traits so tests can run them on fakes.

use std::process::Command;

use crate::config::{Config, IgpuLimits, PowerProfile};
use crate::governor::ThermalClock;
use crate::log;
use crate::mode::{Mode, Store};
use crate::platform::Platform;
use crate::sensors::{GpuSensors, PowerSource};
use crate::tuner::Tuner;

pub const WATCH_UNIT: &str = "ryzen-klock-watch.service";
/// The firmware rewrites the limits shortly after a platform profile switch; wait it out.
const FIRMWARE_SETTLE_MS: u32 = 5_000;

pub trait Services {
    fn start(&mut self, unit: &str) -> Result<(), String>;
    fn stop(&mut self, unit: &str) -> Result<(), String>;
}

pub trait Sleeper {
    fn sleep_ms(&mut self, ms: u32);
}

/// What the commands act on; `main` fills it with the real system, tests with fakes.
pub struct Machine<'a> {
    pub charger: &'a dyn PowerSource,
    pub services: &'a mut dyn Services,
    pub platform: &'a mut dyn Platform,
    pub store: &'a mut dyn Store,
    pub tuner: &'a mut dyn Tuner,
    pub sleeper: &'a mut dyn Sleeper,
}

/// Switches to `mode` and remembers it until reboot. On battery only the battery limits apply;
/// the mode takes effect when the charger comes back.
pub fn switch(cfg: &Config, m: &mut Machine, mode: Mode) -> Result<(), String> {
    m.services.stop(WATCH_UNIT)?;
    m.store.set_mode(mode)?;
    if mode != Mode::Bench {
        release_igpu(m)?;
    }
    apply_mode(cfg, m, mode)
}

/// Applies the saved mode for the charger state: at boot and after resume.
pub fn apply(cfg: &Config, m: &mut Machine) -> Result<(), String> {
    let mode = m.store.mode()?;
    apply_mode(cfg, m, mode)
}

/// Handles a charger event. The firmware also sends them without a plug or unplug; those only
/// rewrite the limits, because a full apply would reset the machine in the middle of a game.
pub fn charger_event(cfg: &Config, m: &mut Machine) -> Result<(), String> {
    let mode = m.store.mode()?;
    let on_ac = m.charger.on_ac()?;
    if on_ac.is_none() || on_ac != m.store.applied_on_ac() {
        return apply_mode(cfg, m, mode);
    }
    if on_ac == Some(false) {
        m.tuner.set_limits(&cfg.battery)?;
    } else {
        set_mode_limits(cfg, m, mode)?;
    }
    log::event("limits_refreshed", &[("mode", mode.name().into())]);
    Ok(())
}

/// systemd drops a start request while the service still runs, so a charger event that arrives
/// during the apply is lost. Checking the charger again afterwards catches it.
fn apply_mode(cfg: &Config, m: &mut Machine, mode: Mode) -> Result<(), String> {
    let mut state = m.charger.on_ac()?;
    loop {
        let Some(on_ac) = state else {
            log::event("apply_skipped", &[("reason", "no charger found".into())]);
            return Ok(());
        };
        if on_ac {
            enter(cfg, m, mode)?;
        } else {
            enter_battery(cfg, m, mode)?;
        }
        m.store.set_applied_on_ac(on_ac)?;
        state = m.charger.on_ac()?;
        if state == Some(on_ac) {
            return Ok(());
        }
    }
}

fn enter(cfg: &Config, m: &mut Machine, mode: Mode) -> Result<(), String> {
    m.services.stop(WATCH_UNIT)?;
    m.platform.set_tuned(mode.tuned_profile())?;
    m.sleeper.sleep_ms(FIRMWARE_SETTLE_MS);
    m.platform.pin_memory(mode.pins_memory())?;
    set_mode_limits(cfg, m, mode)?;
    if mode == Mode::Bench {
        m.services.start(WATCH_UNIT)?;
    }
    log::event("mode_applied", &[("mode", mode.name().into())]);
    Ok(())
}

fn set_mode_limits(cfg: &Config, m: &mut Machine, mode: Mode) -> Result<(), String> {
    match mode {
        Mode::Low => m.tuner.reset_slow_time(), // the firmware's own low-power limits
        Mode::Balanced => set_profile(m, &cfg.balanced),
        Mode::Performance => set_profile(m, &cfg.performance),
        Mode::Bench => set_profile(m, &cfg.bench),
    }
}

fn enter_battery(cfg: &Config, m: &mut Machine, mode: Mode) -> Result<(), String> {
    m.services.stop(WATCH_UNIT)?;
    let tuned = if mode == Mode::Low {
        mode.tuned_profile()
    } else {
        "balanced-battery"
    };
    m.platform.set_tuned(tuned)?;
    m.sleeper.sleep_ms(FIRMWARE_SETTLE_MS);
    m.platform.pin_memory(false)?;
    m.tuner.set_limits(&cfg.battery)?;
    log::event("battery_limits_applied", &[("mode", mode.name().into())]);
    Ok(())
}

fn set_profile(m: &mut Machine, profile: &PowerProfile) -> Result<(), String> {
    m.platform.set_boost(profile.cpu_boost)?;
    m.tuner.set_limits(profile)
}

/// A forced clock has no release command; a few seconds of S3 clear it from the SMU.
fn release_igpu(m: &mut Machine) -> Result<(), String> {
    if !m.store.gfx_forced() {
        return Ok(());
    }
    println!("Suspending for a few seconds to release the iGPU clock...");
    m.platform.suspend_briefly().map_err(|e| {
        format!("the iGPU clock is still forced, suspend or reboot to release it: {e}")
    })?;
    m.store.set_gfx_forced(false)?;
    log::event("igpu_released", &[]);
    Ok(())
}

/// The service's stop step: keeps a clock bench forced low until it is released.
pub fn park(limits: &IgpuLimits, store: &dyn Store, tuner: &mut dyn Tuner) -> Result<(), String> {
    if !store.gfx_forced() {
        return Ok(());
    }
    tuner.set_gfx_clock(limits.park_mhz)?;
    log::event("igpu_parked", &[("mhz", limits.park_mhz.to_string())]);
    Ok(())
}

/// The bench service loop: the highest forced iGPU clock that stays under the temperature cutoff.
/// `max_steps` bounds it for tests; the service passes `None`.
pub fn watch(
    limits: &IgpuLimits,
    m: &mut Machine,
    gpu: &mut dyn GpuSensors,
    max_steps: Option<u64>,
) -> Result<(), String> {
    let mode = m.store.mode()?;
    if mode != Mode::Bench {
        return Err(format!(
            "nothing to watch in {} mode; expected bench",
            mode.name()
        ));
    }
    let mut clock = ThermalClock::new(*limits);
    m.store.set_gfx_forced(true)?; // before forcing: a crash in between must still be released
    m.tuner.set_gfx_clock(clock.clock_mhz())?;
    let mut steps = 0;
    while max_steps.is_none_or(|max| steps < max) {
        steps += 1;
        m.sleeper.sleep_ms(limits.interval_ms);
        let temp_c = gpu.temp_c()?;
        if let Some(mhz) = clock.step(temp_c) {
            m.tuner.set_gfx_clock(mhz)?;
            log::event(
                "igpu_clock",
                &[("mhz", mhz.to_string()), ("temp_c", temp_c.to_string())],
            );
        }
    }
    Ok(())
}

pub struct Systemctl {
    pub dry_run: bool,
}

impl Systemctl {
    fn run(&self, verb: &str, unit: &str) -> Result<(), String> {
        if self.dry_run {
            println!("DRY_RUN: systemctl {verb} {unit}");
            return Ok(());
        }
        let status = Command::new("systemctl")
            .args([verb, unit])
            .status()
            .map_err(|e| format!("cannot run systemctl: {e}"))?;
        if status.success() {
            return Ok(());
        }
        Err(format!("systemctl {verb} {unit} failed ({status})"))
    }
}

impl Services for Systemctl {
    fn start(&mut self, unit: &str) -> Result<(), String> {
        self.run("start", unit)
    }

    fn stop(&mut self, unit: &str) -> Result<(), String> {
        self.run("stop", unit)
    }
}

pub struct RealSleeper {
    pub dry_run: bool,
}

impl Sleeper for RealSleeper {
    fn sleep_ms(&mut self, ms: u32) {
        if !self.dry_run {
            std::thread::sleep(std::time::Duration::from_millis(u64::from(ms)));
        }
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
