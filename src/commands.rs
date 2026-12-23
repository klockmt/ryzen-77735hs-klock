//! The subcommands, written against traits so tests can run them on fakes.

use std::process::Command;

use crate::config::{Config, IgpuLimits};
use crate::governor::ThermalClock;
use crate::log;
use crate::mode::{Mode, Store};
use crate::platform::Platform;
use crate::sensors::{GpuSensors, PowerSource, TunedProfile, TunedState};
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
    pub tuned: &'a dyn TunedState,
    pub services: &'a mut dyn Services,
    pub platform: &'a mut dyn Platform,
    pub store: &'a mut dyn Store,
    pub tuner: &'a mut dyn Tuner,
    pub sleeper: &'a mut dyn Sleeper,
}

/// Everything that decides the limits. Two equal targets need no new apply.
#[derive(PartialEq, Eq)]
struct Target {
    on_ac: bool,
    bench: bool,
    tuned: TunedProfile,
}

impl Target {
    /// `None` without a charger sensor: no limits are known for such a machine.
    fn read(m: &Machine) -> Result<Option<Self>, String> {
        Ok(m.charger.on_ac()?.map(|on_ac| Self {
            on_ac,
            bench: m.store.bench(),
            tuned: m.tuned.active(),
        }))
    }

    fn mode(&self) -> Mode {
        if self.bench {
            return Mode::Bench;
        }
        self.tuned.mode().unwrap_or(Mode::Balanced)
    }
}

/// Applies the limits for the charger, bench and the tuned profile: when tuned switches, at boot
/// and after resume.
///
/// systemd drops a start request while the service still runs, so a change during the apply starts
/// nothing. Reading the target again before and after writing catches it; the one before
/// writing keeps the charger limits from landing just after an unplug.
pub fn apply(cfg: &Config, m: &mut Machine) -> Result<(), String> {
    let mut target = Target::read(m)?;
    while let Some(wanted) = target {
        m.services.stop(WATCH_UNIT)?;
        m.sleeper.sleep_ms(FIRMWARE_SETTLE_MS);
        target = Target::read(m)?;
        if target.as_ref() != Some(&wanted) {
            continue;
        }
        enter(cfg, m, &wanted)?;
        target = Target::read(m)?;
        if target.as_ref() == Some(&wanted) {
            return Ok(());
        }
    }
    log::event("apply_skipped", &[("reason", "no charger found".into())]);
    Ok(())
}

/// Handles a charger event. The firmware also sends them without a plug or unplug; those only
/// rewrite the limits, because a full apply would reset the machine in the middle of a game.
pub fn charger_event(cfg: &Config, m: &mut Machine) -> Result<(), String> {
    match Target::read(m)? {
        Some(target) if m.store.applied_on_ac() == Some(target.on_ac) => {
            write_limits(cfg, m, &target)?;
            log_target("limits_refreshed", &target);
            Ok(())
        }
        _ => apply(cfg, m),
    }
}

/// Starts bench mode, which holds until `bench_off`: tuned switches meanwhile rewrite the bench
/// limits, because following them would need the suspend that releases the iGPU clock.
pub fn bench_on(cfg: &Config, m: &mut Machine) -> Result<(), String> {
    if m.charger.on_ac()? != Some(true) {
        return Err("bench needs the charger; plug it in first".into());
    }
    if let Some(hint) = bench_hint(m.tuned) {
        println!("{hint}");
    }
    m.store.set_bench(true)?;
    apply(cfg, m)
}

/// Bench keeps the active tuned profile, which still sets the governor, boost and platform profile.
fn bench_hint(tuned: &dyn TunedState) -> Option<String> {
    if tuned.active().mode() == Some(Mode::Gaming) {
        return None;
    }
    let profile = if tuned.has_profile("Gaming-mode") {
        "Gaming-mode"
    } else {
        "throughput-performance"
    };
    Some(format!(
        "For the highest score, run `tuned-adm profile {profile}` before bench."
    ))
}

/// Leaves bench mode and follows tuned again. A failed suspend still drops the bench limits.
pub fn bench_off(cfg: &Config, m: &mut Machine) -> Result<(), String> {
    m.store.set_bench(false)?; // first: from here on the watcher refuses to start
    m.services.stop(WATCH_UNIT)?;
    let released = release_igpu(m);
    apply(cfg, m)?;
    released
}

/// The lines of `ryzen-klock status`. The mode is the one tuned asks for, also while bench is on.
pub fn status(m: &Machine) -> Result<String, String> {
    let tuned = m.tuned.active();
    let charger = match m.charger.on_ac()? {
        Some(true) => "plugged in",
        Some(false) => "unplugged, battery limits",
        None => "not found, no limits are applied",
    };
    Ok(format!(
        "tuned profile: {}\nmode: {}\ncharger: {charger}\nbench: {}",
        tuned.label(),
        tuned.mode().unwrap_or(Mode::Balanced).name(),
        if m.store.bench() { "on" } else { "off" },
    ))
}

fn enter(cfg: &Config, m: &mut Machine, target: &Target) -> Result<(), String> {
    m.platform
        .pin_memory(target.on_ac && target.mode().pins_memory())?;
    write_limits(cfg, m, target)?;
    if target.on_ac && target.bench {
        m.services.start(WATCH_UNIT)?;
    }
    m.store.set_applied_on_ac(target.on_ac)?;
    if target.tuned.mode().is_none() {
        log::event("unknown_tuned_profile", &[("tuned", target.tuned.label())]);
    }
    log_target("mode_applied", target);
    Ok(())
}

fn write_limits(cfg: &Config, m: &mut Machine, target: &Target) -> Result<(), String> {
    if !target.on_ac {
        return m.tuner.set_limits(&cfg.battery);
    }
    match target.mode() {
        Mode::Saver => m.tuner.set_limits(&cfg.saver),
        Mode::Balanced => m.tuner.set_limits(&cfg.balanced),
        Mode::Gaming => m.tuner.set_limits(&cfg.gaming),
        Mode::Compile => m.tuner.set_limits(&cfg.compile),
        Mode::Bench => m.tuner.set_limits(&cfg.bench),
    }
}

fn log_target(event: &str, target: &Target) {
    log::event(
        event,
        &[
            ("mode", target.mode().name().into()),
            ("tuned", target.tuned.label()),
            ("on_ac", target.on_ac.to_string()),
        ],
    );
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
    if !m.store.bench() {
        return Err("bench is off, nothing to watch; start it with `ryzen-klock bench`".into());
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
