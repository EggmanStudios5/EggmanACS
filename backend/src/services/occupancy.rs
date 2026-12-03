use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrafficLight {
    Green,
    Yellow,
    Red,
}

pub fn compute_occupancy(presence_count: i64, manual_offset: i64) -> i64 {
    (presence_count + manual_offset).max(0)
}

pub fn compute_traffic_light(
    current: i64,
    max_capacity: Option<i64>,
    warn_threshold_pct: i64,
    full_threshold_pct: i64,
) -> TrafficLight {
    let Some(cap) = max_capacity else {
        return TrafficLight::Green;
    };
    if cap <= 0 {
        return TrafficLight::Green;
    }

    let pct = (current as f64 / cap as f64) * 100.0;
    if current >= cap || pct >= full_threshold_pct as f64 {
        TrafficLight::Red
    } else if pct >= warn_threshold_pct as f64 {
        TrafficLight::Yellow
    } else {
        TrafficLight::Green
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occupancy_never_negative() {
        assert_eq!(compute_occupancy(0, -5), 0);
        assert_eq!(compute_occupancy(10, -3), 7);
        assert_eq!(compute_occupancy(4, 2), 6);
    }

    #[test]
    fn traffic_light_thresholds() {
        assert_eq!(compute_traffic_light(50, None, 75, 95), TrafficLight::Green);
        assert_eq!(compute_traffic_light(74, Some(100), 75, 95), TrafficLight::Green);
        assert_eq!(compute_traffic_light(75, Some(100), 75, 95), TrafficLight::Yellow);
        assert_eq!(compute_traffic_light(94, Some(100), 75, 95), TrafficLight::Yellow);
        assert_eq!(compute_traffic_light(95, Some(100), 75, 95), TrafficLight::Red);
        assert_eq!(compute_traffic_light(120, Some(100), 75, 95), TrafficLight::Red);
    }
}
