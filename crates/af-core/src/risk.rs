use crate::types::*;
use serde::Deserialize;
use std::collections::VecDeque;

const MS: i64 = 1_000_000;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct RiskConfig {
    pub max_order_qty: u32,
    pub max_position_qty: u32,
    pub max_ticks_from_last: i64,
    pub stale_data_ms: i64,
    pub max_orders_per_sec: usize,
    pub duplicate_ms: i64,
    pub max_daily_loss: f64,
    pub confirm_above_qty: u32,
}
impl Default for RiskConfig {
    fn default() -> Self {
        RiskConfig {
            max_order_qty: 2,
            max_position_qty: 4,
            max_ticks_from_last: 40,
            stale_data_ms: 5000,
            max_orders_per_sec: 5,
            duplicate_ms: 300,
            max_daily_loss: 1000.0,
            confirm_above_qty: 1,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RiskCtx {
    pub last_px: Option<Ticks>,
    pub last_ts: Nanos,
    pub net_qty: i32,
    pub working_same_side: u32,
    pub day_pnl: f64,
    pub order_plant_up: bool,
    pub pnl_plant_up: bool,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum Reject {
    #[error("trading disabled (kill switch): re-arm first")]
    Disarmed,
    #[error("order plant or PnL plant is not connected")]
    Disconnected,
    #[error("qty {0} above max_order_qty {1}")]
    OrderQty(u32, u32),
    #[error("zero quantity")]
    ZeroQty,
    #[error("position would reach {0}, above max_position_qty {1}")]
    PositionQty(u32, u32),
    #[error("no market data in the last {0} ms")]
    StaleData(i64),
    #[error("price {0} ticks from last, above max_ticks_from_last {1}")]
    PriceBand(i64, i64),
    #[error("more than {0} orders in 1 s")]
    Rate(usize),
    #[error("duplicate order within {0} ms")]
    Duplicate(i64),
    #[error("daily loss limit reached: only reducing orders allowed")]
    DailyLoss,
}

pub struct RiskGuard {
    pub cfg: RiskConfig,
    armed: bool,
    recent: VecDeque<Nanos>,
    last_req: Option<(OrderRequest, Nanos)>,
    first_sent: bool,
}

impl RiskGuard {
    pub fn new(cfg: RiskConfig) -> Self {
        RiskGuard { cfg, armed: true, recent: VecDeque::new(), last_req: None, first_sent: false }
    }

    pub fn armed(&self) -> bool {
        self.armed
    }
    pub fn disarm(&mut self) {
        self.armed = false;
    }
    pub fn rearm(&mut self) {
        self.armed = true;
    }

    pub fn needs_confirm(&self, req: &OrderRequest, live: bool) -> bool {
        req.qty > self.cfg.confirm_above_qty || (live && matches!(req.kind, OrderKind::Market)) || !self.first_sent
    }

    pub fn check(&mut self, req: &OrderRequest, ctx: &RiskCtx, now: Nanos) -> Result<(), Reject> {
        let c = &self.cfg;
        if !self.armed {
            return Err(Reject::Disarmed);
        }
        if !(ctx.order_plant_up && ctx.pnl_plant_up) {
            return Err(Reject::Disconnected);
        }
        if req.qty == 0 {
            return Err(Reject::ZeroQty);
        }
        if req.qty > c.max_order_qty {
            return Err(Reject::OrderQty(req.qty, c.max_order_qty));
        }
        let signed = req.side.sign() * req.qty as i32;
        let reduces = ctx.net_qty != 0 && ctx.net_qty.signum() != signed.signum() && req.qty as i32 <= ctx.net_qty.abs();
        if ctx.day_pnl <= -c.max_daily_loss && !reduces {
            return Err(Reject::DailyLoss);
        }
        let after = req.side.sign() * ctx.net_qty + (ctx.working_same_side + req.qty) as i32;
        if after > c.max_position_qty as i32 {
            return Err(Reject::PositionQty(after as u32, c.max_position_qty));
        }
        let last = match ctx.last_px {
            Some(p) if now - ctx.last_ts <= c.stale_data_ms * MS => p,
            _ => return Err(Reject::StaleData(c.stale_data_ms)),
        };
        let px = match req.kind {
            OrderKind::Market => None,
            OrderKind::Limit(p) | OrderKind::Stop(p) => Some(p),
            OrderKind::StopLimit { stop, limit } => Some(if (stop - last).abs() > (limit - last).abs() { stop } else { limit }),
        };
        if let Some(p) = px {
            let d = (p - last).abs();
            if d > c.max_ticks_from_last {
                return Err(Reject::PriceBand(d, c.max_ticks_from_last));
            }
        }
        if let Some((prev, t)) = &self.last_req {
            if prev.sym == req.sym && prev.side == req.side && prev.qty == req.qty && prev.kind == req.kind && now - t < c.duplicate_ms * MS {
                return Err(Reject::Duplicate(c.duplicate_ms));
            }
        }
        while self.recent.front().is_some_and(|&t| now - t >= 1000 * MS) {
            self.recent.pop_front();
        }
        if self.recent.len() >= c.max_orders_per_sec {
            return Err(Reject::Rate(c.max_orders_per_sec));
        }
        self.recent.push_back(now);
        self.last_req = Some((req.clone(), now));
        self.first_sent = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: Nanos = 1_000_000_000_000;
    fn ctx() -> RiskCtx {
        RiskCtx { last_px: Some(1000), last_ts: T0, net_qty: 0, working_same_side: 0, day_pnl: 0.0, order_plant_up: true, pnl_plant_up: true }
    }
    fn req(side: Side, qty: u32, kind: OrderKind) -> OrderRequest {
        OrderRequest { client_tag: "t".into(), account: "A".into(), sym: "ES".into(), side, qty, kind }
    }
    fn g() -> RiskGuard {
        RiskGuard::new(RiskConfig::default())
    }

    #[test]
    fn ok_order_passes() {
        assert_eq!(g().check(&req(Side::Buy, 1, OrderKind::Limit(990)), &ctx(), T0), Ok(()));
    }
    #[test]
    fn max_order_qty() {
        assert_eq!(g().check(&req(Side::Buy, 3, OrderKind::Market), &ctx(), T0), Err(Reject::OrderQty(3, 2)));
    }
    #[test]
    fn max_position_counts_working_orders() {
        let mut c = ctx();
        c.net_qty = 2;
        c.working_same_side = 1;
        assert_eq!(g().check(&req(Side::Buy, 2, OrderKind::Market), &c, T0), Err(Reject::PositionQty(5, 4)));
        assert_eq!(g().check(&req(Side::Sell, 2, OrderKind::Market), &c, T0), Ok(()));
    }
    #[test]
    fn price_band() {
        assert_eq!(g().check(&req(Side::Buy, 1, OrderKind::Limit(900)), &ctx(), T0), Err(Reject::PriceBand(100, 40)));
    }
    #[test]
    fn stale_data_blocks() {
        let r = req(Side::Buy, 1, OrderKind::Market);
        assert_eq!(g().check(&r, &ctx(), T0 + 6000 * MS), Err(Reject::StaleData(5000)));
        let mut c = ctx();
        c.last_px = None;
        assert_eq!(g().check(&r, &c, T0), Err(Reject::StaleData(5000)));
    }
    #[test]
    fn rate_limit_and_duplicate() {
        let mut gd = g();
        for i in 0..5 {
            assert_eq!(gd.check(&req(Side::Buy, 1, OrderKind::Limit(990 + i)), &ctx(), T0 + i * 10 * MS), Ok(()));
        }
        assert_eq!(gd.check(&req(Side::Buy, 1, OrderKind::Limit(996)), &ctx(), T0 + 60 * MS).unwrap_err(), Reject::Rate(5));
        assert_eq!(gd.check(&req(Side::Buy, 1, OrderKind::Limit(995)), &ctx(), T0 + 1100 * MS), Ok(()));
        let mut c = ctx();
        c.last_ts = T0 + 1100 * MS;
        assert_eq!(gd.check(&req(Side::Buy, 1, OrderKind::Limit(995)), &c, T0 + 1200 * MS), Err(Reject::Duplicate(300)));
    }
    #[test]
    fn daily_loss_allows_only_reducing() {
        let mut c = ctx();
        c.day_pnl = -1000.0;
        assert_eq!(g().check(&req(Side::Buy, 1, OrderKind::Market), &c, T0), Err(Reject::DailyLoss));
        c.net_qty = 1;
        assert_eq!(g().check(&req(Side::Sell, 1, OrderKind::Market), &c, T0), Ok(()));
        assert_eq!(g().check(&req(Side::Buy, 1, OrderKind::Market), &c, T0), Err(Reject::DailyLoss));
    }
    #[test]
    fn disconnect_and_kill_switch() {
        let mut c = ctx();
        c.pnl_plant_up = false;
        assert_eq!(g().check(&req(Side::Buy, 1, OrderKind::Market), &c, T0), Err(Reject::Disconnected));
        let mut gd = g();
        gd.disarm();
        assert_eq!(gd.check(&req(Side::Buy, 1, OrderKind::Market), &ctx(), T0), Err(Reject::Disarmed));
        gd.rearm();
        assert_eq!(gd.check(&req(Side::Buy, 1, OrderKind::Market), &ctx(), T0), Ok(()));
    }
    #[test]
    fn confirm_rules() {
        let mut gd = g();
        let one = req(Side::Buy, 1, OrderKind::Limit(990));
        assert!(gd.needs_confirm(&one, false));
        gd.check(&one, &ctx(), T0).unwrap();
        assert!(!gd.needs_confirm(&one, false));
        assert!(gd.needs_confirm(&req(Side::Buy, 2, OrderKind::Limit(990)), false));
        assert!(gd.needs_confirm(&req(Side::Buy, 1, OrderKind::Market), true));
    }
}
