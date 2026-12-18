//! ryzen-klock: power limits, game mode and an adaptive iGPU clock on top of ryzenadj.

mod commands;
mod config;
mod governor;
mod log;
mod sensors;
mod tuner;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use commands::{RealSleeper, Systemctl};
use config::Config;
use sensors::{SysfsCharger, SysfsGpu};
use tuner::Ryzenadj;

const DEFAULT_CONFIG: &str = "/etc/ryzen-klock.conf";
const RYZENADJ: &str = "/usr/bin/ryzenadj";
const CHARGER_ONLINE: &str = "/sys/class/power_supply/ADP0/online";
const DRM_ROOT: &str = "/sys/class/drm";

const USAGE: &str = "usage: ryzen-klock [--config PATH] <apply | igpu | park | game on | game off>
  apply      power limits for the charger state (game limits while game mode runs)
  igpu       adaptive iGPU clock loop (run by ryzen-klock-igpu.service)
  park       set the iGPU clock to park_mhz (the service runs it on stop)
  game on    game limits + start the adaptive iGPU service
  game off   stop the iGPU service + normal limits
DRY_RUN=1 prints the ryzenadj and systemctl calls instead of running them.";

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
    let mut tuner = Ryzenadj {
        binary: PathBuf::from(RYZENADJ),
        dry_run,
    };
    let mut services = Systemctl { dry_run };
    let charger = SysfsCharger {
        online: PathBuf::from(CHARGER_ONLINE),
    };
    match words {
        ["apply"] => commands::apply(cfg, &charger, &services, &mut tuner),
        ["park"] => commands::park(&cfg.igpu, &mut tuner),
        ["game", "on"] => commands::game_on(cfg, &mut services, &mut tuner),
        ["game", "off"] => commands::game_off(cfg, &charger, &mut services, &mut tuner),
        ["igpu"] => {
            let mut gpu = SysfsGpu::find(Path::new(DRM_ROOT))?;
            commands::run_igpu(&cfg.igpu, &mut gpu, &mut tuner, &mut RealSleeper, None)
        }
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
