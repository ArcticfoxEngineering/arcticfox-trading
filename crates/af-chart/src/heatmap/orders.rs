use af_core::Nanos;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    pub ask: bool,
    pub px: i32,
    pub qty: u32,
}

#[derive(Default)]
pub struct Book {
    live: HashMap<u64, Order>,
}

impl Book {
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
    pub fn clear(&mut self) {
        self.live.clear();
    }
    pub fn get(&self, id: u64) -> Option<&Order> {
        self.live.get(&id)
    }
    pub fn all(&self) -> impl Iterator<Item = (u64, &Order)> {
        self.live.iter().map(|(k, v)| (*k, v))
    }
    pub fn order(&mut self, _ts: Nanos, id: u64, delete: bool, ask: bool, px: i32, qty: u32) {
        if delete || qty == 0 {
            self.live.remove(&id);
            return;
        }
        let px = match (px, self.live.get(&id)) { (i32::MIN, Some(o)) => o.px, (i32::MIN, None) => return, _ => px };
        self.live.insert(id, Order { ask, px, qty });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_without_a_price_stays_where_it_was() {
        let mut b = Book::default();
        b.order(0, 1, false, false, i32::MIN, 3);
        assert!(b.is_empty());
        b.order(0, 1, false, false, 10, 3);
        b.order(0, 1, false, false, i32::MIN, 2);
        assert_eq!(b.get(1), Some(&Order { ask: false, px: 10, qty: 2 }));
        b.order(0, 1, true, false, i32::MIN, 0);
        assert!(b.is_empty());
    }
}
