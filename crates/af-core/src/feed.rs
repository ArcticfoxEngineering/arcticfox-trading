use crate::types::*;
use tokio::sync::mpsc::UnboundedReceiver;

#[derive(Debug, thiserror::Error)]
pub enum FeedError {
    #[error("not connected")]
    NotConnected,
    #[error("{0}")]
    Other(String),
}

pub trait MarketDataFeed: Send {
    fn subscribe(&mut self, sym: &SymbolId, depth: bool) -> Result<(), FeedError>;
    fn unsubscribe(&mut self, sym: &SymbolId) -> Result<(), FeedError>;
    fn request_history(&mut self, sym: &SymbolId, kind: Hist, from: Nanos, to: Nanos) -> Result<(), FeedError>;
    fn events(&mut self) -> Option<UnboundedReceiver<MdEvent>>;
    fn pump(&mut self) {}
}
