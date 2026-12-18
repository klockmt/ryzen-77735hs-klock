//! Reads the INI-style config (`/etc/ryzen-klock.conf`): `[section]` headers and
//! `key = integer` lines. Every key is required and unknown keys are errors, so a typo
//! never silently falls back to a default.

/// Power limits for one profile, in the units ryzenadj takes (mW and °C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerProfile {
    pub stapm_mw: u32,
    pub fast_mw: u32,
    pub slow_mw: u32,
    pub apu_slow_mw: u32,
    pub tctl_c: u32,
    pub skin_c: u32,
}

/// Bounds for the adaptive iGPU clock.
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
    pub ac: PowerProfile,
    pub battery: PowerProfile,
    pub game: PowerProfile,
    pub igpu: IgpuLimits,
}

/// 2800 MHz hung the GPU and its SMU on a 7735HS (PITFALLS.md); 2400 was the highest
/// clock that passed. This cap leaves a little room above that and no more.
pub const HARD_MAX_MHZ: u32 = 2600;
/// Above this the 7735HS cooling cannot follow anyway (it throttled to ~37 W at 100 °C).
pub const HARD_MAX_POWER_MW: u32 = 60_000;
/// Tjmax of the 7735HS.
pub const HARD_MAX_TEMP_C: u32 = 100;

const PROFILE_KEYS: [&str; 6] = ["stapm", "fast", "slow", "apu_slow", "tctl", "skin"];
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
        ac: profile(&entries, "ac")?,
        battery: profile(&entries, "battery")?,
        game: profile(&entries, "game")?,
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
        "ac" | "battery" | "game" => &PROFILE_KEYS,
        "igpu" => &IGPU_KEYS,
        other => {
            return Err(format!(
                "line {line_no}: unknown section [{other}]; expected ac, battery, game or igpu"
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
        ("ac", &cfg.ac),
        ("battery", &cfg.battery),
        ("game", &cfg.game),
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
    for (key, c) in [("tctl", p.tctl_c), ("skin", p.skin_c)] {
        if !(50..=HARD_MAX_TEMP_C).contains(&c) {
            return Err(format!(
                "[{name}] {key} = {c}: expected 50..={HARD_MAX_TEMP_C} °C"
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
    if !(l.min_mhz..=l.max_mhz).contains(&l.park_mhz) {
        return Err(format!(
            "[igpu] park_mhz = {}: expected min_mhz..=max_mhz",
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
        assert_eq!(cfg.ac.fast_mw, 33_000);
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
        let err = parse(&SHIPPED.replace("max_mhz = 2400", "max_mhz = 2800")).unwrap_err();
        assert!(err.contains("max_mhz = 2800"), "{err}");
    }

    #[test]
    fn power_above_hard_cap_is_rejected() {
        let err = parse(&SHIPPED.replacen("stapm = 33000", "stapm = 90000", 1)).unwrap_err();
        assert!(err.contains("[ac] stapm = 90000"), "{err}");
    }

    #[test]
    fn non_number_value_shows_the_value() {
        let err = parse(&SHIPPED.replace("interval_ms = 1000", "interval_ms = 1s")).unwrap_err();
        assert!(err.contains("\"1s\" is not a whole number"), "{err}");
    }

    #[test]
    fn comments_and_blank_lines_are_ignored() {
        let text = format!("# header\n\n{SHIPPED}\n# trailing");
        assert!(parse(&text).is_ok());
    }
}
