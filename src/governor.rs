//! The forced iGPU clock of bench mode: the highest one that stays under the temperature cutoff.

use crate::config::IgpuLimits;

/// A forced clock ignores the power and temperature limits, so it falls fast and climbs slowly.
const STEP_DOWN_MHZ: u32 = 100;
const STEP_UP_MHZ: u32 = 25;
/// Degrees under the cutoff before the clock climbs again.
const CLIMB_MARGIN_C: u32 = 7;

/// Holds the highest clock that stays under `max_temp_c`.
pub struct ThermalClock {
    limits: IgpuLimits,
    mhz: u32,
}

impl ThermalClock {
    pub fn new(limits: IgpuLimits) -> Self {
        Self {
            limits,
            mhz: limits.max_mhz,
        }
    }

    pub fn clock_mhz(&self) -> u32 {
        self.mhz
    }

    /// Feeds one temperature; returns the new clock when it moved.
    pub fn step(&mut self, temp_c: u32) -> Option<u32> {
        let target = if temp_c >= self.limits.max_temp_c {
            self.mhz.saturating_sub(STEP_DOWN_MHZ)
        } else if temp_c + CLIMB_MARGIN_C <= self.limits.max_temp_c {
            self.mhz + STEP_UP_MHZ
        } else {
            self.mhz
        };
        let target = target.clamp(self.limits.min_mhz, self.limits.max_mhz);
        if target == self.mhz {
            return None;
        }
        self.mhz = target;
        Some(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> ThermalClock {
        ThermalClock::new(IgpuLimits {
            min_mhz: 1500,
            max_mhz: 2400,
            park_mhz: 1000,
            max_temp_c: 95,
            interval_ms: 250,
        })
    }

    #[test]
    fn bench_clock_starts_at_the_cap_and_never_passes_it() {
        let mut c = clock();
        assert_eq!(c.clock_mhz(), 2400);
        assert_eq!(c.step(50), None);
    }

    #[test]
    fn heat_drops_the_clock_fast_down_to_the_minimum() {
        let mut c = clock();
        assert_eq!(c.step(95), Some(2300));
        for _ in 0..50 {
            c.step(99);
        }
        assert_eq!(c.clock_mhz(), 1500);
    }

    #[test]
    fn climbs_again_only_once_well_below_the_cutoff() {
        let mut c = clock();
        c.step(95);
        assert_eq!(c.step(89), None);
        assert_eq!(c.step(88), Some(2325));
    }
}
