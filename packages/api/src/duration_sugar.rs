use std::time::Duration;

pub trait DurationSugar {
    fn seconds(self) -> Duration;
    fn millis(self) -> Duration;
    fn minutes(self) -> Duration;
}

impl DurationSugar for u64 {
    fn seconds(self) -> Duration {
        Duration::from_secs(self)
    }
    fn millis(self) -> Duration {
        Duration::from_millis(self)
    }
    fn minutes(self) -> Duration {
        Duration::from_secs(self * 60)
    }
}

impl DurationSugar for u32 {
    fn seconds(self) -> Duration {
        Duration::from_secs(u64::from(self))
    }
    fn millis(self) -> Duration {
        Duration::from_millis(u64::from(self))
    }
    fn minutes(self) -> Duration {
        Duration::from_secs(u64::from(self * 60))
    }
}
