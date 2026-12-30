use af_core::config::Rithmic as Login;
use af_core::*;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

pub mod symbols;
pub use symbols::Product;

pub const FORCED: &str = "Forced logout. ";
pub const DENIED: &str = "Permission denied (code 13). ";
const MISSING: &str = "This build was made without the Rithmic connection.";

pub fn rapi_systems() -> &'static [(&'static str, Vec<&'static str>)] {
    static ALL: std::sync::LazyLock<Vec<(&str, Vec<&str>)>> = std::sync::LazyLock::new(|| vec![("Rithmic Paper Trading", vec!["Default"])]);
    &ALL
}
pub fn rapi_gateways(system: &str) -> &'static [&'static str] {
    rapi_systems().iter().find(|x| x.0 == system).map_or(&[], |x| &x.1)
}
pub fn rapi_params(_system: &str, _gateway: &str) -> Result<(), String> { Ok(()) }

#[derive(Clone)]
pub struct RithmicClient {
    pub server: String,
    pub via: String,
}
impl RithmicClient {
    pub fn connect_server(_l: &Login, _gateway: &str, _timeout: Duration) -> Result<RithmicClient, String> { Err(MISSING.into()) }
    pub fn products(&self) -> (Vec<String>, Arc<Vec<Product>>) { Default::default() }
    pub fn notes(&self) -> Vec<String> { vec![] }
    pub fn listed(&self) -> bool { true }
    pub fn ask_tick(&self, _sym: &str) {}
    pub fn tick(&self, _sym: &str) -> Option<f64> { None }
    pub fn set_products(&self, _v: Vec<Product>) {}
    pub fn ask_product(&self, _code: &str, _exchange: &str) {}
    pub fn survey(&self, _v: Vec<(String, String)>) {}
    pub fn list_all(&self) {}
    pub fn resolve(&self, _text: &str, _known: &[(String, String)]) -> Option<String> { None }
    pub fn hint(&self, _sym: &str, _tick: f64) {}
    pub fn ask_options(&self, _sym: &str, _days: i64) {}
    pub fn quote_options(&self, _sym: &str, _spot: f64) {}
    pub fn options_quoted(&self, _sym: &str) -> Nanos { 0 }
    pub fn option_trades(&self, _sym: &str) -> Vec<OptTrade> { vec![] }
    pub fn denied(&self, _sym: &str) -> bool { false }
    pub fn watch_orders(&self, _sym: &str, _on: bool) {}
    pub fn options(&self, _sym: &str) -> (Vec<Opt>, Nanos, String) { (vec![], 0, MISSING.into()) }
    pub fn search(&self, _text: &str) {}
    pub fn found(&self) -> (Vec<Found>, bool) { (vec![], true) }
    pub fn down(&self) -> Option<String> { Some(MISSING.into()) }
    pub fn feed(&self) -> RithmicFeed { RithmicFeed }
    pub fn close(&self) {}
}

pub struct RithmicFeed;
impl MarketDataFeed for RithmicFeed {
    fn subscribe(&mut self, _sym: &SymbolId, _depth: bool) -> Result<(), FeedError> { Err(FeedError::NotConnected) }
    fn unsubscribe(&mut self, _sym: &SymbolId) -> Result<(), FeedError> { Err(FeedError::NotConnected) }
    fn request_history(&mut self, _sym: &SymbolId, _kind: Hist, _from: Nanos, _to: Nanos) -> Result<(), FeedError> { Err(FeedError::NotConnected) }
    fn events(&mut self) -> Option<UnboundedReceiver<MdEvent>> { None }
}
