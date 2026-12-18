//! The subcommands, written against traits so tests can run them on fakes.

use std::process::Command;

use crate::config::{Config, IgpuLimits, PowerProfile};
use crate::governor::Governor;
use crate::log;
use crate::sensors::{GpuSensors, PowerSource};
use crate::tuner::Tuner;

pub const IGPU_UNIT: &str = "ryzen-klock-igpu.service";

pub trait Services {
    fn start(&mut self, unit: &str) -> Result<(), String>;
    fn stop(&mut self, unit: &str) -> Result<(), String>;
    fn is_active(&self, unit: &str) -> bool;
}

pub trait Sleeper {
    fn sleep_ms(&mut self, ms: u32);
}

/// Applies the profile for the charger state; the game profile while game mode runs on AC.
pub fn apply(
    cfg: &Config,
    charger: &dyn PowerSource,
    services: &dyn Services,
    tuner: &mut dyn Tuner,
) -> Result<(), String> {
    let Some(on_ac) = charger.on_ac()? else {
        log::event("apply_skipped", &[("reason", "no charger found".into())]);
        return Ok(());
    };
    let (name, profile) = pick_profile(cfg, on_ac, services.is_active(IGPU_UNIT));
    tuner.set_limits(profile)?;
    log::event(
        "limits_applied",
        &[
            ("profile", name.into()),
            ("fast_mw", profile.fast_mw.to_string()),
        ],
    );
    Ok(())
}

fn pick_profile(cfg: &Config, on_ac: bool, game_mode: bool) -> (&'static str, &PowerProfile) {
    match (on_ac, game_mode) {
        (false, _) => ("battery", &cfg.battery),
        (true, true) => ("game", &cfg.game),
        (true, false) => ("ac", &cfg.ac),
    }
}

/// Game mode on: game limits, then the adaptive iGPU service.
pub fn game_on(
    cfg: &Config,
    services: &mut dyn Services,
    tuner: &mut dyn Tuner,
) -> Result<(), String> {
    tuner.set_limits(&cfg.game)?;
    services.start(IGPU_UNIT)?;
    log::event("game_mode", &[("state", "on".into())]);
    Ok(())
}

/// Game mode off: stop the iGPU service (its ExecStopPost parks the clock), then normal limits.
pub fn game_off(
    cfg: &Config,
    charger: &dyn PowerSource,
    services: &mut dyn Services,
    tuner: &mut dyn Tuner,
) -> Result<(), String> {
    services.stop(IGPU_UNIT)?;
    apply(cfg, charger, services, tuner)?;
    log::event("game_mode", &[("state", "off".into())]);
    Ok(())
}

/// A forced clock cannot be handed back to the driver, so stopping means parking it low.
pub fn park(limits: &IgpuLimits, tuner: &mut dyn Tuner) -> Result<(), String> {
    tuner.set_gfx_clock(limits.park_mhz)?;
    log::event("igpu_parked", &[("mhz", limits.park_mhz.to_string())]);
    Ok(())
}

/// The adaptive loop. `max_steps` bounds it for tests; the service passes `None`.
pub fn run_igpu(
    limits: &IgpuLimits,
    sensors: &mut dyn GpuSensors,
    tuner: &mut dyn Tuner,
    sleeper: &mut dyn Sleeper,
    max_steps: Option<u64>,
) -> Result<(), String> {
    let mut governor = Governor::new(*limits);
    tuner.set_gfx_clock(governor.clock_mhz())?;
    log::event("igpu_started", &[("mhz", governor.clock_mhz().to_string())]);
    let mut steps = 0;
    while max_steps.is_none_or(|max| steps < max) {
        steps += 1;
        sleeper.sleep_ms(limits.interval_ms);
        let sample = sensors.sample()?;
        if let Some(mhz) = governor.step(sample) {
            tuner.set_gfx_clock(mhz)?;
            log::event(
                "igpu_clock",
                &[
                    ("mhz", mhz.to_string()),
                    ("busy_pct", sample.busy_pct.to_string()),
                    ("temp_c", sample.temp_c.to_string()),
                ],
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

    fn is_active(&self, unit: &str) -> bool {
        Command::new("systemctl")
            .args(["is-active", "--quiet", unit])
            .status()
            .is_ok_and(|s| s.success())
    }
}

pub struct RealSleeper;

impl Sleeper for RealSleeper {
    fn sleep_ms(&mut self, ms: u32) {
        std::thread::sleep(std::time::Duration::from_millis(u64::from(ms)));
    }
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
