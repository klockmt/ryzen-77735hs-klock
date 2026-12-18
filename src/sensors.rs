//! Reads GPU load/temperature and the charger state from sysfs.

use std::fs;
use std::path::{Path, PathBuf};

use crate::governor::GpuSample;

pub trait GpuSensors {
    fn sample(&mut self) -> Result<GpuSample, String>;
}

/// Charger state: `Some(true)` plugged in, `Some(false)` on battery, `None` no charger (desktop).
pub trait PowerSource {
    fn on_ac(&self) -> Result<Option<bool>, String>;
}

/// amdgpu's `gpu_busy_percent` and the hwmon `temp1_input` (edge, millidegrees).
pub struct SysfsGpu {
    busy: PathBuf,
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

    fn from_card(card: &Path) -> Option<Self> {
        let device = card.join("device");
        let busy = device.join("gpu_busy_percent");
        let temp = read_dir(&device.join("hwmon"))
            .ok()?
            .into_iter()
            .map(|h| h.join("temp1_input"))
            .find(|t| t.exists())?;
        busy.exists().then_some(Self { busy, temp })
    }
}

impl GpuSensors for SysfsGpu {
    fn sample(&mut self) -> Result<GpuSample, String> {
        Ok(GpuSample {
            busy_pct: read_u32(&self.busy)?,
            temp_c: read_u32(&self.temp)? / 1000,
        })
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
        assert_eq!(
            gpu.sample().unwrap(),
            GpuSample {
                busy_pct: 73,
                temp_c: 61
            }
        );
    }

    #[test]
    fn no_gpu_is_an_error_naming_the_root() {
        let fs = FakeSysfs::new("nogpu");
        fs.write("card0/device/vendor", "0x8086");
        let err = SysfsGpu::find(&fs.root).err().unwrap();
        assert!(err.contains("has gpu_busy_percent"), "{err}");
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
