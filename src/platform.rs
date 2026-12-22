//! Everything outside the SMU that a mode changes: tuned, CPU boost, memory clock and suspend.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Long enough for the RTC alarm to be reliable, short enough to wait for.
const SUSPEND_SECONDS: u32 = 10;

pub trait Platform {
    fn set_tuned(&mut self, profile: &str) -> Result<(), String>;
    fn set_boost(&mut self, on: bool) -> Result<(), String>;
    /// Holds memory and fabric at their maximum, or hands them back to the driver.
    fn pin_memory(&mut self, pinned: bool) -> Result<(), String>;
    /// S3 for a few seconds: it powers the SMU down, which releases a forced iGPU clock.
    fn suspend_briefly(&mut self) -> Result<(), String>;
}

pub struct Linux {
    pub boost: PathBuf,
    pub gpu_device: PathBuf,
    pub mem_sleep: PathBuf,
    pub dry_run: bool,
}

impl Linux {
    fn run(&self, program: &str, args: &[&str]) -> Result<(), String> {
        if self.dry_run {
            println!("DRY_RUN: {program} {}", args.join(" "));
            return Ok(());
        }
        let out = Command::new(program)
            .args(args)
            .output()
            .map_err(|e| format!("cannot run {program}: {e}"))?;
        if out.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&out.stderr);
        Err(format!(
            "{program} {} failed ({}): {}",
            args.join(" "),
            out.status,
            text.trim()
        ))
    }

    fn write(&self, path: &Path, value: &str) -> Result<(), String> {
        if self.dry_run {
            println!("DRY_RUN: write {value:?} to {}", path.display());
            return Ok(());
        }
        fs::write(path, value).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

impl Platform for Linux {
    fn set_tuned(&mut self, profile: &str) -> Result<(), String> {
        self.run("tuned-adm", &["profile", profile])
    }

    fn set_boost(&mut self, on: bool) -> Result<(), String> {
        self.write(&self.boost, if on { "1" } else { "0" })
    }

    fn pin_memory(&mut self, pinned: bool) -> Result<(), String> {
        let level = self.gpu_device.join("power_dpm_force_performance_level");
        if !pinned {
            return self.write(&level, "auto");
        }
        self.write(&level, "manual")?;
        // amdgpu prints the fabric levels lowest first but indexes them highest first: 0 is the maximum.
        self.write(&self.gpu_device.join("pp_dpm_fclk"), "0")
    }

    fn suspend_briefly(&mut self) -> Result<(), String> {
        let modes = fs::read_to_string(&self.mem_sleep)
            .map_err(|e| format!("cannot read {}: {e}", self.mem_sleep.display()))?;
        if !modes.contains("[deep]") {
            return Err(format!(
                "S3 is not the active suspend mode ({}); expected [deep]",
                modes.trim()
            ));
        }
        self.run(
            "rtcwake",
            &["-m", "mem", "-s", &SUSPEND_SECONDS.to_string()],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempSysfs {
        root: PathBuf,
    }

    impl TempSysfs {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "ryzen-klock-platform-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn linux(&self, dry_run: bool) -> Linux {
            Linux {
                boost: self.root.join("boost"),
                gpu_device: self.root.clone(),
                mem_sleep: self.root.join("mem_sleep"),
                dry_run,
            }
        }

        fn read(&self, file: &str) -> String {
            fs::read_to_string(self.root.join(file)).unwrap()
        }
    }

    impl Drop for TempSysfs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn pins_the_memory_at_index_0_and_releases_it() {
        let fs = TempSysfs::new("pin");
        let mut linux = fs.linux(false);
        linux.pin_memory(true).unwrap();
        assert_eq!(fs.read("power_dpm_force_performance_level"), "manual");
        assert_eq!(fs.read("pp_dpm_fclk"), "0");
        linux.pin_memory(false).unwrap();
        assert_eq!(fs.read("power_dpm_force_performance_level"), "auto");
    }

    #[test]
    fn boost_is_written_as_0_or_1() {
        let fs = TempSysfs::new("boost");
        let mut linux = fs.linux(false);
        linux.set_boost(false).unwrap();
        assert_eq!(fs.read("boost"), "0");
        linux.set_boost(true).unwrap();
        assert_eq!(fs.read("boost"), "1");
    }

    #[test]
    fn refuses_to_suspend_without_s3() {
        let dir = TempSysfs::new("s2idle");
        fs::write(dir.root.join("mem_sleep"), "[s2idle] deep\n").unwrap();
        let err = dir.linux(true).suspend_briefly().unwrap_err();
        assert!(err.contains("expected [deep]"), "{err}");
    }

    #[test]
    fn dry_run_touches_nothing() {
        let fs = TempSysfs::new("dry");
        let mut linux = fs.linux(true);
        linux.set_boost(true).unwrap();
        linux.set_tuned("no-such-profile").unwrap();
        assert!(!fs.root.join("boost").exists());
    }
}
