//! Thin wrapper over the `ryzenadj` CLI: the only code that talks to the SMU.

use std::fs::File;
use std::path::PathBuf;
use std::process::Command;

use crate::config::PowerProfile;

/// What the rest of the program needs from the SMU.
pub trait Tuner {
    fn set_limits(&mut self, profile: &PowerProfile) -> Result<(), String>;
    /// Forces the iGPU clock (`--gfx-clk`). Only S3 suspend or a reboot hands it back to the driver.
    fn set_gfx_clock(&mut self, mhz: u32) -> Result<(), String>;
}

pub struct Ryzenadj {
    pub binary: PathBuf,
    pub dry_run: bool,
    /// Held while ryzenadj runs: the SMU refuses a second caller.
    pub lock: PathBuf,
}

impl Ryzenadj {
    /// A profile switch and a charger event can apply at the same moment. Released on drop.
    fn wait_for_turn(&self) -> Result<File, String> {
        let describe = |e: std::io::Error| format!("cannot lock {}: {e}", self.lock.display());
        if let Some(dir) = self.lock.parent() {
            std::fs::create_dir_all(dir).map_err(describe)?;
        }
        let file = File::create(&self.lock).map_err(describe)?;
        file.lock().map_err(describe)?;
        Ok(file)
    }

    fn run(&self, args: &[String]) -> Result<(), String> {
        if self.dry_run {
            println!("DRY_RUN: {} {}", self.binary.display(), args.join(" "));
            return Ok(());
        }
        let _turn = self.wait_for_turn()?;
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
    use std::os::unix::fs::PermissionsExt;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ryzen-klock-tuner-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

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
            lock: scratch("unit").join("lock"),
        };
        let err = r.set_gfx_clock(400).unwrap_err();
        assert!(err.contains("--gfx-clk=400 failed"), "{err}");
    }

    #[test]
    fn dry_run_never_runs_the_binary() {
        let mut r = Ryzenadj {
            binary: PathBuf::from("/nonexistent/ryzenadj"),
            dry_run: true,
            lock: scratch("unit").join("lock"),
        };
        assert!(r.set_gfx_clock(400).is_ok());
    }

    #[test]
    fn two_callers_never_run_ryzenadj_at_the_same_time() {
        let dir = scratch("overlap");
        let binary = dir.join("ryzenadj");
        // Like the SMU, it fails when another caller is still in.
        let busy = dir.join("busy");
        let script = format!(
            "#!/bin/sh\nmkdir {0} || exit 1\nsleep 0.2\nrmdir {0}\n",
            busy.display()
        );
        std::fs::write(&binary, script).unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
        let callers: Vec<_> = (0..3)
            .map(|_| {
                let mut r = Ryzenadj {
                    binary: binary.clone(),
                    dry_run: false,
                    lock: dir.join("run/lock"),
                };
                std::thread::spawn(move || r.set_gfx_clock(400))
            })
            .collect();
        for caller in callers {
            assert_eq!(caller.join().unwrap(), Ok(()));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
