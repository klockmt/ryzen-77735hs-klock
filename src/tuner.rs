//! Thin wrapper over the `ryzenadj` CLI: the only code that talks to the SMU.

use std::path::PathBuf;
use std::process::Command;

use crate::config::PowerProfile;

/// Seconds the firmware averages the slow limit over by default (measured: about 5).
pub const DEFAULT_SLOW_TIME_S: u32 = 5;

/// What the rest of the program needs from the SMU.
pub trait Tuner {
    fn set_limits(&mut self, profile: &PowerProfile) -> Result<(), String>;
    /// Undoes a shorter `slow_time`, which a platform profile switch does not rewrite.
    fn reset_slow_time(&mut self) -> Result<(), String>;
    /// Forces the iGPU clock (`--gfx-clk`). Only S3 suspend or a reboot hands it back to the driver.
    fn set_gfx_clock(&mut self, mhz: u32) -> Result<(), String>;
}

pub struct Ryzenadj {
    pub binary: PathBuf,
    pub dry_run: bool,
}

impl Ryzenadj {
    fn run(&self, args: &[String]) -> Result<(), String> {
        if self.dry_run {
            println!("DRY_RUN: {} {}", self.binary.display(), args.join(" "));
            return Ok(());
        }
        let out = Command::new(&self.binary)
            .args(args)
            .output()
            .map_err(|e| format!("cannot run {}: {e}", self.binary.display()))?;
        if out.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "ryzenadj {} failed ({}): {}",
            args.join(" "),
            out.status,
            text.trim()
        ))
    }
}

impl Tuner for Ryzenadj {
    fn set_limits(&mut self, profile: &PowerProfile) -> Result<(), String> {
        self.run(&limit_args(profile))
    }

    fn reset_slow_time(&mut self) -> Result<(), String> {
        self.run(&[format!("--slow-time={DEFAULT_SLOW_TIME_S}")])
    }

    fn set_gfx_clock(&mut self, mhz: u32) -> Result<(), String> {
        self.run(&[format!("--gfx-clk={mhz}")])
    }
}

/// ryzenadj arguments for one power profile.
pub fn limit_args(p: &PowerProfile) -> Vec<String> {
    vec![
        format!("--stapm-limit={}", p.stapm_mw),
        format!("--fast-limit={}", p.fast_mw),
        format!("--slow-limit={}", p.slow_mw),
        format!("--apu-slow-limit={}", p.apu_slow_mw),
        format!("--slow-time={}", p.slow_time_s),
        format!("--tctl-temp={}", p.tctl_c),
        format!("--apu-skin-temp={}", p.skin_c),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_args_cover_power_time_and_temperature() {
        let p = PowerProfile {
            stapm_mw: 1,
            fast_mw: 2,
            slow_mw: 3,
            apu_slow_mw: 4,
            slow_time_s: 5,
            tctl_c: 6,
            skin_c: 7,
            cpu_boost: true,
        };
        assert_eq!(
            limit_args(&p),
            [
                "--stapm-limit=1",
                "--fast-limit=2",
                "--slow-limit=3",
                "--apu-slow-limit=4",
                "--slow-time=5",
                "--tctl-temp=6",
                "--apu-skin-temp=7"
            ]
        );
    }

    #[test]
    fn failing_binary_reports_its_arguments() {
        let mut r = Ryzenadj {
            binary: PathBuf::from("false"),
            dry_run: false,
        };
        let err = r.set_gfx_clock(400).unwrap_err();
        assert!(err.contains("--gfx-clk=400 failed"), "{err}");
    }

    #[test]
    fn dry_run_never_runs_the_binary() {
        let mut r = Ryzenadj {
            binary: PathBuf::from("/nonexistent/ryzenadj"),
            dry_run: true,
        };
        assert!(r.set_gfx_clock(400).is_ok());
    }
}
