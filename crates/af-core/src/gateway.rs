use crate::types::*;
use tokio::sync::mpsc::UnboundedReceiver;

#[derive(Debug, thiserror::Error)]
pub enum GwError {
    #[error("not connected")]
    NotConnected,
    #[error("unknown order {0}")]
    UnknownOrder(String),
    #[error("{0}")]
    Other(String),
}

pub trait OrderGateway: Send {
    fn submit(&mut self, req: OrderRequest) -> Result<(), GwError>;
    fn modify(&mut self, basket_id: &str, qty: u32, kind: OrderKind) -> Result<(), GwError>;
    fn cancel(&mut self, basket_id: &str) -> Result<(), GwError>;
    fn cancel_all(&mut self, account: &str) -> Result<(), GwError>;
    fn flatten(&mut self, account: &str, sym: &SymbolId) -> Result<(), GwError>;
    fn events(&mut self) -> Option<UnboundedReceiver<GwEvent>>;
    fn on_md(&mut self, _ev: &MdEvent) {}
}
