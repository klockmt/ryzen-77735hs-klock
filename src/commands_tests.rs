use std::collections::VecDeque;

use super::*;
use crate::config;
use crate::governor::GpuSample;

const SHIPPED: &str = include_str!("../ryzen-klock.conf");

fn cfg() -> Config {
    config::parse(SHIPPED).unwrap()
}

/// Records what would reach the SMU.
#[derive(Default)]
struct FakeTuner {
    limits: Vec<PowerProfile>,
    clocks: Vec<u32>,
}

impl Tuner for FakeTuner {
    fn set_limits(&mut self, profile: &PowerProfile) -> Result<(), String> {
        self.limits.push(*profile);
        Ok(())
    }

    fn set_gfx_clock(&mut self, mhz: u32) -> Result<(), String> {
        self.clocks.push(mhz);
        Ok(())
    }
}

struct FakeCharger(Option<bool>);

impl PowerSource for FakeCharger {
    fn on_ac(&self) -> Result<Option<bool>, String> {
        Ok(self.0)
    }
}

#[derive(Default)]
struct FakeServices {
    active: bool,
    calls: Vec<String>,
}

impl Services for FakeServices {
    fn start(&mut self, unit: &str) -> Result<(), String> {
        self.active = true;
        self.calls.push(format!("start {unit}"));
        Ok(())
    }

    fn stop(&mut self, unit: &str) -> Result<(), String> {
        self.active = false;
        self.calls.push(format!("stop {unit}"));
        Ok(())
    }

    fn is_active(&self, _unit: &str) -> bool {
        self.active
    }
}

struct FakeGpu(VecDeque<GpuSample>);

impl GpuSensors for FakeGpu {
    fn sample(&mut self) -> Result<GpuSample, String> {
        self.0
            .pop_front()
            .ok_or_else(|| "no more samples".to_string())
    }
}

#[derive(Default)]
struct FakeSleeper(Vec<u32>);

impl Sleeper for FakeSleeper {
    fn sleep_ms(&mut self, ms: u32) {
        self.0.push(ms);
    }
}

#[test]
fn apply_picks_ac_battery_or_nothing() {
    let c = cfg();
    for (state, expected) in [
        (Some(true), vec![c.ac]),
        (Some(false), vec![c.battery]),
        (None, vec![]),
    ] {
        let mut tuner = FakeTuner::default();
        apply(
            &c,
            &FakeCharger(state),
            &FakeServices::default(),
            &mut tuner,
        )
        .unwrap();
        assert_eq!(tuner.limits, expected, "charger {state:?}");
    }
}

#[test]
fn apply_keeps_game_limits_while_game_mode_runs() {
    let c = cfg();
    let services = FakeServices {
        active: true,
        ..Default::default()
    };
    let mut tuner = FakeTuner::default();
    apply(&c, &FakeCharger(Some(true)), &services, &mut tuner).unwrap();
    assert_eq!(tuner.limits, vec![c.game]);
}

#[test]
fn game_mode_on_battery_still_uses_battery_limits() {
    let c = cfg();
    let services = FakeServices {
        active: true,
        ..Default::default()
    };
    let mut tuner = FakeTuner::default();
    apply(&c, &FakeCharger(Some(false)), &services, &mut tuner).unwrap();
    assert_eq!(tuner.limits, vec![c.battery]);
}

#[test]
fn game_on_then_off_restores_ac_limits() {
    let c = cfg();
    let (mut services, mut tuner) = (FakeServices::default(), FakeTuner::default());
    game_on(&c, &mut services, &mut tuner).unwrap();
    game_off(&c, &FakeCharger(Some(true)), &mut services, &mut tuner).unwrap();
    assert_eq!(tuner.limits, vec![c.game, c.ac]);
    assert_eq!(
        services.calls,
        vec![format!("start {IGPU_UNIT}"), format!("stop {IGPU_UNIT}")]
    );
}

#[test]
fn park_sets_the_park_clock() {
    let mut tuner = FakeTuner::default();
    park(&cfg().igpu, &mut tuner).unwrap();
    assert_eq!(tuner.clocks, vec![400]);
}

#[test]
fn igpu_loop_starts_at_the_governor_clock_and_follows_load() {
    let limits = cfg().igpu;
    let busy = GpuSample {
        busy_pct: 100,
        temp_c: 60,
    };
    let mut gpu = FakeGpu(VecDeque::from(vec![busy, busy]));
    let (mut tuner, mut sleeper) = (FakeTuner::default(), FakeSleeper::default());
    run_igpu(&limits, &mut gpu, &mut tuner, &mut sleeper, Some(2)).unwrap();
    assert_eq!(tuner.clocks, vec![1500, 1525, 1550]);
    assert_eq!(sleeper.0, vec![1000, 1000]);
}

#[test]
fn igpu_loop_stops_on_a_sensor_error() {
    let mut gpu = FakeGpu(VecDeque::new());
    let mut tuner = FakeTuner::default();
    let err = run_igpu(
        &cfg().igpu,
        &mut gpu,
        &mut tuner,
        &mut FakeSleeper::default(),
        None,
    )
    .unwrap_err();
    assert_eq!(err, "no more samples");
}
