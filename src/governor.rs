//! Adaptive iGPU clock: picks the next forced gfx clock from GPU load and temperature.
//!
//! Ported from Universal x86 Tuning Utility (UXTU, GPL-3.0), `Scripts/Adaptive/iGPUControl.cs`.
//! Same idea and thresholds: hold while the GPU is 87–92 % busy, climb when it is busier,
//! drop when it is idle or too hot. Fixed while porting:
//! - the long load window dequeued from the wrong queue; each window now keeps its own samples;
//! - the "wake-up" jump (low clock, load suddenly high) was always overwritten by the step
//!   that followed it, so it never ran; it now wins;
//! - with load between 20 % and 50 % the clock never went down; it now drops by 35 MHz;
//! - UXTU also gated on memory and CPU clocks; those reads are not used here.
//!
//! The state is the last clock this governor set, not the clock the driver reports:
//! a forced clock reads back as the forced value anyway.

use std::collections::VecDeque;

use crate::config::IgpuLimits;

const SHORT_WINDOW: usize = 2;
const LONG_WINDOW: usize = 8;
const HOLD_LOW_PCT: u32 = 87;
const HOLD_HIGH_PCT: u32 = 92;
/// Smallest change worth a SMU call (UXTU: 15 MHz).
const MIN_CHANGE_MHZ: u32 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuSample {
    pub busy_pct: u32,
    pub temp_c: u32,
}

pub struct Governor {
    limits: IgpuLimits,
    last_mhz: u32,
    short: VecDeque<u32>,
    long: VecDeque<u32>,
}

impl Governor {
    /// Starts at max/1.6, like UXTU, so the first frames are neither starved nor hot.
    pub fn new(limits: IgpuLimits) -> Self {
        let start = (limits.max_mhz * 10 / 16).clamp(limits.min_mhz, limits.max_mhz);
        Self {
            limits,
            last_mhz: start,
            short: VecDeque::new(),
            long: VecDeque::new(),
        }
    }

    pub fn clock_mhz(&self) -> u32 {
        self.last_mhz
    }

    /// Feeds one sample; returns the new clock when it moved by at least 15 MHz.
    ///
    /// ```ignore
    /// if let Some(mhz) = governor.step(sample) { tuner.set_gfx_clock(mhz)?; }
    /// ```
    pub fn step(&mut self, sample: GpuSample) -> Option<u32> {
        let long_avg = average(&self.long).unwrap_or(sample.busy_pct);
        let short_avg = push(&mut self.short, SHORT_WINDOW, sample.busy_pct);
        push(&mut self.long, LONG_WINDOW, short_avg);
        let target = self.target(short_avg, long_avg, sample.temp_c);
        let target = target.clamp(self.limits.min_mhz, self.limits.max_mhz);
        if target.abs_diff(self.last_mhz) < MIN_CHANGE_MHZ {
            return None;
        }
        self.last_mhz = target;
        Some(target)
    }

    fn target(&self, load: u32, long_load: u32, temp_c: u32) -> u32 {
        let cur = self.last_mhz;
        let cool = temp_c <= self.limits.max_temp_c;
        if cool && (HOLD_LOW_PCT..=HOLD_HIGH_PCT).contains(&load) {
            return cur;
        }
        if cool && long_load <= 40 && load > 60 && cur < 650 {
            return self.limits.max_mhz * 10 / 16;
        }
        if cool && load > HOLD_HIGH_PCT {
            return cur + step_up(cur, self.limits.max_mhz);
        }
        cur.saturating_sub(step_down(load))
    }
}

/// Bigger steps while far below the cap, like UXTU.
fn step_up(cur: u32, max: u32) -> u32 {
    match cur {
        c if c < max / 4 => 75,
        c if c < max / 3 => 50,
        c if c < max / 2 => 35,
        _ => 25,
    }
}

fn step_down(load: u32) -> u32 {
    match load {
        l if l < 20 => 50,
        l if l <= 50 => 35,
        _ => 25,
    }
}

fn push(window: &mut VecDeque<u32>, cap: usize, value: u32) -> u32 {
    window.push_back(value);
    if window.len() > cap {
        window.pop_front();
    }
    average(window).unwrap_or(value)
}

fn average(window: &VecDeque<u32>) -> Option<u32> {
    let len = u32::try_from(window.len()).ok().filter(|&n| n > 0)?;
    Some(window.iter().sum::<u32>() / len)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> IgpuLimits {
        IgpuLimits {
            min_mhz: 400,
            max_mhz: 2400,
            park_mhz: 400,
            max_temp_c: 90,
            interval_ms: 1000,
        }
    }

    fn sample(busy_pct: u32, temp_c: u32) -> GpuSample {
        GpuSample { busy_pct, temp_c }
    }

    #[test]
    fn starts_at_max_over_1_6() {
        assert_eq!(Governor::new(limits()).clock_mhz(), 1500);
    }

    #[test]
    fn busy_and_cool_climbs() {
        let mut g = Governor::new(limits());
        assert_eq!(g.step(sample(100, 60)), Some(1525));
    }

    #[test]
    fn load_in_the_hold_band_keeps_the_clock() {
        let mut g = Governor::new(limits());
        assert_eq!(g.step(sample(90, 60)), None);
        assert_eq!(g.clock_mhz(), 1500);
    }

    #[test]
    fn idle_drops_fast_and_stops_at_min() {
        let mut g = Governor::new(limits());
        for _ in 0..100 {
            g.step(sample(0, 50));
        }
        assert_eq!(g.clock_mhz(), 400);
    }

    #[test]
    fn mid_load_also_drops() {
        let mut g = Governor::new(limits());
        assert_eq!(g.step(sample(35, 50)), Some(1465));
    }

    #[test]
    fn too_hot_drops_even_when_busy() {
        let mut g = Governor::new(limits());
        assert_eq!(g.step(sample(100, 95)), Some(1475));
    }

    #[test]
    fn never_goes_above_the_cap() {
        let mut g = Governor::new(limits());
        for _ in 0..500 {
            g.step(sample(100, 60));
        }
        assert_eq!(g.clock_mhz(), 2400);
    }

    #[test]
    fn wakes_up_with_a_jump_after_a_long_idle() {
        let mut g = Governor::new(limits());
        for _ in 0..100 {
            g.step(sample(0, 50));
        }
        g.step(sample(100, 50));
        assert_eq!(g.step(sample(100, 50)), Some(1500));
    }

    #[test]
    fn small_changes_are_not_sent() {
        // start 937, +25 per step: 22 steps reach 1487; the cap leaves only 13 MHz more
        let mut g = Governor::new(IgpuLimits {
            max_mhz: 1500,
            ..limits()
        });
        for _ in 0..22 {
            g.step(sample(100, 60));
        }
        assert_eq!(g.clock_mhz(), 1487);
        assert_eq!(g.step(sample(100, 60)), None);
    }
}
