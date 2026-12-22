//! The four power modes and the small state kept in `/run`, which a reboot clears on purpose:
//! the machine always starts in balanced, and a reboot also releases a forced iGPU clock.

use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Low,
    Balanced,
    Performance,
    Bench,
}

impl Mode {
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Low, Self::Balanced, Self::Performance, Self::Bench]
            .into_iter()
            .find(|m| m.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
            Self::Bench => "bench",
        }
    }

    /// The tuned profile that goes with the mode; it also sets the Lenovo platform profile.
    pub fn tuned_profile(self) -> &'static str {
        match self {
            Self::Low => "powersave",
            Self::Balanced => "balanced",
            Self::Performance | Self::Bench => "throughput-performance",
        }
    }

    /// Under a power limit the firmware drops memory to 1000 MHz to keep a high iGPU clock.
    pub fn pins_memory(self) -> bool {
        matches!(self, Self::Performance | Self::Bench)
    }
}

pub trait Store {
    fn mode(&self) -> Result<Mode, String>;
    fn set_mode(&mut self, mode: Mode) -> Result<(), String>;
    /// True while a forced iGPU clock is still in the SMU.
    fn gfx_forced(&self) -> bool;
    fn set_gfx_forced(&mut self, forced: bool) -> Result<(), String>;
    /// Charger state of the last full apply; `None` before the first one.
    fn applied_on_ac(&self) -> Option<bool>;
    fn set_applied_on_ac(&mut self, on_ac: bool) -> Result<(), String>;
}

pub struct RunDir {
    pub dir: PathBuf,
    pub dry_run: bool,
}

impl RunDir {
    fn read_flag(&self, file: &str) -> Option<bool> {
        match fs::read_to_string(self.dir.join(file)).ok()?.trim() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        }
    }

    fn write_flag(&self, file: &str, on: bool) -> Result<(), String> {
        self.write(file, if on { "1\n" } else { "0\n" })
    }

    fn write(&self, file: &str, text: &str) -> Result<(), String> {
        let path = self.dir.join(file);
        if self.dry_run {
            println!("DRY_RUN: write {:?} to {}", text.trim(), path.display());
            return Ok(());
        }
        fs::create_dir_all(&self.dir)
            .and_then(|()| fs::write(&path, text))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

impl Store for RunDir {
    fn mode(&self) -> Result<Mode, String> {
        let path = self.dir.join("mode");
        if !path.exists() {
            return Ok(Mode::Balanced);
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Mode::from_name(text.trim()).ok_or_else(|| {
            format!(
                "{}: unknown mode {:?}; expected low, balanced, performance or bench",
                path.display(),
                text.trim()
            )
        })
    }

    fn set_mode(&mut self, mode: Mode) -> Result<(), String> {
        self.write("mode", &format!("{}\n", mode.name()))
    }

    fn gfx_forced(&self) -> bool {
        self.read_flag("gfx-forced").unwrap_or(false)
    }

    fn set_gfx_forced(&mut self, forced: bool) -> Result<(), String> {
        self.write_flag("gfx-forced", forced)
    }

    fn applied_on_ac(&self) -> Option<bool> {
        self.read_flag("on-ac")
    }

    fn set_applied_on_ac(&mut self, on_ac: bool) -> Result<(), String> {
        self.write_flag("on-ac", on_ac)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str, dry_run: bool) -> RunDir {
        let dir =
            std::env::temp_dir().join(format!("ryzen-klock-mode-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        RunDir { dir, dry_run }
    }

    #[test]
    fn names_round_trip() {
        for name in ["low", "balanced", "performance", "bench"] {
            assert_eq!(Mode::from_name(name).unwrap().name(), name);
        }
        assert_eq!(Mode::from_name("turbo"), None);
    }

    #[test]
    fn nothing_saved_means_balanced_and_not_forced() {
        let s = store("empty", false);
        assert_eq!(s.mode().unwrap(), Mode::Balanced);
        assert!(!s.gfx_forced());
        assert_eq!(s.applied_on_ac(), None);
    }

    #[test]
    fn saves_and_reads_back() {
        let mut s = store("save", false);
        s.set_mode(Mode::Bench).unwrap();
        s.set_gfx_forced(true).unwrap();
        s.set_applied_on_ac(false).unwrap();
        assert_eq!(s.applied_on_ac(), Some(false));
        assert_eq!(s.mode().unwrap(), Mode::Bench);
        assert!(s.gfx_forced());
        s.set_gfx_forced(false).unwrap();
        assert!(!s.gfx_forced());
        fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn dry_run_writes_nothing() {
        let mut s = store("dry", true);
        s.set_mode(Mode::Low).unwrap();
        assert!(!s.dir.exists());
    }
}
