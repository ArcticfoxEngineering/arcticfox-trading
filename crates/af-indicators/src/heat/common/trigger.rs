
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub positive: f64,
    pub negative: f64,
}

impl Thresholds {
    fn side(self, negative: bool) -> f64 {
        if negative { self.negative } else { self.positive }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeSignal {
    pub time_ns: i64,
    pub negative: bool,
    pub value: f64,
    pub level: i32,
    pub peak_time_ns: i64,
    pub ratio: f32,
}

impl VolumeSignal {
    fn new(time_ns: i64, negative: bool, threshold: f64, value: f64, level: i32, peak_time_ns: i64) -> Self {
        Self { time_ns, negative, value, level, peak_time_ns, ratio: (value / threshold) as f32 }
    }
}

fn crossed_zero(negative: bool, v: f64) -> bool {
    (negative && v > 0.0) || (!negative && v <= 0.0)
}

fn reversal_factor(reversal_percent: i32) -> f64 {
    (f64::from(100i32.wrapping_sub(reversal_percent)) / 100.0).clamp(0.1, 1.0)
}

#[derive(Debug, Clone)]
pub struct AfterZeroCross {
    thresholds: Thresholds,
    threshold: f64,
    negative: bool,
    armed: bool,
}

impl AfterZeroCross {
    pub fn new(thresholds: Thresholds) -> Self {
        Self { thresholds, threshold: thresholds.positive, negative: false, armed: true }
    }

    pub fn set_thresholds(&mut self, t: Thresholds) {
        if self.thresholds != t {
            self.thresholds = t;
            self.threshold = t.side(self.negative);
        }
    }

    pub fn update(&mut self, now_ns: i64, v: f64, level: i32) -> Option<VolumeSignal> {
        let abs = v.abs();
        if crossed_zero(self.negative, v) {
            self.negative = !self.negative;
            self.threshold = self.thresholds.side(self.negative);
            self.armed = true;
        }
        if self.armed && abs > self.threshold {
            self.armed = false;
            return Some(VolumeSignal::new(now_ns, v <= 0.0, self.threshold, abs, level, now_ns));
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct Immediate {
    thresholds: Thresholds,
    threshold: f64,
    factor: f64,
    negative: bool,
    armed: bool,
}

impl Immediate {
    pub fn new(thresholds: Thresholds, reversal_percent: i32) -> Self {
        Self {
            thresholds,
            threshold: thresholds.positive,
            factor: reversal_factor(reversal_percent),
            negative: false,
            armed: true,
        }
    }

    pub fn configure(&mut self, t: Thresholds, reversal_percent: i32) {
        self.factor = reversal_factor(reversal_percent);
        if self.thresholds != t {
            self.thresholds = t;
            self.threshold = t.side(self.negative);
        }
    }

    pub fn update(&mut self, now_ns: i64, v: f64, level: i32) -> Option<VolumeSignal> {
        let abs = v.abs();
        if crossed_zero(self.negative, v) {
            self.negative = !self.negative;
            self.threshold = self.thresholds.side(self.negative);
            self.armed = true;
        }
        if self.armed && abs > self.threshold {
            self.armed = false;
            return Some(VolumeSignal::new(now_ns, v <= 0.0, self.threshold, abs, level, now_ns));
        }
        if abs < self.threshold * self.factor {
            self.armed = true;
        }
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnPeakParams {
    pub reversal_percent: i32,
    pub backoff_minutes: i32,
    pub backoff_levels: i32,
}

#[derive(Debug, Clone)]
pub struct OnPeak {
    thresholds: Thresholds,
    threshold: f64,
    factor: f64,
    backoff_ns: i64,
    backoff_levels: i32,
    negative: bool,
    peak: f64,
    peak_time_ns: i64,
    peak_level: i32,
    pending: bool,
    fresh: bool,
    in_backoff: bool,
    backoff_since_ns: i64,
    last_emit_ns: i64,
    last_level: i32,
    last_positive: bool,
}

fn backoff_ns(minutes: i32) -> i64 {
    i64::from(minutes.wrapping_mul(60)).wrapping_mul(1_000_000_000)
}

impl OnPeak {
    pub fn new(thresholds: Thresholds, p: OnPeakParams) -> Self {
        Self {
            thresholds,
            threshold: thresholds.positive,
            factor: reversal_factor(p.reversal_percent),
            backoff_ns: backoff_ns(p.backoff_minutes),
            backoff_levels: p.backoff_levels,
            negative: false,
            peak: thresholds.positive,
            peak_time_ns: 0,
            peak_level: 0,
            pending: false,
            fresh: true,
            in_backoff: false,
            backoff_since_ns: 0,
            last_emit_ns: 0,
            last_level: 0,
            last_positive: true,
        }
    }

    pub fn configure(&mut self, t: Thresholds, p: OnPeakParams) {
        self.backoff_ns = backoff_ns(p.backoff_minutes);
        self.backoff_levels = p.backoff_levels;
        self.factor = reversal_factor(p.reversal_percent);
        if self.thresholds == t {
            return;
        }
        self.thresholds = t;
        let old = self.threshold;
        self.threshold = t.side(self.negative);
        if old != self.threshold {
            if self.threshold > self.peak {
                self.pending = false;
                self.peak = self.threshold;
            } else if self.peak == old {
                self.peak = self.threshold;
                self.fresh = true;
            }
        }
    }

    pub fn set_thresholds(&mut self, t: Thresholds) {
        if self.thresholds == t {
            return;
        }
        self.thresholds = t;
        self.threshold = t.side(self.negative);
        if self.threshold < self.peak * 0.8 {
            self.fresh = true;
        }
        self.peak = self.peak.max(self.threshold);
        self.pending = false;
    }

    pub fn reset(&mut self) {
        self.pending = false;
        self.fresh = true;
        self.peak = self.threshold;
        self.peak_time_ns = 0;
        self.peak_level = 0;
        self.in_backoff = false;
        self.last_emit_ns = 0;
        self.last_level = 0;
        self.last_positive = true;
    }

    fn mark_peak(&mut self, peak: f64, now_ns: i64, level: i32) {
        self.peak = peak;
        self.peak_time_ns = now_ns;
        self.peak_level = level;
    }

    pub fn update(&mut self, now_ns: i64, v: f64, level: i32) -> Option<VolumeSignal> {
        let mut signal = None;
        let abs = v.abs();
        if crossed_zero(self.negative, v) {
            if self.pending {
                signal = self.emit(now_ns, v, level);
            }
            self.negative = !self.negative;
            self.threshold = self.thresholds.side(self.negative);
            self.pending = false;
            self.fresh = true;
            self.mark_peak(self.threshold, now_ns, level);
        }
        if abs > self.peak {
            self.mark_peak(abs, now_ns, level);
            if self.fresh {
                self.fresh = false;
                self.pending = true;
            }
        }
        if abs < self.peak * self.factor && self.pending {
            signal = self.emit(now_ns, v, level);
        }
        if abs < self.peak * (self.factor - 0.1).max(0.05) {
            self.mark_peak((abs * 1.2).max(self.threshold), now_ns, level);
            self.fresh = true;
        }
        signal
    }

    fn emit(&mut self, now_ns: i64, v: f64, level: i32) -> Option<VolumeSignal> {
        self.pending = false;
        let distance = level.wrapping_sub(self.last_level).wrapping_abs();
        let up = level > self.last_level;
        let moved_away = up != self.last_positive && distance >= self.backoff_levels;
        let mut suppressed = false;
        if self.in_backoff {
            if now_ns.wrapping_sub(self.backoff_since_ns) > self.backoff_ns {
                self.in_backoff = false;
            } else {
                suppressed = true;
                if !moved_away {
                    self.backoff_since_ns = now_ns;
                }
            }
        } else if now_ns.wrapping_sub(self.last_emit_ns) <= self.backoff_ns && !moved_away {
            suppressed = true;
            self.in_backoff = true;
            self.backoff_since_ns = now_ns;
        }
        self.last_emit_ns = now_ns;
        self.last_level = level;
        self.last_positive = v > 0.0;
        (!suppressed).then(|| {
            VolumeSignal::new(now_ns, self.negative, self.threshold, self.peak, self.peak_level, self.peak_time_ns)
        })
    }
}

#[derive(Debug, Clone)]
pub struct StopVolume {
    thresholds: Thresholds,
    threshold: f64,
    negative: bool,
    peak: f64,
    peak_time_ns: i64,
    peak_level: i32,
    pending: bool,
    fresh: bool,
}

impl StopVolume {
    pub fn new(thresholds: Thresholds) -> Self {
        Self {
            thresholds,
            threshold: thresholds.positive,
            negative: false,
            peak: thresholds.positive,
            peak_time_ns: 0,
            peak_level: 0,
            pending: false,
            fresh: true,
        }
    }

    pub fn set_thresholds(&mut self, t: Thresholds) {
        if self.thresholds == t {
            return;
        }
        self.thresholds = t;
        self.threshold = t.side(self.negative);
        if self.threshold < self.peak * 0.8 {
            self.fresh = true;
        }
        self.peak = self.peak.max(self.threshold);
        self.pending = false;
    }

    fn mark_peak(&mut self, peak: f64, now_ns: i64, level: i32) {
        self.peak = peak;
        self.peak_time_ns = now_ns;
        self.peak_level = level;
    }

    pub fn update(&mut self, now_ns: i64, v: f64, level: i32) -> Option<VolumeSignal> {
        let mut signal = None;
        let abs = v.abs();
        if crossed_zero(self.negative, v) {
            self.negative = !self.negative;
            self.threshold = self.thresholds.side(self.negative);
            self.pending = false;
            self.fresh = true;
            self.mark_peak(self.threshold, now_ns, level);
        }
        if abs > self.peak {
            self.mark_peak(abs, now_ns, level);
            if self.fresh {
                self.fresh = false;
                self.pending = true;
            }
        }
        if abs < self.peak * 0.9 && self.pending {
            self.pending = false;
            signal = Some(VolumeSignal::new(
                now_ns, v <= 0.0, self.threshold, self.peak, self.peak_level, self.peak_time_ns,
            ));
        }
        if abs < (self.threshold * 0.8).max(self.peak * 0.7) {
            self.mark_peak((abs * 1.3).max(self.threshold), now_ns, level);
            self.fresh = true;
        }
        signal
    }
}
