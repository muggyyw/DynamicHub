//! Interruptible animation. A `Spring` always continues from its current value and
//! velocity, so retargeting mid-flight never jumps or restarts.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub value: f32,
    velocity: f32,
    target: f32,
    /// Seconds until the motion has visually settled.
    settle: f32,
}

impl Spring {
    pub fn new(value: f32) -> Self {
        Self { value, velocity: 0.0, target: value, settle: 0.26 }
    }

    /// Retargets with a settle time in milliseconds. Zero snaps immediately.
    pub fn to(&mut self, target: f32, ms: f32) {
        self.target = target;
        if ms <= 0.0 {
            self.value = target;
            self.velocity = 0.0;
        } else {
            self.settle = ms / 1000.0;
        }
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn velocity(&self) -> f32 {
        self.velocity
    }

    pub fn active(&self) -> bool {
        self.value != self.target || self.velocity != 0.0
    }

    /// Exact solution of a slightly under-damped spring, independent of frame rate.
    pub fn step(&mut self, dt: f32) {
        if !self.active() {
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        // zeta 0.9: overshoot about 0.2 %, below one pixel at every hub size.
        const ZETA: f32 = 0.9;
        let omega = 4.6 / (ZETA * self.settle);
        let wd = omega * (1.0 - ZETA * ZETA).sqrt();
        let x0 = self.value - self.target;
        let c = (self.velocity + ZETA * omega * x0) / wd;
        let e = (-ZETA * omega * dt).exp();
        let (s, k) = (wd * dt).sin_cos();
        let x = e * (x0 * k + c * s);
        self.velocity = e * ((c * wd - ZETA * omega * x0) * k - (x0 * wd + ZETA * omega * c) * s);
        self.value = self.target + x;
        let scale = self.target.abs().max(1.0);
        if x.abs() < 0.0015 * scale && self.velocity.abs() < 0.03 * scale {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }
}

/// Durations from the design specification, scaled by the user's speed preference.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    speed: f32,
    reduced: bool,
}

impl Motion {
    pub fn new(speed: f32, reduced: bool) -> Self {
        Self { speed: speed.clamp(0.5, 2.0), reduced }
    }
    pub fn reduced(&self) -> bool {
        self.reduced
    }
    /// Movement: removed entirely under reduced motion.
    fn travel(&self, ms: f32) -> f32 {
        if self.reduced { 0.0 } else { ms / self.speed }
    }
    /// Opacity-only changes stay, but short, under reduced motion.
    fn fade(&self, ms: f32) -> f32 {
        if self.reduced { 80.0 } else { ms / self.speed }
    }
    pub fn hover(&self) -> f32 { self.fade(120.0) }
    pub fn content(&self) -> f32 { self.fade(170.0) }
    pub fn expand(&self) -> f32 { self.travel(270.0) }
    pub fn panel(&self) -> f32 { self.travel(320.0) }
    pub fn notify(&self) -> f32 { self.travel(290.0) }
    pub fn contract(&self) -> f32 { self.travel(230.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Spring, seconds: f32, dt: f32) {
        for _ in 0..(seconds / dt) as usize {
            s.step(dt);
        }
    }

    #[test]
    fn settles_on_target_and_goes_idle() {
        let mut s = Spring::new(150.0);
        s.to(380.0, 300.0);
        run(&mut s, 0.6, 1.0 / 60.0);
        assert_eq!(s.value, 380.0);
        assert!(!s.active());
    }

    #[test]
    fn is_visually_settled_in_the_requested_time() {
        let mut s = Spring::new(0.0);
        s.to(100.0, 300.0);
        run(&mut s, 0.3, 1.0 / 240.0);
        assert!((s.value - 100.0).abs() < 2.0, "{}", s.value);
    }

    #[test]
    fn interruption_keeps_position_and_velocity() {
        let mut s = Spring::new(0.0);
        s.to(100.0, 300.0);
        run(&mut s, 0.08, 1.0 / 120.0);
        let (v, vel) = (s.value, s.velocity());
        assert!(v > 5.0 && v < 95.0 && vel > 0.0);
        s.to(0.0, 230.0);
        assert_eq!((s.value, s.velocity()), (v, vel));
        s.step(0.001);
        assert!((s.value - v).abs() < 2.0, "no jump");
        run(&mut s, 0.6, 1.0 / 120.0);
        assert_eq!(s.value, 0.0);
    }

    #[test]
    fn result_does_not_depend_on_frame_rate() {
        let (mut a, mut b) = (Spring::new(0.0), Spring::new(0.0));
        a.to(100.0, 400.0);
        b.to(100.0, 400.0);
        run(&mut a, 0.1, 0.1 / 6.0);
        run(&mut b, 0.1, 0.1 / 24.0);
        assert!((a.value - b.value).abs() < 0.5, "{} {}", a.value, b.value);
    }

    #[test]
    fn overshoot_is_restrained() {
        let mut s = Spring::new(0.0);
        s.to(100.0, 300.0);
        let mut max = 0f32;
        for _ in 0..200 {
            s.step(1.0 / 240.0);
            max = max.max(s.value);
        }
        assert!(max < 100.6, "{max}");
    }

    #[test]
    fn reduced_motion_snaps_movement() {
        let m = Motion::new(1.0, true);
        let mut s = Spring::new(0.0);
        s.to(50.0, m.expand());
        assert_eq!(s.value, 50.0);
        assert!(m.content() <= 80.0);
    }
}
