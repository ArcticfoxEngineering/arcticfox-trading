
#[derive(Debug, Clone, Copy)]
pub struct Params {
    pub k_period: usize,
    pub d_period: usize,
    pub slowing: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self { k_period: 15, d_period: 9, slowing: 9 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub main: f64,
    pub signal: f64,
}

#[derive(Debug, Clone)]
pub struct Stochastic {
    params: Params,
    high: Vec<f64>,
    low: Vec<f64>,
    close: Vec<f64>,
    highest: Vec<f64>,
    lowest: Vec<f64>,
    main: Vec<f64>,
}

impl Stochastic {
    pub fn new(params: Params) -> Self {
        let seed = vec![0.0];
        Self {
            params,
            high: seed.clone(),
            low: seed.clone(),
            close: seed.clone(),
            highest: seed.clone(),
            lowest: seed.clone(),
            main: seed,
        }
    }

    pub fn push_bar(&mut self, high: f64, low: f64, close: f64) -> Option<Point> {
        self.high.push(high);
        self.low.push(low);
        self.close.push(close);
        self.highest.push(high);
        self.lowest.push(low);
        self.main.push(0.0);
        let Params { k_period, d_period, slowing } = self.params;
        if self.close.len() <= k_period + d_period + slowing {
            return None;
        }
        let k = self.high.len() - 1;
        for i in k.checked_sub(1 + k_period)?..=k {
            if self.lowest[k] > self.low[i] {
                self.lowest[k] = self.low[i];
            }
            if self.highest[k] < self.high[i] {
                self.highest[k] = self.high[i];
            }
        }
        let (mut above_low, mut range) = (0.0, 0.0);
        for i in k.checked_sub(1 + slowing)?..=k {
            above_low += self.close[i] - self.lowest[i];
            range += self.highest[i] - self.lowest[i];
        }
        self.main[k] = if range == 0.0 { 100.0 } else { above_low / range * 100.0 };
        let sum: f64 = self.main[k.checked_sub(1 + d_period)?..=k].iter().fold(0.0, |a, &b| a + b);
        Some(Point { main: self.main[k], signal: sum / d_period as f64 })
    }
}
