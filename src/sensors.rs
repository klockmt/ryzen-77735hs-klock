//! Reads the GPU temperature and the charger state from sysfs, and the active tuned profile.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::mode::Mode;

pub trait GpuSensors {
    fn temp_c(&mut self) -> Result<u32, String>;
}

/// Charger state: `Some(true)` plugged in, `Some(false)` on battery, `None` no charger (desktop).
pub trait PowerSource {
    fn on_ac(&self) -> Result<Option<bool>, String>;
}

/// The profile tuned last saved, or why it cannot be read. `written` tells two switches to the same
/// profile apart: the firmware rewrites the limits on each one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunedProfile {
    pub name: Result<String, String>,
    pub written: Option<SystemTime>,
}

impl TunedProfile {
    pub fn mode(&self) -> Option<Mode> {
        Mode::for_tuned_profile(self.name.as_ref().ok()?)
    }

    /// The name, or the read error, for logs and `status`.
    pub fn label(&self) -> String {
        self.name.clone().unwrap_or_else(|e| e)
    }
}

pub trait TunedState {
    fn active(&self) -> TunedProfile;
    fn has_profile(&self, name: &str) -> bool;
}

/// `/etc/tuned/active_profile`, which tuned rewrites on every switch, whoever asked for it.
pub struct TunedFile {
    pub path: PathBuf,
    /// Where tuned looks for profiles, one directory each.
    pub profile_dirs: Vec<PathBuf>,
}

impl TunedState for TunedFile {
    fn active(&self) -> TunedProfile {
        TunedProfile {
            written: fs::metadata(&self.path).and_then(|m| m.modified()).ok(),
            name: fs::read_to_string(&self.path)
                .map(|text| text.trim().to_string())
                .map_err(|e| format!("cannot read {}: {e}", self.path.display())),
        }
    }

    fn has_profile(&self, name: &str) -> bool {
        self.profile_dirs
            .iter()
            .any(|dir| dir.join(name).join("tuned.conf").exists())
    }
}

/// amdgpu's hwmon `temp1_input` (edge, millidegrees).
pub struct SysfsGpu {
    device: PathBuf,
    temp: PathBuf,
}

impl SysfsGpu {
    /// Finds the first DRM card that exposes `gpu_busy_percent` and an hwmon temperature.
    pub fn find(drm_root: &Path) -> Result<Self, String> {
        let mut cards: Vec<PathBuf> = read_dir(drm_root)?
            .into_iter()
            .filter(|p| is_card(p))
            .collect();
        cards.sort();
        cards
            .iter()
            .find_map(|card| Self::from_card(card))
            .ok_or_else(|| {
                format!(
                    "no card under {} has gpu_busy_percent and hwmon temp1_input",
                    drm_root.display()
                )
            })
    }

    /// The card's sysfs `device` directory, where the clock controls live.
    pub fn device(&self) -> &Path {
        &self.device
    }

    fn from_card(card: &Path) -> Option<Self> {
        let device = card.join("device");
        let busy = device.join("gpu_busy_percent");
        let temp = read_dir(&device.join("hwmon"))
            .ok()?
            .into_iter()
            .map(|h| h.join("temp1_input"))
            .find(|t| t.exists())?;
        busy.exists().then_some(Self { device, temp })
    }
}

impl GpuSensors for SysfsGpu {
    fn temp_c(&mut self) -> Result<u32, String> {
        Ok(read_u32(&self.temp)? / 1000)
    }
}

pub struct SysfsCharger {
    pub online: PathBuf,
}

impl PowerSource for SysfsCharger {
    fn on_ac(&self) -> Result<Option<bool>, String> {
        if !self.online.exists() {
            return Ok(None);
        }
        Ok(Some(read_u32(&self.online)? == 1))
    }
}

fn is_card(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.starts_with("card") && !name.contains('-')
}

fn read_dir(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
    Ok(entries.filter_map(|e| e.ok().map(|e| e.path())).collect())
}

fn read_u32(path: &Path) -> Result<u32, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    text.trim().parse().map_err(|_| {
        format!(
            "{}: {:?} is not a whole number",
            path.display(),
            text.trim()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A throwaway sysfs tree under the system temp dir, removed on drop.
    struct FakeSysfs {
        root: PathBuf,
    }

    impl FakeSysfs {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("ryzen-klock-test-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn write(&self, rel: &str, text: &str) {
            let path = self.root.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for FakeSysfs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn finds_the_amdgpu_card_and_reads_it() {
        let fs = FakeSysfs::new("gpu");
        fs.write("card1-eDP-1/status", "connected");
        fs.write("card1/device/gpu_busy_percent", "73\n");
        fs.write("card1/device/hwmon/hwmon4/temp1_input", "61000\n");
        let mut gpu = SysfsGpu::find(&fs.root).unwrap();
        assert_eq!(gpu.device(), fs.root.join("card1/device"));
        assert_eq!(gpu.temp_c().unwrap(), 61);
    }

    #[test]
    fn no_gpu_is_an_error_naming_the_root() {
        let fs = FakeSysfs::new("nogpu");
        fs.write("card0/device/vendor", "0x8086");
        let err = SysfsGpu::find(&fs.root).err().unwrap();
        assert!(err.contains("has gpu_busy_percent"), "{err}");
    }

    #[test]
    fn reads_the_profile_tuned_saved() {
        let fs = FakeSysfs::new("tuned");
        let tuned = TunedFile {
            path: fs.root.join("active_profile"),
            profile_dirs: vec![fs.root.join("usr"), fs.root.join("etc")],
        };
        assert_eq!(tuned.active().mode(), None);
        assert!(tuned.active().label().contains("cannot read"));
        fs.write("active_profile", "Gaming-mode\n");
        let active = tuned.active();
        assert_eq!(active.label(), "Gaming-mode");
        assert_eq!(active.mode(), Some(Mode::Gaming));
        assert!(active.written.is_some());
        fs.write("etc/Gaming-mode/tuned.conf", "[main]\n");
        assert!(tuned.has_profile("Gaming-mode"));
        assert!(!tuned.has_profile("Kernel-comp"));
    }

    #[test]
    fn charger_states() {
        let fs = FakeSysfs::new("adp");
        let charger = SysfsCharger {
            online: fs.root.join("ADP0/online"),
        };
        assert_eq!(charger.on_ac().unwrap(), None);
        fs.write("ADP0/online", "1\n");
        assert_eq!(charger.on_ac().unwrap(), Some(true));
        fs.write("ADP0/online", "0\n");
        assert_eq!(charger.on_ac().unwrap(), Some(false));
    }
}
