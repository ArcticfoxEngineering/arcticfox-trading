
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub order_id: Option<String>,
    pub is_bid: bool,
    pub price: f64,
    pub size: i32,
    pub iceberg: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Consolidated {
    pub aggressor_id: String,
    pub buy: bool,
    pub stop: bool,
    pub price: f64,
    pub size: i32,
    pub fills: Vec<Fill>,
}

struct Pending {
    aggressor_id: String,
    buy: bool,
    stop: bool,
    size: i32,
    turnover: f64,
    fills: Vec<(Option<(String, bool)>, f64, i32)>,
}

#[derive(Default)]
pub struct Consolidator {
    orders: HashMap<String, (bool, bool)>,
    pending: Option<Pending>,
}

fn known(id: &str) -> &str {
    if id.is_empty() {
        "0"
    } else {
        id
    }
}

impl Consolidator {
    pub fn flush(&mut self) -> Option<Consolidated> {
        let p = self.pending.take()?;
        let fills = p
            .fills
            .into_iter()
            .map(|(order, price, size)| match order {
                Some((id, is_bid)) => {
                    let iceberg = self.orders.get(&id).is_some_and(|o| o.1);
                    Fill { order_id: Some(id), is_bid, price, size, iceberg }
                }
                None => Fill { order_id: None, is_bid: false, price, size, iceberg: false },
            })
            .collect();
        let price = p.turnover / f64::from(p.size);
        Some(Consolidated { aggressor_id: p.aggressor_id, buy: p.buy, stop: p.stop, price, size: p.size, fills })
    }

    pub fn send(&mut self, id: &str, is_bid: bool) -> Option<Consolidated> {
        let done = self.flush();
        self.orders.insert(id.to_string(), (is_bid, false));
        done
    }

    pub fn replace(&mut self) -> Option<Consolidated> {
        self.flush()
    }

    pub fn cancel(&mut self, id: &str) -> Option<Consolidated> {
        let done = self.flush();
        self.orders.remove(id);
        done
    }

    pub fn mark_stop(&mut self) {
        if let Some(p) = &mut self.pending {
            p.stop = true;
        }
    }

    pub fn mark_iceberg(&mut self, id: &str) {
        if let Some(o) = self.orders.get_mut(id) {
            o.1 = true;
        }
    }

    pub fn trade(&mut self, price: f64, size: i32, buy: bool, aggressor_id: &str, passive_id: &str) -> Option<Consolidated> {
        if size <= 0 {
            return None;
        }
        let aggressor = known(aggressor_id);
        let done = if self.pending.as_ref().is_some_and(|p| p.aggressor_id != aggressor) { self.flush() } else { None };
        let order = self.orders.get(known(passive_id)).map(|o| (known(passive_id).to_string(), o.0));
        let p = self.pending.get_or_insert_with(|| Pending {
            aggressor_id: aggressor.to_string(),
            buy,
            stop: false,
            size: 0,
            turnover: 0.0,
            fills: Vec::new(),
        });
        p.fills.push((order, price, size));
        p.size += size;
        p.turnover += f64::from(size) * price;
        done
    }
}
