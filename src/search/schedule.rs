//! Deadlines live on the existing scanner thread. No polling directory metadata.
use crate::settings::Plan;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

#[derive(Clone, Copy)]
pub(super) struct Clock {
    day: u32,
    seconds: u32,
    instant: Instant,
}

impl Clock {
    pub fn now() -> Self {
        let mut t = SYSTEMTIME::default();
        // Windows fills one local SYSTEMTIME on this stack.
        unsafe { GetLocalTime(&mut t) };
        Self {
            day: u32::from(t.wYear) * 10000 + u32::from(t.wMonth) * 100 + u32::from(t.wDay),
            seconds: u32::from(t.wHour) * 3600 + u32::from(t.wMinute) * 60 + u32::from(t.wSecond),
            instant: Instant::now(),
        }
    }
    pub fn stamp(self) -> String {
        format!(
            "{:02}-{:02} {:02}:{:02}",
            self.day / 100 % 100,
            self.day % 100,
            self.seconds / 3600,
            self.seconds / 60 % 60
        )
    }
}

pub(super) struct Timer {
    pub path: PathBuf,
    pub plan: Plan,
    last: Clock,
}

impl Timer {
    pub fn new(path: PathBuf, plan: Plan, last: Clock) -> Self {
        Self { path, plan, last }
    }
    pub fn delay(&self, now: Clock) -> Option<Duration> {
        match self.plan {
            Plan::Every(minutes) => Some(
                Duration::from_secs(u64::from(minutes) * 60)
                    .saturating_sub(now.instant.saturating_duration_since(self.last.instant)),
            ),
            Plan::Daily(minutes) => {
                let target = u32::from(minutes) * 60;
                // Only run after crossing the configured local time. Never catch
                // up yesterday's job on startup or repeat a fall-back hour.
                let due = now.seconds >= target
                    && (now.day > self.last.day
                        || now.day == self.last.day && self.last.seconds < target);
                let delay = if due {
                    0
                } else if now.seconds < target {
                    target - now.seconds
                } else {
                    86400 - now.seconds + target
                };
                // Re-check the wall clock after sleep or a timezone change.
                Some(Duration::from_secs(u64::from(delay.min(60))))
            }
            _ => None,
        }
    }
    pub fn reset(&mut self, now: Clock) {
        self.last = now;
    }
}

#[test]
fn daily_and_interval_have_no_duplicate_or_startup_catchup() {
    let t = Clock {
        day: 20261227,
        seconds: 3600,
        instant: Instant::now(),
    };
    let mut timer = Timer::new("D:\\data".into(), Plan::Daily(61), t);
    assert_eq!(timer.delay(t), Some(Duration::from_secs(60)));
    let due = Clock { seconds: 3660, ..t };
    assert_eq!(timer.delay(due), Some(Duration::ZERO));
    timer.reset(due);
    assert_ne!(timer.delay(due), Some(Duration::ZERO));
    assert_eq!(
        timer.delay(Clock {
            day: t.day + 1,
            ..due
        }),
        Some(Duration::ZERO)
    );
    timer.plan = Plan::Every(5);
    assert_eq!(
        timer.delay(Clock {
            instant: t.instant + Duration::from_secs(301),
            ..t
        }),
        Some(Duration::ZERO)
    );
    for mode in [Plan::Auto, Plan::Manual] {
        timer.plan = mode;
        assert_eq!(timer.delay(t), None);
    }
}
