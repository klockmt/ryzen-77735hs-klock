use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use super::*;
use crate::config;

const SHIPPED: &str = include_str!("../ryzen-klock.conf");

fn cfg() -> Config {
    config::parse(SHIPPED).unwrap()
}

/// One ordered list of everything the fakes were asked to do.
type Calls = Rc<RefCell<Vec<String>>>;

struct FakeTuner(Calls);

impl Tuner for FakeTuner {
    fn set_limits(&mut self, p: &PowerProfile) -> Result<(), String> {
        let line = format!("limits fast={} slow={}", p.fast_mw, p.slow_mw);
        self.0.borrow_mut().push(line);
        Ok(())
    }

    fn reset_slow_time(&mut self) -> Result<(), String> {
        self.0.borrow_mut().push("reset slow time".into());
        Ok(())
    }

    fn set_gfx_clock(&mut self, mhz: u32) -> Result<(), String> {
        self.0.borrow_mut().push(format!("gfx {mhz}"));
        Ok(())
    }
}

struct FakePlatform {
    calls: Calls,
    suspend_fails: bool,
}

impl Platform for FakePlatform {
    fn set_tuned(&mut self, profile: &str) -> Result<(), String> {
        self.calls.borrow_mut().push(format!("tuned {profile}"));
        Ok(())
    }

    fn set_boost(&mut self, on: bool) -> Result<(), String> {
        self.calls.borrow_mut().push(format!("boost {on}"));
        Ok(())
    }

    fn pin_memory(&mut self, pinned: bool) -> Result<(), String> {
        self.calls.borrow_mut().push(format!("pin {pinned}"));
        Ok(())
    }

    fn suspend_briefly(&mut self) -> Result<(), String> {
        if self.suspend_fails {
            return Err("no S3".into());
        }
        self.calls.borrow_mut().push("suspend".into());
        Ok(())
    }
}

struct FakeServices(Calls);

impl Services for FakeServices {
    fn start(&mut self, _unit: &str) -> Result<(), String> {
        self.0.borrow_mut().push("start watch".into());
        Ok(())
    }

    fn stop(&mut self, _unit: &str) -> Result<(), String> {
        self.0.borrow_mut().push("stop watch".into());
        Ok(())
    }
}

struct FakeStore {
    mode: Mode,
    forced: bool,
    on_ac: Option<bool>,
}

impl Store for FakeStore {
    fn mode(&self) -> Result<Mode, String> {
        Ok(self.mode)
    }

    fn set_mode(&mut self, mode: Mode) -> Result<(), String> {
        self.mode = mode;
        Ok(())
    }

    fn gfx_forced(&self) -> bool {
        self.forced
    }

    fn set_gfx_forced(&mut self, forced: bool) -> Result<(), String> {
        self.forced = forced;
        Ok(())
    }

    fn applied_on_ac(&self) -> Option<bool> {
        self.on_ac
    }

    fn set_applied_on_ac(&mut self, on_ac: bool) -> Result<(), String> {
        self.on_ac = Some(on_ac);
        Ok(())
    }
}

/// Answers `later` once `reads_left` runs out, like a charger moved while the command runs.
struct FakeCharger {
    now: Option<bool>,
    later: Option<bool>,
    reads_left: Cell<u32>,
}

impl PowerSource for FakeCharger {
    fn on_ac(&self) -> Result<Option<bool>, String> {
        let left = self.reads_left.get();
        if left == 0 {
            return Ok(self.later);
        }
        self.reads_left.set(left - 1);
        Ok(self.now)
    }
}

struct FakeGpu(VecDeque<u32>);

impl GpuSensors for FakeGpu {
    fn temp_c(&mut self) -> Result<u32, String> {
        self.0
            .pop_front()
            .ok_or_else(|| "no more samples".to_string())
    }
}

struct FakeSleeper;

impl Sleeper for FakeSleeper {
    fn sleep_ms(&mut self, _ms: u32) {}
}

struct Rig {
    calls: Calls,
    charger: FakeCharger,
    services: FakeServices,
    platform: FakePlatform,
    store: FakeStore,
    tuner: FakeTuner,
    sleeper: FakeSleeper,
}

impl Rig {
    fn new(on_ac: Option<bool>, mode: Mode, forced: bool) -> Self {
        let calls = Calls::default();
        Self {
            charger: FakeCharger {
                now: on_ac,
                later: on_ac,
                reads_left: Cell::new(0),
            },
            services: FakeServices(calls.clone()),
            platform: FakePlatform {
                calls: calls.clone(),
                suspend_fails: false,
            },
            store: FakeStore {
                mode,
                forced,
                on_ac: None,
            },
            tuner: FakeTuner(calls.clone()),
            sleeper: FakeSleeper,
            calls,
        }
    }

    fn machine(&mut self) -> Machine<'_> {
        Machine {
            charger: &self.charger,
            services: &mut self.services,
            platform: &mut self.platform,
            store: &mut self.store,
            tuner: &mut self.tuner,
            sleeper: &mut self.sleeper,
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

fn limits(p: &PowerProfile) -> String {
    format!("limits fast={} slow={}", p.fast_mw, p.slow_mw)
}

fn temps(list: &[u32]) -> FakeGpu {
    FakeGpu(list.iter().copied().collect())
}

#[test]
fn low_uses_the_firmware_limits() {
    let mut rig = Rig::new(Some(true), Mode::Performance, false);
    switch(&cfg(), &mut rig.machine(), Mode::Low).unwrap();
    assert_eq!(
        rig.calls()[1..],
        [
            "stop watch",
            "tuned powersave",
            "pin false",
            "reset slow time"
        ]
    );
    assert_eq!(rig.store.mode, Mode::Low);
}

#[test]
fn balanced_sets_limits_after_the_platform_profile() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), Mode::Low, false);
    switch(&c, &mut rig.machine(), Mode::Balanced).unwrap();
    let expected = [
        "stop watch".to_string(),
        "tuned balanced".into(),
        "pin false".into(),
        "boost true".into(),
        limits(&c.balanced),
    ];
    assert_eq!(rig.calls()[1..], expected);
}

#[test]
fn performance_pins_the_memory_and_needs_no_watcher() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), Mode::Balanced, false);
    switch(&c, &mut rig.machine(), Mode::Performance).unwrap();
    let expected = [
        "stop watch".to_string(),
        "tuned throughput-performance".into(),
        "pin true".into(),
        "boost true".into(),
        limits(&c.performance),
    ];
    assert_eq!(rig.calls()[1..], expected);
}

#[test]
fn bench_starts_the_watcher_after_its_limits() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), Mode::Balanced, false);
    switch(&c, &mut rig.machine(), Mode::Bench).unwrap();
    let calls = rig.calls();
    assert_eq!(
        calls[calls.len() - 2..],
        [limits(&c.bench), "start watch".into()]
    );
}

#[test]
fn leaving_bench_suspends_before_applying_the_next_mode() {
    let mut rig = Rig::new(Some(true), Mode::Bench, true);
    switch(&cfg(), &mut rig.machine(), Mode::Balanced).unwrap();
    let calls = rig.calls();
    let suspend = calls.iter().position(|c| c == "suspend").unwrap();
    let tuned = calls.iter().position(|c| c == "tuned balanced").unwrap();
    assert!(suspend < tuned, "{calls:?}");
    assert!(!rig.store.forced);
}

#[test]
fn modes_that_never_forced_the_clock_do_not_suspend() {
    let mut rig = Rig::new(Some(true), Mode::Performance, false);
    switch(&cfg(), &mut rig.machine(), Mode::Balanced).unwrap();
    assert!(!rig.calls().contains(&"suspend".to_string()));
}

#[test]
fn a_failed_suspend_keeps_the_clock_marked_as_forced() {
    let mut rig = Rig::new(Some(true), Mode::Bench, true);
    rig.platform.suspend_fails = true;
    let err = switch(&cfg(), &mut rig.machine(), Mode::Balanced).unwrap_err();
    assert!(err.contains("still forced"), "{err}");
    assert!(rig.store.forced);
}

#[test]
fn unplugging_drops_to_battery_limits_and_keeps_the_mode() {
    let c = cfg();
    let mut rig = Rig::new(Some(false), Mode::Performance, false);
    apply(&c, &mut rig.machine()).unwrap();
    let expected = [
        "stop watch".to_string(),
        "tuned balanced-battery".into(),
        "pin false".into(),
        limits(&c.battery),
    ];
    assert_eq!(rig.calls(), expected);
    assert_eq!(rig.store.mode, Mode::Performance);
}

#[test]
fn a_charger_event_without_a_plug_change_only_rewrites_the_limits() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), Mode::Performance, false);
    rig.store.on_ac = Some(true);
    charger_event(&c, &mut rig.machine()).unwrap();
    assert_eq!(
        rig.calls(),
        ["boost true".to_string(), limits(&c.performance)]
    );
}

#[test]
fn plugging_back_in_restores_the_whole_mode() {
    let mut rig = Rig::new(Some(true), Mode::Bench, false);
    rig.store.on_ac = Some(false);
    charger_event(&cfg(), &mut rig.machine()).unwrap();
    assert_eq!(rig.calls().last().unwrap(), "start watch");
    assert_eq!(rig.store.on_ac, Some(true));
}

#[test]
fn a_replug_while_the_battery_limits_are_applied_is_not_lost() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), Mode::Balanced, false);
    rig.store.on_ac = Some(true);
    rig.charger.now = Some(false);
    rig.charger.reads_left = Cell::new(2);
    charger_event(&c, &mut rig.machine()).unwrap();
    let calls = rig.calls();
    assert!(calls.contains(&limits(&c.battery)), "{calls:?}");
    assert_eq!(calls.last().unwrap(), &limits(&c.balanced));
    assert_eq!(rig.store.on_ac, Some(true));
}

#[test]
fn without_a_charger_sensor_nothing_is_applied() {
    let mut rig = Rig::new(None, Mode::Balanced, false);
    apply(&cfg(), &mut rig.machine()).unwrap();
    assert!(rig.calls().is_empty());
}

#[test]
fn park_only_acts_on_a_forced_clock() {
    let c = cfg();
    for (forced, expected) in [
        (false, vec![]),
        (true, vec![format!("gfx {}", c.igpu.park_mhz)]),
    ] {
        let mut rig = Rig::new(Some(true), Mode::Bench, forced);
        park(&c.igpu, &rig.store, &mut rig.tuner).unwrap();
        assert_eq!(rig.calls(), expected, "forced {forced}");
    }
}

#[test]
fn bench_watcher_marks_the_clock_forced_and_backs_off_when_hot() {
    let mut rig = Rig::new(Some(true), Mode::Bench, false);
    let mut gpu = temps(&[70, 95]);
    watch(&cfg().igpu, &mut rig.machine(), &mut gpu, Some(2)).unwrap();
    assert_eq!(rig.calls(), ["gfx 2400", "gfx 2300"]);
    assert!(rig.store.forced);
}

#[test]
fn watcher_stops_on_a_sensor_error() {
    let mut rig = Rig::new(Some(true), Mode::Bench, false);
    let err = watch(&cfg().igpu, &mut rig.machine(), &mut temps(&[]), None).unwrap_err();
    assert_eq!(err, "no more samples");
}

#[test]
fn watcher_refuses_modes_without_a_loop() {
    let mut rig = Rig::new(Some(true), Mode::Low, false);
    let err = watch(&cfg().igpu, &mut rig.machine(), &mut temps(&[]), None).unwrap_err();
    assert!(err.contains("low mode"), "{err}");
}
