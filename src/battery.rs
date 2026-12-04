use crate::model::{BatteryQuery, Link};

pub struct Battery {
    pub percent: u8,
    pub millivolts: Option<u16>,
}

impl Battery {
    /// 1 % resolution estimate inside the firmware's 5 % steps, interpolated between the
    /// step knots. Meaningless on the cable, where the mouse charges.
    pub fn estimated_percent(&self, link: Link, query: &BatteryQuery) -> Option<u8> {
        let (Some(voltage), Some(mv)) = (&query.voltage, self.millivolts) else { return None };
        if link == Link::Wired {
            return None;
        }
        let steps = voltage.steps;
        let mv = mv as f32;
        let (first_mv, _) = steps[0];
        let (last_mv, last_percent) = steps[steps.len() - 1];
        let percent = if mv <= first_mv as f32 {
            0.0
        } else if mv >= last_mv as f32 {
            last_percent as f32 + (mv - last_mv as f32) / voltage.mv_per_percent_above
        } else {
            let upper = steps.iter().position(|&(t, _)| mv < t as f32).unwrap();
            let (mv0, p0) = steps[upper - 1];
            let (mv1, p1) = steps[upper];
            p0 as f32 + (mv - mv0 as f32) / (mv1 - mv0) as f32 * (p1 - p0) as f32
        };
        // Never contradict the firmware's own step (it reports the lower bound of the step).
        let percent = percent.clamp(self.percent as f32, self.percent as f32 + 4.0);
        Some(percent.clamp(0.0, 100.0).floor() as u8)
    }
}
