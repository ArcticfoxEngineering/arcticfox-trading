#[derive(Debug, Clone)]
pub struct RollingCountWindow {
    buckets: Vec<i32>,
    next: usize,
}

impl RollingCountWindow {
    pub fn new(buckets: usize) -> Self {
        assert!(buckets > 0, "bucket count must be positive");
        Self { buckets: vec![0; buckets], next: 0 }
    }

    pub fn push(&mut self, count: i32) {
        self.buckets[self.next] = count;
        self.next = (self.next + 1) % self.buckets.len();
    }

    pub fn resize(&mut self, len: usize) {
        assert!(len > 0, "bucket count must be positive");
        let old = self.buckets.len();
        if len == old {
            return;
        }
        let mut resized = vec![0; len];
        for i in 0..old {
            resized[i % len] = self.buckets[(self.next + i) % old];
        }
        self.buckets = resized;
        self.next = old % len;
    }

    pub fn clear(&mut self) {
        self.buckets.fill(0);
        self.next = 0;
    }

    pub fn sum(&self) -> i32 {
        self.buckets.iter().fold(0, |a, &b| a.wrapping_add(b))
    }

    pub fn mean(&self) -> f64 {
        f64::from(self.sum()) / self.buckets.len() as f64
    }
}
