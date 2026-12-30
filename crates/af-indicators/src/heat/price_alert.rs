
use crate::heat::host::{point, Module, Out};

struct Alert {
    price: i32,
    enabled: bool,
}

struct Watch {
    id: usize,
    price: i32,
    armed: bool,
    below: bool,
}

#[derive(Default)]
pub struct PriceAlerts {
    alerts: Vec<Alert>,
    watched: Vec<Watch>,
    buy: i32,
    sell: i32,
}

impl PriceAlerts {
    pub fn new(prices: &[i32]) -> Self {
        let mut s = Self::default();
        for &price in prices {
            s.add(price);
        }
        s
    }

    pub fn add(&mut self, price: i32) -> usize {
        self.alerts.push(Alert { price, enabled: true });
        self.reload();
        self.alerts.len() - 1
    }

    pub fn enabled(&self, id: usize) -> bool {
        self.alerts.get(id).is_some_and(|a| a.enabled)
    }

    fn reload(&mut self) {
        self.watched.clear();
        for id in 0..self.alerts.len() {
            let Alert { price, enabled } = self.alerts[id];
            if !enabled {
                continue;
            }
            let (buy, sell) = (self.buy, self.sell);
            if price <= buy && price >= sell {
                self.alerts[id].enabled = false;
                self.reload();
            } else if price > buy || price < sell {
                let armed = buy != 0 && sell != 0;
                self.watched.push(Watch { id, price, armed, below: armed && price < sell });
            }
        }
    }

    pub fn trade(&mut self, price: i32, bid_aggressor: bool, out: &mut Out) {
        let last = if bid_aggressor { &mut self.buy } else { &mut self.sell };
        if *last == price {
            return;
        }
        *last = price;
        let (buy, sell) = (self.buy, self.sell);
        if buy == 0 || sell == 0 {
            return;
        }
        let mut fired = Vec::new();
        self.watched.retain_mut(|w| {
            if !w.armed {
                w.armed = true;
                w.below = w.price < sell;
            }
            let hit = if w.below { sell <= w.price } else { buy >= w.price };
            if hit {
                fired.push((w.id, w.price, w.below));
            }
            !hit
        });
        for (id, price, below) in fired {
            if !self.alerts[id].enabled {
                continue;
            }
            self.alerts[id].enabled = false;
            self.reload();
            point(out, if below { "price_alert.bid" } else { "price_alert.ask" }, f64::from(price));
        }
    }
}

impl Module for PriceAlerts {
    fn interval_ns(&self) -> Option<i64> {
        None
    }
    fn on_price_scale(&self) -> bool {
        true
    }
    fn on_aggressor_trade(&mut self, price: f64, _size: i32, bid_aggressor: bool, out: &mut Out) {
        self.trade(price as i32, bid_aggressor, out);
    }
}
