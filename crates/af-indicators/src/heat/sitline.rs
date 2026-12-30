
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Sum,
    Sliding,
    Exponential,
    Reset,
    SumSameSide,
}

pub struct Accumulator {
    method: Method,
    legacy: bool,
    span: i64,
    sum: f64,
    time: i64,
    expiring: VecDeque<(i64, f64)>,
}

fn signum(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v.signum() }
}

impl Accumulator {
    pub fn new(method: Method, span_ns: i64, legacy: bool) -> Self {
        Self { method, legacy, span: span_ns.max(1), sum: 0.0, time: 0, expiring: VecDeque::new() }
    }

    pub fn push(&mut self, now: i64, value: f64, out: &mut Vec<(i64, f64)>) {
        let real = !value.is_nan();
        match self.method {
            Method::Sum | Method::SumSameSide => {
                if !real {
                    return;
                }
                if self.method == Method::SumSameSide && signum(value) != signum(self.sum) {
                    self.sum = 0.0;
                }
                if value != 0.0 {
                    self.sum += value;
                    out.push((now, self.sum));
                }
            }
            Method::Sliding => {
                while let Some(&(at, old)) = self.expiring.front().filter(|e| e.0 <= now) {
                    self.expiring.pop_front();
                    self.sum -= old;
                    out.push((at, self.sum));
                }
                if real {
                    self.sum += value;
                    out.push((now, self.sum));
                    self.expiring.push_back((now.saturating_add(self.span), value));
                }
            }
            Method::Exponential => {
                if self.legacy && !real {
                    return;
                }
                if self.time == 0 && real {
                    (self.time, self.sum) = (now, value);
                    out.push((now, value));
                    return;
                }
                let rate = std::f64::consts::LN_2 / self.span as f64;
                if self.legacy {
                    let second = (-rate * 1e9).exp();
                    while now - self.time > 1_000_000_000 {
                        self.sum *= second;
                        self.time += 1_000_000_000;
                        out.push((self.time, self.sum));
                    }
                }
                if self.sum != 0.0 {
                    self.sum *= (rate * 0i64.min(self.time - now) as f64).exp();
                }
                if real {
                    self.sum += value;
                }
                self.time = now;
                out.push((now, self.sum));
            }
            Method::Reset => {
                if self.time == 0 {
                    self.time = self.span.wrapping_mul((now as f64 / self.span as f64).ceil() as i64);
                }
                if now >= self.time {
                    if self.sum != 0.0 || self.legacy {
                        self.sum = 0.0;
                        out.push((now, 0.0));
                    }
                    self.time = self.time.wrapping_add(self.span);
                }
                if real {
                    self.sum += value;
                    out.push((now, self.sum));
                }
            }
        }
    }
}
