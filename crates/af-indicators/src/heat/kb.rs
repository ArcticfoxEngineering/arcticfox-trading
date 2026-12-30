
#[derive(Debug, Clone, Copy)]
pub struct KbSettings {
    pub payup_size: i32,
    pub payup_chases: i32,
    pub trailing: bool,
    pub break_even: bool,
    pub trail_trigger: i32,
    pub trail_offset: i32,
    pub break_even_trigger: i32,
    pub break_even_offset: i32,
}

impl Default for KbSettings {
    fn default() -> Self {
        Self {
            payup_size: 50,
            payup_chases: 1,
            trailing: false,
            break_even: false,
            trail_trigger: 4,
            trail_offset: 3,
            break_even_trigger: 4,
            break_even_offset: 1,
        }
    }
}

#[derive(Debug, Default)]
pub struct SessionVwap {
    buy_volume: i64,
    sell_volume: i64,
    buy_turnover: f64,
    sell_turnover: f64,
}

impl SessionVwap {
    pub fn trade(&mut self, price: f64, size: i32, buy: bool) -> f64 {
        if buy {
            self.buy_volume += i64::from(size);
            self.buy_turnover += f64::from(size) * price;
        } else {
            self.sell_volume += i64::from(size);
            self.sell_turnover += f64::from(size) * price;
        }
        (self.buy_turnover + self.sell_turnover) / (self.buy_volume + self.sell_volume) as f64
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone)]
pub struct Resting {
    pub id: String,
    pub is_buy: bool,
    pub is_stop: bool,
    pub price: f64,
    pub unfilled: i32,
    pub chases: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Move { id: String, price: i32 },
    Resize { id: String, size: i32 },
    Cancel { id: String },
}

pub fn pay_up(s: &KbSettings, limits: &mut [Resting], bid: i32, bid_size: i32, ask: i32, ask_size: i32) -> Vec<Action> {
    let mut actions = Vec::new();
    for o in limits.iter_mut().filter(|o| !o.is_stop) {
        let resting_at_best = if o.is_buy { f64::from(bid) == o.price } else { f64::from(ask) == o.price };
        let opposite = if o.is_buy { ask_size } else { bid_size };
        if resting_at_best && ask - bid == 1 && opposite <= s.payup_size && o.chases <= s.payup_chases {
            o.chases += 1;
            actions.push(Action::Move { id: o.id.clone(), price: if o.is_buy { ask } else { bid } });
        }
    }
    actions
}

#[derive(Debug, Default)]
pub struct StopTrailer {
    previous: (i32, i32),
}

impl StopTrailer {
    pub fn bbo(&mut self, s: &KbSettings, stops: &[Resting], position: i32, average: f64, bid: i32, ask: i32) -> Vec<Action> {
        let mut actions = Vec::new();
        if bid == self.previous.0 || ask == self.previous.1 {
            return actions;
        }
        self.previous = (bid, ask);
        if position == 0 {
            return actions;
        }
        let (fbid, fask) = (f64::from(bid), f64::from(ask));
        let [trigger, offset, be_trigger, be_offset] =
            [s.trail_trigger, s.trail_offset, s.break_even_trigger, s.break_even_offset].map(f64::from);
        for o in stops.iter().filter(|o| o.is_stop) {
            let stop = o.price;
            let locked = if o.is_buy { average - stop >= be_offset } else { stop - average >= be_offset };
            let reached = if o.is_buy { average - fask >= be_trigger } else { fbid - average >= be_trigger };
            let even = (if o.is_buy { average - be_offset } else { average + be_offset }) as i32;
            let trailing = s.trailing && if o.is_buy { fask <= average - trigger } else { fbid >= average + trigger };
            let price = if trailing {
                if o.is_buy {
                    (!(stop <= fask + offset)).then_some(ask + s.trail_offset)
                } else {
                    (!(stop >= fbid - offset)).then_some(bid - s.trail_offset)
                }
            } else {
                (s.break_even && !locked && reached).then_some(even)
            };
            if let Some(price) = price {
                actions.push(Action::Move { id: o.id.clone(), price });
            }
        }
        actions
    }
}

pub fn resize_bracket(orders: &[Resting], position: i32) -> Vec<Action> {
    let mut cancel = Vec::new();
    let mut stops = 0i32;
    for o in orders {
        if position != 0 && o.is_buy == (position > 0) {
            cancel.push(o.id.clone());
        } else if position != 0 && o.is_stop {
            stops += o.unfilled;
        }
    }
    let mut actions = Vec::new();
    if stops >= position {
        let mut surplus = stops - position.abs();
        let mut done = false;
        for o in orders {
            let exit = position > 0 && !o.is_buy || position < 0 && o.is_buy;
            if !exit || !o.is_stop || done {
                continue;
            }
            if surplus == o.unfilled {
                cancel.push(o.id.clone());
                done = true;
            } else if surplus < o.unfilled {
                actions.push(Action::Resize { id: o.id.clone(), size: o.unfilled - surplus });
                done = true;
            } else {
                cancel.push(o.id.clone());
                surplus -= o.unfilled;
            }
        }
    }
    actions.extend(cancel.into_iter().map(|id| Action::Cancel { id }));
    actions
}
