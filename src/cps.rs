//! Shared CPS timing math, independent from Windows input APIs.

use std::time::Duration;

/// Converts a requested taps-per-second rate into a bounded interval.
pub fn interval(cps: u16) -> Duration {
    Duration::from_secs_f64(1.0 / f64::from(cps.clamp(1, 300)))
}

#[cfg(test)]
mod tests {
    use super::interval;
    use std::time::Duration;

    #[test]
    fn clamps_zero_and_values_above_supported_limit() {
        assert_eq!(interval(0), Duration::from_secs(1));
        assert_eq!(interval(301), interval(300));
    }

    #[test]
    fn converts_common_rates_to_expected_intervals() {
        assert_eq!(interval(1), Duration::from_secs(1));
        assert_eq!(interval(20), Duration::from_millis(50));
        assert_eq!(interval(100), Duration::from_millis(10));
    }

    #[test]
    fn maximum_rate_has_a_positive_interval() {
        let value = interval(300);
        assert!(!value.is_zero());
        assert!(value < Duration::from_millis(4));
    }
}
