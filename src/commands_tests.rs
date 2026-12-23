use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use super::*;
use crate::config::{self, PowerProfile};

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
    bench: bool,
    forced: bool,
    on_ac: Option<bool>,
}

impl Store for FakeStore {
    fn bench(&self) -> bool {
        self.bench
    }

    fn set_bench(&mut self, on: bool) -> Result<(), String> {
        self.bench = on;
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

/// Answers `later` once `reads_left` runs out, like a charger or profile changed while the
/// command runs.
struct Changing<T> {
    now: T,
    later: T,
    reads_left: Cell<u32>,
}

impl<T: Clone> Changing<T> {
    fn steady(value: T) -> Self {
        Self {
            now: value.clone(),
            later: value,
            reads_left: Cell::new(0),
        }
    }

    fn read(&self) -> T {
        let left = self.reads_left.get();
        if left == 0 {
            return self.later.clone();
        }
        self.reads_left.set(left - 1);
        self.now.clone()
    }
}

impl PowerSource for Changing<Option<bool>> {
    fn on_ac(&self) -> Result<Option<bool>, String> {
        Ok(self.read())
    }
}

impl TunedState for Changing<TunedProfile> {
    fn active(&self) -> TunedProfile {
        self.read()
    }

    /// Stock tuned only.
    fn has_profile(&self, _name: &str) -> bool {
        false
    }
}

/// A profile as tuned saved it at second `written_s`.
fn saved(name: &str, written_s: u64) -> TunedProfile {
    TunedProfile {
        name: Ok(name.into()),
        written: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(written_s)),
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

/// Records the wait for the firmware, not the pauses of the watcher.
struct FakeSleeper(Calls);

impl Sleeper for FakeSleeper {
    fn sleep_ms(&mut self, ms: u32) {
        if ms == FIRMWARE_SETTLE_MS {
            self.0.borrow_mut().push("settle".into());
        }
    }
}

struct Rig {
    calls: Calls,
    charger: Changing<Option<bool>>,
    tuned: Changing<TunedProfile>,
    services: FakeServices,
    platform: FakePlatform,
    store: FakeStore,
    tuner: FakeTuner,
    sleeper: FakeSleeper,
}

impl Rig {
    fn new(on_ac: Option<bool>, profile: &str) -> Self {
        let calls = Calls::default();
        Self {
            charger: Changing::steady(on_ac),
            tuned: Changing::steady(saved(profile, 0)),
            services: FakeServices(calls.clone()),
            platform: FakePlatform {
                calls: calls.clone(),
                suspend_fails: false,
            },
            store: FakeStore {
                bench: false,
                forced: false,
                on_ac: None,
            },
            tuner: FakeTuner(calls.clone()),
            sleeper: FakeSleeper(calls.clone()),
            calls,
        }
    }

    /// Bench running on the charger, with the clock forced by its watcher.
    fn benching(profile: &str) -> Self {
        let mut rig = Self::new(Some(true), profile);
        rig.store = FakeStore {
            bench: true,
            forced: true,
            on_ac: Some(true),
        };
        rig
    }

    fn machine(&mut self) -> Machine<'_> {
        Machine {
            charger: &self.charger,
            tuned: &self.tuned,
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
fn each_tuned_profile_gets_its_limits_on_the_charger() {
    let c = cfg();
    for (profile, pin, expected) in [
        ("powersave", "pin false", limits(&c.saver)),
        ("balanced", "pin false", limits(&c.balanced)),
        ("Gaming-mode", "pin true", limits(&c.gaming)),
        ("Kernel-comp", "pin true", limits(&c.compile)),
        ("my-own-profile", "pin false", limits(&c.balanced)),
    ] {
        let mut rig = Rig::new(Some(true), profile);
        apply(&c, &mut rig.machine()).unwrap();
        assert_eq!(
            rig.calls(),
            ["stop watch", "settle", pin, expected.as_str()],
            "{profile}"
        );
    }
}

#[test]
fn an_unreadable_profile_means_balanced() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), "");
    rig.tuned = Changing::steady(TunedProfile {
        name: Err("no such file".into()),
        written: None,
    });
    apply(&c, &mut rig.machine()).unwrap();
    assert_eq!(rig.calls().last().unwrap(), &limits(&c.balanced));
}

#[test]
fn on_battery_every_profile_gets_the_battery_limits() {
    let c = cfg();
    for profile in ["powersave", "balanced", "Gaming-mode", "Kernel-comp"] {
        let mut rig = Rig::new(Some(false), profile);
        apply(&c, &mut rig.machine()).unwrap();
        let expected = ["stop watch", "settle", "pin false", &limits(&c.battery)];
        assert_eq!(rig.calls(), expected, "{profile}");
    }
}

#[test]
fn a_profile_change_right_after_the_limits_is_not_lost() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), "Gaming-mode");
    rig.tuned.later = saved("balanced", 1);
    rig.tuned.reads_left = Cell::new(2);
    apply(&c, &mut rig.machine()).unwrap();
    let calls = rig.calls();
    assert!(calls.contains(&limits(&c.gaming)), "{calls:?}");
    assert_eq!(calls.last().unwrap(), &limits(&c.balanced));
}

#[test]
fn unplugging_during_the_wait_never_writes_the_charger_limits() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), "Gaming-mode");
    rig.charger.later = Some(false);
    rig.charger.reads_left = Cell::new(1);
    apply(&c, &mut rig.machine()).unwrap();
    let battery = limits(&c.battery);
    let expected = [
        "stop watch",
        "settle",
        "stop watch",
        "settle",
        "pin false",
        &battery,
    ];
    assert_eq!(rig.calls(), expected);
}

/// Gaming, saver and gaming again: same name, but the firmware rewrote the limits in between.
#[test]
fn the_same_profile_saved_again_during_the_apply_writes_the_limits_again() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), "Gaming-mode");
    rig.tuned.later = saved("Gaming-mode", 1);
    rig.tuned.reads_left = Cell::new(2);
    apply(&c, &mut rig.machine()).unwrap();
    let written = limits(&c.gaming);
    assert_eq!(rig.calls().iter().filter(|x| **x == written).count(), 2);
}

#[test]
fn bench_starts_the_watcher_after_its_limits() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), "balanced");
    bench_on(&c, &mut rig.machine()).unwrap();
    assert_eq!(
        rig.calls(),
        [
            "stop watch",
            "settle",
            "pin true",
            &limits(&c.bench),
            "start watch"
        ]
    );
    assert!(rig.store.bench);
}

/// tuned with the tuned-next profiles installed.
struct TunedNext(&'static str);

impl TunedState for TunedNext {
    fn active(&self) -> TunedProfile {
        saved(self.0, 0)
    }

    fn has_profile(&self, name: &str) -> bool {
        name == "Gaming-mode"
    }
}

#[test]
fn bench_names_the_gaming_profile_to_switch_to() {
    let stock = |name| bench_hint(&Changing::steady(saved(name, 0)));
    assert!(
        stock("balanced")
            .unwrap()
            .contains("tuned-adm profile throughput-performance")
    );
    assert!(
        bench_hint(&TunedNext("Kernel-comp"))
            .unwrap()
            .contains("tuned-adm profile Gaming-mode")
    );
    assert_eq!(stock("throughput-performance"), None);
    assert_eq!(bench_hint(&TunedNext("Gaming-mode")), None);
}

#[test]
fn bench_refuses_to_start_without_the_charger() {
    for on_ac in [Some(false), None] {
        let mut rig = Rig::new(on_ac, "balanced");
        let err = bench_on(&cfg(), &mut rig.machine()).unwrap_err();
        assert!(err.contains("charger"), "{err}");
        assert!(rig.calls().is_empty() && !rig.store.bench);
    }
}

#[test]
fn a_profile_change_during_bench_waits_for_bench_off() {
    let c = cfg();
    let mut rig = Rig::benching("powersave");
    apply(&c, &mut rig.machine()).unwrap();
    let calls = rig.calls();
    assert!(calls.contains(&limits(&c.bench)), "{calls:?}");
    assert!(!calls.contains(&"suspend".to_string()), "{calls:?}");

    bench_off(&c, &mut rig.machine()).unwrap();
    assert_eq!(rig.calls().last().unwrap(), &limits(&c.saver));
}

#[test]
fn bench_off_suspends_before_following_tuned_again() {
    let c = cfg();
    let mut rig = Rig::benching("balanced");
    bench_off(&c, &mut rig.machine()).unwrap();
    let expected = [
        "stop watch",
        "suspend",
        "stop watch",
        "settle",
        "pin false",
        &limits(&c.balanced),
    ];
    assert_eq!(rig.calls(), expected);
    assert!(!rig.store.forced && !rig.store.bench);
}

#[test]
fn bench_off_without_a_forced_clock_does_not_suspend() {
    let mut rig = Rig::new(Some(true), "balanced");
    bench_off(&cfg(), &mut rig.machine()).unwrap();
    assert!(!rig.calls().contains(&"suspend".to_string()));
}

#[test]
fn a_failed_suspend_keeps_the_clock_marked_but_drops_the_bench_limits() {
    let c = cfg();
    let mut rig = Rig::benching("balanced");
    rig.platform.suspend_fails = true;
    let err = bench_off(&c, &mut rig.machine()).unwrap_err();
    assert!(err.contains("still forced"), "{err}");
    assert!(rig.store.forced);
    assert_eq!(rig.calls().last().unwrap(), &limits(&c.balanced));
}

#[test]
fn unplugging_during_bench_stops_the_watcher_and_uses_the_battery_limits() {
    let c = cfg();
    let mut rig = Rig::benching("balanced");
    rig.charger = Changing::steady(Some(false));
    charger_event(&c, &mut rig.machine()).unwrap();
    assert_eq!(
        rig.calls(),
        ["stop watch", "settle", "pin false", &limits(&c.battery)]
    );
}

#[test]
fn a_charger_event_without_a_plug_change_only_rewrites_the_limits() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), "Gaming-mode");
    rig.store.on_ac = Some(true);
    charger_event(&c, &mut rig.machine()).unwrap();
    assert_eq!(rig.calls(), [limits(&c.gaming)]);
}

/// Same profile before and after, so the platform profile does not change and nothing else would
/// replace the battery limits.
#[test]
fn plugging_in_with_a_saver_profile_writes_the_saver_limits() {
    let mut rig = Rig::new(Some(true), "powersave");
    rig.store.on_ac = Some(false);
    charger_event(&cfg(), &mut rig.machine()).unwrap();
    assert_eq!(rig.calls().last().unwrap(), "limits fast=19000 slow=17000");
}

#[test]
fn plugging_back_in_restores_bench() {
    let mut rig = Rig::benching("balanced");
    rig.store.on_ac = Some(false);
    charger_event(&cfg(), &mut rig.machine()).unwrap();
    assert_eq!(rig.calls().last().unwrap(), "start watch");
    assert_eq!(rig.store.on_ac, Some(true));
}

#[test]
fn a_replug_while_the_battery_limits_are_applied_is_not_lost() {
    let c = cfg();
    let mut rig = Rig::new(Some(true), "balanced");
    rig.store.on_ac = Some(true);
    rig.charger.now = Some(false);
    rig.charger.reads_left = Cell::new(3);
    charger_event(&c, &mut rig.machine()).unwrap();
    let calls = rig.calls();
    assert!(calls.contains(&limits(&c.battery)), "{calls:?}");
    assert_eq!(calls.last().unwrap(), &limits(&c.balanced));
    assert_eq!(rig.store.on_ac, Some(true));
}

#[test]
fn without_a_charger_sensor_nothing_is_applied() {
    let mut rig = Rig::new(None, "balanced");
    apply(&cfg(), &mut rig.machine()).unwrap();
    assert!(rig.calls().is_empty());
}

#[test]
fn status_shows_the_profile_mode_charger_and_bench() {
    let mut rig = Rig::benching("Gaming-mode");
    assert_eq!(
        status(&rig.machine()).unwrap(),
        "tuned profile: Gaming-mode\nmode: gaming\ncharger: plugged in\nbench: on"
    );
    let mut rig = Rig::new(Some(false), "my-own-profile");
    assert_eq!(
        status(&rig.machine()).unwrap(),
        "tuned profile: my-own-profile\nmode: balanced\ncharger: unplugged, battery limits\nbench: off"
    );
}

#[test]
fn park_only_acts_on_a_forced_clock() {
    let c = cfg();
    for (forced, expected) in [
        (false, vec![]),
        (true, vec![format!("gfx {}", c.igpu.park_mhz)]),
    ] {
        let mut rig = Rig::new(Some(true), "balanced");
        rig.store.forced = forced;
        park(&c.igpu, &rig.store, &mut rig.tuner).unwrap();
        assert_eq!(rig.calls(), expected, "forced {forced}");
    }
}

#[test]
fn bench_watcher_marks_the_clock_forced_and_backs_off_when_hot() {
    let mut rig = Rig::new(Some(true), "balanced");
    rig.store.bench = true;
    let mut gpu = temps(&[70, 95]);
    watch(&cfg().igpu, &mut rig.machine(), &mut gpu, Some(2)).unwrap();
    assert_eq!(rig.calls(), ["gfx 2400", "gfx 2300"]);
    assert!(rig.store.forced);
}

#[test]
fn watcher_stops_on_a_sensor_error() {
    let mut rig = Rig::new(Some(true), "balanced");
    rig.store.bench = true;
    let err = watch(&cfg().igpu, &mut rig.machine(), &mut temps(&[]), None).unwrap_err();
    assert_eq!(err, "no more samples");
}

#[test]
fn the_watcher_refuses_to_run_without_bench() {
    let mut rig = Rig::new(Some(true), "balanced");
    let err = watch(&cfg().igpu, &mut rig.machine(), &mut temps(&[]), None).unwrap_err();
    assert!(err.contains("bench is off"), "{err}");
}
