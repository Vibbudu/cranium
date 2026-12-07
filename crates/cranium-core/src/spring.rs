#[derive(Debug, Clone)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
        }
    }

    pub fn mac_ui(initial: f32) -> Self {
        // Critically damped (~250ms) silky Apple-style curve for sidebar & Space transitions
        Self::new(initial, 340.0, 36.8)
    }

    pub fn is_active(&self) -> bool {
        (self.value - self.target).abs() >= 0.05 || self.velocity.abs() >= 0.1
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, dt_sec: f32) -> bool {
        let mut rem = dt_sec.clamp(0.001, 0.05);
        // Sub-step in <= 4ms increments so spring physics stay unconditionally stable during slow frames
        while rem > 0.0 {
            let sub_dt = rem.min(0.004);
            rem -= sub_dt;
            let displacement = self.value - self.target;
            if displacement.abs() < 0.04 && self.velocity.abs() < 0.08 {
                self.value = self.target;
                self.velocity = 0.0;
                return false;
            }
            let accel = -self.stiffness * displacement - self.damping * self.velocity;
            self.velocity += accel * sub_dt;
            self.value += self.velocity * sub_dt;
        }
        if !self.is_active() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}
