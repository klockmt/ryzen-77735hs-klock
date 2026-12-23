//! The power modes and the small state kept in `/run`, which a reboot clears on purpose: a reboot
//! also releases a forced iGPU clock, so bench never outlives it.

use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Saver,
    Balanced,
    Gaming,
    Compile,
    Bench,
}

impl Mode {
    /// The mode that follows a tuned profile, or `None` for a profile not listed here.
    /// The capitalized names are the tuned-next profiles, the others ship with tuned.
    pub fn for_tuned_profile(profile: &str) -> Option<Self> {
        match profile {
            "Ultra-Saver" | "powersave" => Some(Self::Saver),
            "Balanced" | "balanced" | "balanced-battery" => Some(Self::Balanced),
            "Gaming-mode" | "throughput-performance" => Some(Self::Gaming),
            "Kernel-comp" => Some(Self::Compile),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Saver => "saver",
            Self::Balanced => "balanced",
            Self::Gaming => "gaming",
            Self::Compile => "compile",
            Self::Bench => "bench",
        }
    }

    /// Under a power limit the firmware drops memory to 1000 MHz to keep a high iGPU clock, and
    /// without iGPU load the driver leaves it there.
    pub fn pins_memory(self) -> bool {
        matches!(self, Self::Gaming | Self::Compile | Self::Bench)
    }
}

pub trait Store {
    /// True from `bench` until `bench off`; tuned is not followed meanwhile.
    fn bench(&self) -> bool;
    fn set_bench(&mut self, on: bool) -> Result<(), String>;
    /// True while a forced iGPU clock is still in the SMU.
    fn gfx_forced(&self) -> bool;
    fn set_gfx_forced(&mut self, forced: bool) -> Result<(), String>;
    /// Charger state of the last full apply; `None` before the first one.
    fn applied_on_ac(&self) -> Option<bool>;
    fn set_applied_on_ac(&mut self, on_ac: bool) -> Result<(), String>;
}

pub struct RunDir {
    dir: PathBuf,
    dry_run: bool,
    /// What a dry run would have saved, so `DRY_RUN=1 ryzen-klock bench` prints the bench steps.
    dry_bench: Option<bool>,
}

impl RunDir {
    pub fn new(dir: PathBuf, dry_run: bool) -> Self {
        Self {
            dir,
            dry_run,
            dry_bench: None,
        }
    }

    fn read_flag(&self, file: &str) -> Option<bool> {
        match fs::read_to_string(self.dir.join(file)).ok()?.trim() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        }
    }

    fn write_flag(&self, file: &str, on: bool) -> Result<(), String> {
        let path = self.dir.join(file);
        let text = if on { "1" } else { "0" };
        if self.dry_run {
            println!("DRY_RUN: write {text:?} to {}", path.display());
            return Ok(());
        }
        fs::create_dir_all(&self.dir)
            .and_then(|()| fs::write(&path, format!("{text}\n")))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

impl Store for RunDir {
    fn bench(&self) -> bool {
        self.dry_bench
            .or_else(|| self.read_flag("bench"))
            .unwrap_or(false)
    }

    fn set_bench(&mut self, on: bool) -> Result<(), String> {
        if self.dry_run {
            self.dry_bench = Some(on);
        }
        self.write_flag("bench", on)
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
        RunDir::new(dir, dry_run)
    }

    #[test]
    fn each_known_tuned_profile_has_its_mode() {
        for (profile, mode) in [
            ("Ultra-Saver", Some(Mode::Saver)),
            ("powersave", Some(Mode::Saver)),
            ("Balanced", Some(Mode::Balanced)),
            ("balanced", Some(Mode::Balanced)),
            ("balanced-battery", Some(Mode::Balanced)),
            ("Gaming-mode", Some(Mode::Gaming)),
            ("throughput-performance", Some(Mode::Gaming)),
            ("Kernel-comp", Some(Mode::Compile)),
            ("latency-performance", None),
            ("", None),
        ] {
            assert_eq!(Mode::for_tuned_profile(profile), mode, "{profile}");
        }
    }

    #[test]
    fn nothing_saved_means_no_bench_and_not_forced() {
        let s = store("empty", false);
        assert!(!s.bench());
        assert!(!s.gfx_forced());
        assert_eq!(s.applied_on_ac(), None);
    }

    #[test]
    fn saves_and_reads_back() {
        let mut s = store("save", false);
        s.set_bench(true).unwrap();
        s.set_gfx_forced(true).unwrap();
        s.set_applied_on_ac(false).unwrap();
        assert_eq!(s.applied_on_ac(), Some(false));
        assert!(s.bench() && s.gfx_forced());
        s.set_gfx_forced(false).unwrap();
        assert!(!s.gfx_forced());
        fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn dry_run_writes_nothing_but_remembers_bench() {
        let mut s = store("dry", true);
        s.set_bench(true).unwrap();
        assert!(s.bench());
        assert!(!s.dir.exists());
    }
}
