//! ryzen-klock: power limits for the Ryzen 7 7735HS that follow the active tuned profile.

mod commands;
mod config;
mod governor;
mod log;
mod mode;
mod platform;
mod sensors;
mod tuner;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use commands::{Machine, RealSleeper, Systemctl};
use config::Config;
use mode::RunDir;
use platform::Linux;
use sensors::{SysfsCharger, SysfsGpu, TunedFile};
use tuner::Ryzenadj;

const DEFAULT_CONFIG: &str = "/etc/ryzen-klock.conf";
const RYZENADJ: &str = "/usr/bin/ryzenadj";
const CHARGER_ONLINE: &str = "/sys/class/power_supply/ADP0/online";
const DRM_ROOT: &str = "/sys/class/drm";
const TUNED_PROFILE: &str = "/etc/tuned/active_profile";
const TUNED_PROFILE_DIRS: [&str; 2] = ["/usr/lib/tuned/profiles", "/etc/tuned/profiles"];
const MEM_SLEEP: &str = "/sys/power/mem_sleep";
const RUN_DIR: &str = "/run/ryzen-klock";

const USAGE: &str = "usage: ryzen-klock [--config PATH] <command>
  bench          everything at maximum, for tests only; needs the charger
  bench off      suspend for a few seconds to release the iGPU clock, then follow tuned again
  status         show the tuned profile, the mode, the charger and bench
Run by the system:
  apply          apply the limits for the active tuned profile (profile switch, boot, resume)
  charger-event  apply the limits on plug/unplug, or just rewrite them
  watch          loop of the bench mode (run by ryzen-klock-watch.service)
  park           lower a forced iGPU clock (the service runs it on stop)
DRY_RUN=1 prints what would change instead of changing it.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        // Plain text: people read this in a terminal; journald keeps it as-is for the units.
        Err(e) => {
            eprintln!("ryzen-klock: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (config_path, rest) = split_config_flag(args)?;
    let words: Vec<&str> = rest.iter().map(String::as_str).collect();
    if matches!(words.as_slice(), [] | ["-h" | "--help"]) {
        println!("{USAGE}");
        return Ok(());
    }
    let cfg = load_config(&config_path)?;
    dispatch(&cfg, &words)
}

fn dispatch(cfg: &Config, words: &[&str]) -> Result<(), String> {
    let dry_run = std::env::var("DRY_RUN").is_ok_and(|v| v == "1");
    let mut gpu = SysfsGpu::find(Path::new(DRM_ROOT))?;
    let mut machine = Machine {
        charger: &SysfsCharger {
            online: PathBuf::from(CHARGER_ONLINE),
        },
        tuned: &TunedFile {
            path: PathBuf::from(TUNED_PROFILE),
            profile_dirs: TUNED_PROFILE_DIRS.map(PathBuf::from).to_vec(),
        },
        services: &mut Systemctl { dry_run },
        platform: &mut Linux {
            gpu_device: gpu.device().to_path_buf(),
            mem_sleep: PathBuf::from(MEM_SLEEP),
            dry_run,
        },
        store: &mut RunDir::new(PathBuf::from(RUN_DIR), dry_run),
        tuner: &mut Ryzenadj {
            binary: PathBuf::from(RYZENADJ),
            dry_run,
            lock: Path::new(RUN_DIR).join("ryzenadj.lock"),
        },
        sleeper: &mut RealSleeper { dry_run },
    };
    match words {
        ["apply"] => commands::apply(cfg, &mut machine),
        ["charger-event"] => commands::charger_event(cfg, &mut machine),
        ["watch"] => commands::watch(&cfg.igpu, &mut machine, &mut gpu, None),
        ["park"] => commands::park(&cfg.igpu, &*machine.store, machine.tuner),
        ["status"] => {
            println!("{}", commands::status(&machine)?);
            Ok(())
        }
        ["bench"] => commands::bench_on(cfg, &mut machine),
        ["bench", "off"] => commands::bench_off(cfg, &mut machine),
        other => Err(format!("unknown command {other:?}\n{USAGE}")),
    }
}

fn split_config_flag(args: &[String]) -> Result<(PathBuf, Vec<String>), String> {
    match args {
        [flag, path, rest @ ..] if flag == "--config" => Ok((PathBuf::from(path), rest.to_vec())),
        [flag] if flag == "--config" => Err("--config needs a path".to_string()),
        rest => Ok((PathBuf::from(DEFAULT_CONFIG), rest.to_vec())),
    }
}

fn load_config(path: &Path) -> Result<Config, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    config::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}
