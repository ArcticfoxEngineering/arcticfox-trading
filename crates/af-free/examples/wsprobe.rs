use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (mut ws, _) = tokio_tungstenite::connect_async(a[0].as_str()).await.expect("connect");
    for m in &a[2..] { ws.send(Message::text(m.clone())).await.expect("send"); }
    let end = tokio::time::Instant::now() + std::time::Duration::from_secs(a[1].parse().unwrap());
    let mut n = 0;
    while let Ok(Some(Ok(m))) = tokio::time::timeout_at(end, ws.next()).await {
        n += 1;
        if n <= 6 { println!("{}", m.to_string().chars().take(330).collect::<String>()); }
    }
    println!("{n} messages");
}
