//! Process termination helpers and bounded crash-loop restart policy.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use tokio::process::Child;
use tracing::{debug, warn};

/// Terminate a child process cleanly with `SIGTERM`, falling back to `SIGKILL` after `grace`.
pub async fn terminate_child(child: &mut Child, name: &str, grace: Duration) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }

    if let Some(pid) = child.id()
        && pid > 0
        && pid <= i32::MAX as u32
    {
        // SAFETY: Valid positive PID of a child still not waited on; `SIGTERM` is POSIX standard.
        let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        if rc == 0 {
            debug!(process = name, pid, "Sent SIGTERM to child process");
        }
    }

    match tokio::time::timeout(grace, child.wait()).await {
        Ok(Ok(status)) => {
            debug!(
                process = name,
                ?status,
                "Child process exited after SIGTERM"
            );
        }
        Ok(Err(err)) => {
            warn!(
                process = name,
                ?err,
                "Error waiting for child exit after SIGTERM"
            );
        }
        Err(_) => {
            warn!(
                process = name,
                ?grace,
                "Grace period expired; sending SIGKILL"
            );
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }
}

/// Policy bounding supervised daemon crash restarts to prevent infinite thrashing.
#[derive(Debug, Clone)]
pub struct RestartPolicy {
    pub initial_backoff: Duration,
    pub max_backoff: Duration,
    pub stable_uptime: Duration,
    pub max_quick_restarts: u32,
    pub crash_window: Duration,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self {
            initial_backoff: Duration::from_millis(250),
            max_backoff: Duration::from_secs(5),
            stable_uptime: Duration::from_secs(15),
            max_quick_restarts: 5,
            crash_window: Duration::from_secs(60),
        }
    }
}

/// Decision returned by [`RestartTracker::record_exit`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestartDecision {
    RestartAfter(Duration),
    GiveUp { quick_restarts: u32 },
}

/// Stateful crash-loop tracker with exponential backoff and stable-uptime reset.
#[derive(Debug, Clone)]
pub struct RestartTracker {
    policy: RestartPolicy,
    recent_quick_crashes: VecDeque<Instant>,
    consecutive_failures: u32,
}

impl RestartTracker {
    pub fn new(policy: RestartPolicy) -> Self {
        Self {
            policy,
            recent_quick_crashes: VecDeque::new(),
            consecutive_failures: 0,
        }
    }

    /// Record a process exit after running for `uptime` and compute the next restart action.
    pub fn record_exit(&mut self, uptime: Duration, now: Instant) -> RestartDecision {
        if uptime >= self.policy.stable_uptime {
            self.recent_quick_crashes.clear();
            self.consecutive_failures = 0;
        } else {
            while let Some(&front) = self.recent_quick_crashes.front() {
                if now.saturating_duration_since(front) > self.policy.crash_window {
                    self.recent_quick_crashes.pop_front();
                } else {
                    break;
                }
            }
            self.recent_quick_crashes.push_back(now);
            self.consecutive_failures = self.consecutive_failures.saturating_add(1);

            if self.recent_quick_crashes.len() as u32 > self.policy.max_quick_restarts {
                return RestartDecision::GiveUp {
                    quick_restarts: self.recent_quick_crashes.len() as u32,
                };
            }
        }

        let shift = self.consecutive_failures.saturating_sub(1).min(10);
        let factor = 1_u32.checked_shl(shift).unwrap_or(u32::MAX);
        let delay = self
            .policy
            .initial_backoff
            .saturating_mul(factor)
            .min(self.policy.max_backoff);

        RestartDecision::RestartAfter(delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_backoff_resets_after_stable_uptime_and_breaks_crash_loop() {
        let policy = RestartPolicy {
            initial_backoff: Duration::from_millis(100),
            max_backoff: Duration::from_millis(500),
            stable_uptime: Duration::from_secs(10),
            max_quick_restarts: 3,
            crash_window: Duration::from_secs(30),
        };
        let mut tracker = RestartTracker::new(policy);
        let t0 = Instant::now();

        assert_eq!(
            tracker.record_exit(Duration::from_millis(50), t0),
            RestartDecision::RestartAfter(Duration::from_millis(100))
        );
        assert_eq!(
            tracker.record_exit(Duration::from_millis(50), t0 + Duration::from_secs(1)),
            RestartDecision::RestartAfter(Duration::from_millis(200))
        );
        assert_eq!(
            tracker.record_exit(Duration::from_millis(50), t0 + Duration::from_secs(2)),
            RestartDecision::RestartAfter(Duration::from_millis(400))
        );
        // 4th quick crash inside window exceeds max_quick_restarts=3 -> circuit breaker trips
        assert_eq!(
            tracker.record_exit(Duration::from_millis(50), t0 + Duration::from_secs(3)),
            RestartDecision::GiveUp { quick_restarts: 4 }
        );

        // A healthy run >= stable_uptime clears the crash history.
        assert_eq!(
            tracker.record_exit(Duration::from_secs(12), t0 + Duration::from_secs(16)),
            RestartDecision::RestartAfter(Duration::from_millis(100))
        );
        assert_eq!(
            tracker.record_exit(Duration::from_millis(10), t0 + Duration::from_secs(17)),
            RestartDecision::RestartAfter(Duration::from_millis(100))
        );
    }
}
