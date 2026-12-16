//! Analytical critically-damped spring animations for Veyra Flow.
//!
//! Operates strictly in `Logical` coordinates, independent of output scale or
//! Prism render multipliers, and settles cleanly to zero velocity so idle
//! compositing requires no background redraws.

/// Analytical critically-damped harmonic spring (`zeta = 1`).
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    current: f64,
    target: f64,
    velocity: f64,
    omega: f64,
    pos_eps: f64,
    vel_eps: f64,
    active: bool,
}

impl Spring {
    /// Construct a settled spring at `value` with angular frequency `omega` (rad/s)
    /// and pixel-scale settle thresholds (`pos_eps = 0.35`, `vel_eps = 1.5`).
    pub fn new_settled(value: f64, omega: f64) -> Self {
        Self {
            current: value,
            target: value,
            velocity: 0.0,
            omega: omega.max(1.0),
            pos_eps: 0.35,
            vel_eps: 1.5,
            active: false,
        }
    }

    /// Construct a settled spring at `value` for normalized `0.0..=1.0` progress
    /// animations (`pos_eps = 0.002`, `vel_eps = 0.01`).
    pub fn new_settled_unit(value: f64, omega: f64) -> Self {
        Self {
            current: value,
            target: value,
            velocity: 0.0,
            omega: omega.max(1.0),
            pos_eps: 0.002,
            vel_eps: 0.01,
            active: false,
        }
    }

    /// Update the target while preserving current position and velocity for
    /// smooth C¹ continuity across rapid retargeting.
    pub fn set_target(&mut self, target: f64) {
        if (target - self.target).abs() <= 1e-4 && (target - self.current).abs() < self.pos_eps {
            return;
        }
        self.target = target;
        if (self.target - self.current).abs() >= self.pos_eps || self.velocity.abs() >= self.vel_eps
        {
            self.active = true;
        } else {
            self.current = self.target;
            self.velocity = 0.0;
            self.active = false;
        }
    }

    /// Immediately snap position and target to `value` with zero velocity.
    pub fn jump_to(&mut self, value: f64) {
        self.current = value;
        self.target = value;
        self.velocity = 0.0;
        self.active = false;
    }

    /// Start an animation from explicit `from` toward `target` (zero initial velocity).
    pub fn impulse_from(&mut self, from: f64, target: f64) {
        self.current = from;
        self.target = target;
        self.velocity = 0.0;
        if (target - from).abs() >= self.pos_eps {
            self.active = true;
        } else {
            self.current = target;
            self.active = false;
        }
    }

    /// Advance the spring analytically over `dt_secs` (clamped to avoid huge
    /// jumps on stall). Returns `true` if `current` moved during this step.
    pub fn tick(&mut self, dt_secs: f64) -> bool {
        if !self.active {
            return false;
        }
        let dt = dt_secs.clamp(0.0, 0.05);
        if dt <= 0.0 {
            return false;
        }

        let x0 = self.current - self.target;
        let v0 = self.velocity;
        let exp = (-self.omega * dt).exp();
        let c1 = x0;
        let c2 = v0 + self.omega * x0;

        self.current = self.target + (c1 + c2 * dt) * exp;
        self.velocity = (c2 - self.omega * (c1 + c2 * dt)) * exp;

        if (self.current - self.target).abs() < self.pos_eps && self.velocity.abs() < self.vel_eps {
            self.current = self.target;
            self.velocity = 0.0;
            self.active = false;
        }
        true
    }

    /// Current interpolated position.
    pub fn value(&self) -> f64 {
        self.current
    }

    /// Integer-rounded position for Space/pixel alignment.
    pub fn value_i32(&self) -> i32 {
        self.current.round() as i32
    }

    /// Current target value.
    pub fn target(&self) -> f64 {
        self.target
    }

    /// Whether the spring is still animating toward `target`.
    pub fn is_active(&self) -> bool {
        self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_smoothly_without_overshoot() {
        let mut s = Spring::new_settled(0.0, 18.0);
        s.set_target(634.0);
        assert!(s.is_active());

        let mut prev = s.value();
        for _ in 0..90 {
            s.tick(1.0 / 120.0);
            let cur = s.value();
            assert!(
                cur >= prev && cur <= 634.0 + 1e-6,
                "critically-damped spring from rest must not overshoot or go backward: prev={prev} cur={cur}"
            );
            prev = cur;
        }
        assert!(!s.is_active());
        assert_eq!(s.value(), 634.0);
    }

    #[test]
    fn mid_flight_retargeting_preserves_continuity() {
        let mut s = Spring::new_settled(0.0, 20.0);
        s.set_target(600.0);
        for _ in 0..5 {
            s.tick(1.0 / 60.0);
        }
        let mid_pos = s.value();
        assert!(mid_pos > 10.0 && mid_pos < 600.0);

        s.set_target(200.0);
        s.tick(1.0 / 120.0);
        // Position should step continuously from `mid_pos` without teleporting.
        assert!((s.value() - mid_pos).abs() < 40.0);
        for _ in 0..120 {
            s.tick(1.0 / 60.0);
        }
        assert!(!s.is_active());
        assert_eq!(s.value(), 200.0);
    }

    #[test]
    fn spring_settles_to_exact_target() {
        let mut s = Spring::new_settled(100.0, 22.0);
        s.impulse_from(184.0, 100.0);
        assert!(s.is_active());

        let mut steps = 0;
        while s.is_active() && steps < 240 {
            s.tick(1.0 / 120.0);
            steps += 1;
        }
        assert!(!s.is_active());
        assert_eq!(s.value(), 100.0);
        assert_eq!(s.value_i32(), 100);
    }

    #[test]
    fn large_dt_is_clamped_and_remains_finite() {
        let mut s = Spring::new_settled(0.0, 18.0);
        s.set_target(1000.0);
        s.tick(10.0);
        assert!(s.value().is_finite());
        assert!(s.value() >= 0.0 && s.value() <= 1000.0);
    }

    #[test]
    fn unit_spring_animates_past_065_before_settling() {
        let mut s = Spring::new_settled_unit(1.0, 16.0);
        s.impulse_from(0.0, 1.0);
        assert!(s.is_active());

        let mut saw_upper_intermediate = false;
        let mut steps = 0;
        while s.is_active() && steps < 240 {
            s.tick(1.0 / 120.0);
            let v = s.value();
            if v > 0.70 && v < 0.98 {
                saw_upper_intermediate = true;
            }
            steps += 1;
        }

        assert!(
            saw_upper_intermediate,
            "unit spring should smoothly animate through (0.70, 0.98) without early 0.65 snap"
        );
        assert!(!s.is_active());
        assert_eq!(s.value(), 1.0);
    }
}
