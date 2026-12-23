//! Reads the INI-style config (`/etc/ryzen-klock.conf`): `[section]` headers and
//! `key = integer` lines. Every key is required and unknown keys are errors, so a typo
//! never silently falls back to a default.

/// Limits for one situation, in the units ryzenadj takes (mW, seconds and °C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerProfile {
    pub stapm_mw: u32,
    pub fast_mw: u32,
    pub slow_mw: u32,
    pub apu_slow_mw: u32,
    /// How long the draw may stay at `fast` before it falls to `slow`.
    pub slow_time_s: u32,
    pub tctl_c: u32,
    pub skin_c: u32,
}

/// Bounds for the forced iGPU clock of bench mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IgpuLimits {
    pub min_mhz: u32,
    pub max_mhz: u32,
    pub park_mhz: u32,
    pub max_temp_c: u32,
    pub interval_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub saver: PowerProfile,
    pub balanced: PowerProfile,
    pub battery: PowerProfile,
    pub gaming: PowerProfile,
    pub compile: PowerProfile,
    pub bench: PowerProfile,
    pub igpu: IgpuLimits,
}

/// 2500 MHz drew 68 W past a 54 W limit and took the iGPU to 119 °C; 2800 hung it (PITFALLS.md).
pub const HARD_MAX_MHZ: u32 = 2400;
/// Above this the 7735HS cooling cannot follow anyway (it settles near 37 W at 90 °C).
pub const HARD_MAX_POWER_MW: u32 = 60_000;
/// The firmware's own tctl limit on the 7735HS.
pub const HARD_MAX_TEMP_C: u32 = 100;

const PROFILE_SECTIONS: [&str; 6] = ["saver", "balanced", "battery", "gaming", "compile", "bench"];
const PROFILE_KEYS: [&str; 7] = [
    "stapm",
    "fast",
    "slow",
    "apu_slow",
    "slow_time",
    "tctl",
    "skin",
];
const IGPU_KEYS: [&str; 5] = ["min_mhz", "max_mhz", "park_mhz", "max_temp", "interval_ms"];

struct Entry {
    section: String,
    key: String,
    value: u32,
}

/// Parses and validates the whole config.
///
/// ```ignore
/// let cfg = config::parse(&std::fs::read_to_string("/etc/ryzen-klock.conf")?)?;
/// ```
pub fn parse(text: &str) -> Result<Config, String> {
    let entries = parse_entries(text)?;
    let cfg = Config {
        saver: profile(&entries, "saver")?,
        balanced: profile(&entries, "balanced")?,
        battery: profile(&entries, "battery")?,
        gaming: profile(&entries, "gaming")?,
        compile: profile(&entries, "compile")?,
        bench: profile(&entries, "bench")?,
        igpu: igpu(&entries)?,
    };
    validate(&cfg)?;
    Ok(cfg)
}

fn parse_entries(text: &str) -> Result<Vec<Entry>, String> {
    let mut section = String::new();
    let mut entries = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        if let Some(entry) = parse_line(idx + 1, raw, &mut section)? {
            entries.push(entry);
        }
    }
    Ok(entries)
}

fn parse_line(line_no: usize, raw: &str, section: &mut String) -> Result<Option<Entry>, String> {
    let line = raw.split('#').next().unwrap_or("").trim();
    if line.is_empty() {
        return Ok(None);
    }
    if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
        *section = name.trim().to_string();
        return Ok(None);
    }
    let (key, value) = line
        .split_once('=')
        .ok_or_else(|| format!("line {line_no}: {raw:?} is not `key = value` or `[section]`"))?;
    let key = key.trim();
    check_known(line_no, section, key)?;
    let value = value.trim().parse::<u32>().map_err(|_| {
        format!(
            "line {line_no}: {key} = {:?} is not a whole number",
            value.trim()
        )
    })?;
    Ok(Some(Entry {
        section: section.clone(),
        key: key.to_string(),
        value,
    }))
}

fn check_known(line_no: usize, section: &str, key: &str) -> Result<(), String> {
    let known: &[&str] = match section {
        name if PROFILE_SECTIONS.contains(&name) => &PROFILE_KEYS,
        "igpu" => &IGPU_KEYS,
        other => {
            return Err(format!(
                "line {line_no}: unknown section [{other}]; expected igpu or one of {PROFILE_SECTIONS:?}"
            ));
        }
    };
    if known.contains(&key) {
        return Ok(());
    }
    Err(format!(
        "line {line_no}: unknown key {key:?} in [{section}]; expected one of {known:?}"
    ))
}

fn get(entries: &[Entry], section: &str, key: &str) -> Result<u32, String> {
    entries
        .iter()
        .rev()
        .find(|e| e.section == section && e.key == key)
        .map(|e| e.value)
        .ok_or_else(|| format!("missing {key} in [{section}]"))
}

fn profile(entries: &[Entry], section: &str) -> Result<PowerProfile, String> {
    Ok(PowerProfile {
        stapm_mw: get(entries, section, "stapm")?,
        fast_mw: get(entries, section, "fast")?,
        slow_mw: get(entries, section, "slow")?,
        apu_slow_mw: get(entries, section, "apu_slow")?,
        slow_time_s: get(entries, section, "slow_time")?,
        tctl_c: get(entries, section, "tctl")?,
        skin_c: get(entries, section, "skin")?,
    })
}

fn igpu(entries: &[Entry]) -> Result<IgpuLimits, String> {
    Ok(IgpuLimits {
        min_mhz: get(entries, "igpu", "min_mhz")?,
        max_mhz: get(entries, "igpu", "max_mhz")?,
        park_mhz: get(entries, "igpu", "park_mhz")?,
        max_temp_c: get(entries, "igpu", "max_temp")?,
        interval_ms: get(entries, "igpu", "interval_ms")?,
    })
}

fn validate(cfg: &Config) -> Result<(), String> {
    for (name, p) in [
        ("saver", &cfg.saver),
        ("balanced", &cfg.balanced),
        ("battery", &cfg.battery),
        ("gaming", &cfg.gaming),
        ("compile", &cfg.compile),
        ("bench", &cfg.bench),
    ] {
        validate_profile(name, p)?;
    }
    validate_igpu(&cfg.igpu)
}

fn validate_profile(name: &str, p: &PowerProfile) -> Result<(), String> {
    for (key, mw) in [
        ("stapm", p.stapm_mw),
        ("fast", p.fast_mw),
        ("slow", p.slow_mw),
        ("apu_slow", p.apu_slow_mw),
    ] {
        if !(1_000..=HARD_MAX_POWER_MW).contains(&mw) {
            return Err(format!(
                "[{name}] {key} = {mw}: expected 1000..={HARD_MAX_POWER_MW} mW"
            ));
        }
    }
    if !(1..=60).contains(&p.slow_time_s) {
        return Err(format!(
            "[{name}] slow_time = {}: expected 1..=60 seconds",
            p.slow_time_s
        ));
    }
    // The firmware's own skin limits are 44 and 46 °C.
    for (key, c) in [("tctl", p.tctl_c), ("skin", p.skin_c)] {
        if !(40..=HARD_MAX_TEMP_C).contains(&c) {
            return Err(format!(
                "[{name}] {key} = {c}: expected 40..={HARD_MAX_TEMP_C} °C"
            ));
        }
    }
    Ok(())
}

fn validate_igpu(l: &IgpuLimits) -> Result<(), String> {
    if l.max_mhz > HARD_MAX_MHZ {
        return Err(format!(
            "[igpu] max_mhz = {}: expected at most {HARD_MAX_MHZ}",
            l.max_mhz
        ));
    }
    if !(200..l.max_mhz).contains(&l.min_mhz) {
        return Err(format!(
            "[igpu] min_mhz = {}: expected 200..max_mhz ({})",
            l.min_mhz, l.max_mhz
        ));
    }
    if !(200..=l.max_mhz).contains(&l.park_mhz) {
        return Err(format!(
            "[igpu] park_mhz = {}: expected 200..=max_mhz",
            l.park_mhz
        ));
    }
    if !(50..=HARD_MAX_TEMP_C).contains(&l.max_temp_c) {
        return Err(format!(
            "[igpu] max_temp = {}: expected 50..={HARD_MAX_TEMP_C}",
            l.max_temp_c
        ));
    }
    if !(200..=10_000).contains(&l.interval_ms) {
        return Err(format!(
            "[igpu] interval_ms = {}: expected 200..=10000",
            l.interval_ms
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIPPED: &str = include_str!("../ryzen-klock.conf");

    #[test]
    fn shipped_config_parses() {
        let cfg = parse(SHIPPED).expect("shipped config is valid");
        assert_eq!((cfg.saver.slow_mw, cfg.saver.skin_c), (17_000, 44));
        assert_eq!((cfg.battery.fast_mw, cfg.battery.slow_mw), (15_000, 12_000));
        assert_eq!(cfg.balanced.fast_mw, 33_000);
        assert_eq!(cfg.gaming.slow_time_s, 1);
        assert_eq!(cfg.compile.slow_mw, 54_000);
        assert_eq!(cfg.igpu.max_mhz, 2_400);
    }

    #[test]
    fn unknown_key_names_the_line_and_key() {
        let err = parse(&SHIPPED.replace("tctl", "tclt")).unwrap_err();
        assert!(err.contains("unknown key \"tclt\""), "{err}");
    }

    #[test]
    fn missing_key_is_an_error() {
        let text: String = SHIPPED
            .lines()
            .filter(|l| !l.starts_with("park_mhz"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(parse(&text).unwrap_err(), "missing park_mhz in [igpu]");
    }

    #[test]
    fn clock_above_hard_cap_is_rejected() {
        let err = parse(&SHIPPED.replace("max_mhz = 2400", "max_mhz = 2500")).unwrap_err();
        assert!(err.contains("max_mhz = 2500"), "{err}");
    }

    #[test]
    fn power_above_hard_cap_is_rejected() {
        let err = parse(&SHIPPED.replacen("stapm = 33000", "stapm = 90000", 1)).unwrap_err();
        assert!(err.contains("[balanced] stapm = 90000"), "{err}");
    }

    #[test]
    fn non_number_value_shows_the_value() {
        let err = parse(&SHIPPED.replace("interval_ms = 250", "interval_ms = 1s")).unwrap_err();
        assert!(err.contains("\"1s\" is not a whole number"), "{err}");
    }

    #[test]
    fn the_boost_key_of_older_configs_is_rejected() {
        let err = parse("[balanced]\nboost = 1\n").unwrap_err();
        assert!(err.contains("unknown key \"boost\""), "{err}");
    }

    #[test]
    fn zero_slow_time_is_rejected() {
        let err = parse(&SHIPPED.replacen("slow_time = 1", "slow_time = 0", 1)).unwrap_err();
        assert!(err.contains("slow_time = 0"), "{err}");
    }

    #[test]
    fn a_config_from_the_game_mode_version_names_the_old_section() {
        let err = parse("[ac]\nstapm = 33000\n").unwrap_err();
        assert!(err.contains("unknown section [ac]"), "{err}");
    }

    #[test]
    fn comments_and_blank_lines_are_ignored() {
        let text = format!("# header\n\n{SHIPPED}\n# trailing");
        assert!(parse(&text).is_ok());
    }
}
