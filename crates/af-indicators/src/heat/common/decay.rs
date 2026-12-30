#[derive(Debug, Clone)]
pub struct HalfLifeDecaySum {
    tau_ns: f64,
    sum: f64,
    half_life_s: i32,
    last_ns: i64,
}

impl Default for HalfLifeDecaySum {
    fn default() -> Self {
        Self { tau_ns: 1.0, sum: 0.0, half_life_s: -1, last_ns: 0 }
    }
}

impl HalfLifeDecaySum {
    pub fn reset(&mut self, half_life_s: i32) {
        self.half_life_s = half_life_s;
        self.sum = 0.0;
        self.last_ns = 0;
        self.tau_ns = 1.0e9 * f64::from(half_life_s) / std::f64::consts::LN_2;
    }

    pub fn set_half_life(&mut self, half_life_s: i32) {
        if self.half_life_s != half_life_s {
            self.reset(half_life_s);
        }
    }

    pub fn value_at(&mut self, now_ns: i64) -> f64 {
        if self.last_ns != now_ns {
            self.sum *= (self.last_ns.wrapping_sub(now_ns) as f64 / self.tau_ns).exp();
            self.last_ns = now_ns;
        }
        self.sum
    }

    pub fn add(&mut self, now_ns: i64, volume: f64) {
        self.sum = self.value_at(now_ns) + volume;
    }
}
