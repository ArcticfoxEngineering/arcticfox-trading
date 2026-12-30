use serde_json::Value;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
#[cfg(windows)]
use tokio_native_tls::TlsStream;
#[cfg(not(windows))]
use tokio_rustls::client::TlsStream;

const WAIT: Duration = Duration::from_secs(20);
const MOST: usize = 64 << 20;

#[derive(Default)]
pub struct Http {
    host: String,
    s: Option<TlsStream<TcpStream>>,
    rest: Vec<u8>,
    pub patience: Option<Duration>,
    pub head: String,
    home: String,
}

type Answer = (u16, Option<String>, Vec<u8>);

#[cfg(windows)]
async fn secure(h: &str, tcp: TcpStream) -> Result<TlsStream<TcpStream>, String> {
    tokio_native_tls::TlsConnector::from(native_tls::TlsConnector::new().map_err(|e| e.to_string())?).connect(h, tcp).await.map_err(|e| e.to_string())
}
#[cfg(not(windows))]
#[allow(deprecated)] // ring only lacks the post-quantum key exchange, aws-lc needs a C build of its own
async fn secure(h: &str, tcp: TcpStream) -> Result<TlsStream<TcpStream>, String> {
    use tokio_rustls::{rustls, TlsConnector};
    static CONFIG: std::sync::LazyLock<std::sync::Arc<rustls::ClientConfig>> = std::sync::LazyLock::new(|| {
        let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let ring = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        std::sync::Arc::new(rustls::ClientConfig::builder_with_provider(ring).with_safe_default_protocol_versions().unwrap().with_root_certificates(roots).with_no_client_auth())
    });
    let name = rustls::pki_types::ServerName::try_from(h.to_string()).map_err(|e| e.to_string())?;
    TlsConnector::from(CONFIG.clone()).connect(name, tcp).await.map_err(|e| e.to_string())
}

impl Http {
    pub async fn json(&mut self, url: &str, body: Option<&str>) -> Result<Value, String> {
        let b = self.get(url, body).await?;
        serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", host(url)))
    }
    pub async fn get(&mut self, url: &str, body: Option<&str>) -> Result<Vec<u8>, String> {
        let mut url = url.to_string();
        self.home = host(&url).to_string();
        for _ in 0..4 {
            let (code, to, b) = tokio::time::timeout(self.patience.unwrap_or(WAIT), self.once(&url, body)).await.unwrap_or_else(|_| Err("no answer in time".into())).map_err(|e| { self.s = None; format!("{}: {e}", host(&url)) })?;
            match (code, to) {
                (200..=299, _) => return Ok(b),
                (301 | 302 | 307 | 308, Some(t)) => url = if t.starts_with('/') { format!("https://{}{t}", host(&url)) } else { t },
                _ => return Err(format!("{} answered {code}: {}", host(&url), String::from_utf8_lossy(&b).chars().filter(|c| !c.is_control()).take(160).collect::<String>())),
            }
        }
        Err(format!("{}: too many redirections", host(&url)))
    }
    async fn once(&mut self, url: &str, body: Option<&str>) -> Result<Answer, String> {
        if !url.starts_with("https://") || url.chars().any(|c| c.is_control() || c == ' ') { return Err("not an address".into()); }
        let h = host(url).to_string();
        let path = url.strip_prefix("https://").and_then(|u| u.find('/').map(|i| &u[i..])).unwrap_or("/");
        let more = if self.home == h { self.head.as_str() } else { "" };
        let more = if more.contains("Accept: ") { more.to_string() } else { format!("Accept: */*\r\n{more}") };
        let req = match body {
            None => format!("GET {path} HTTP/1.1\r\nHost: {h}\r\nUser-Agent: Arcticfox\r\n{more}Accept-Encoding: identity\r\n\r\n"),
            Some(b) => format!("POST {path} HTTP/1.1\r\nHost: {h}\r\nUser-Agent: Arcticfox\r\n{more}Accept-Encoding: identity\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{b}", b.len()),
        };
        let kept = self.s.is_some() && self.host == h;
        if kept { if let Ok(a) = self.talk(&req).await { return Ok(a); } }
        self.rest.clear();
        let tcp = TcpStream::connect((h.as_str(), 443)).await.map_err(|e| e.to_string())?;
        let _ = tcp.set_nodelay(true);
        self.s = Some(secure(&h, tcp).await?);
        self.host = h;
        self.talk(&req).await
    }
    async fn more(&mut self) -> Result<usize, String> {
        let n = self.s.as_mut().ok_or("closed")?.read_buf(&mut self.rest).await.map_err(|e| e.to_string())?;
        if self.rest.len() > MOST { return Err("the answer is too long".into()); }
        Ok(n)
    }
    async fn line(&mut self) -> Result<String, String> {
        loop {
            if let Some(i) = self.rest.windows(2).position(|w| w == b"\r\n") {
                let l = String::from_utf8_lossy(&self.rest[..i]).into_owned();
                self.rest.drain(..i + 2);
                return Ok(l);
            }
            if self.more().await? == 0 { return Err("the connection was closed".into()); }
        }
    }
    async fn take(&mut self, n: usize) -> Result<Vec<u8>, String> {
        if n > MOST { return Err("the answer is too long".into()); }
        while self.rest.len() < n { if self.more().await? == 0 { return Err("the connection was closed".into()); } }
        let b = self.rest.drain(..n).collect();
        Ok(b)
    }
    async fn talk(&mut self, req: &str) -> Result<Answer, String> {
        self.s.as_mut().ok_or("closed")?.write_all(req.as_bytes()).await.map_err(|e| e.to_string())?;
        let code = self.line().await?.split(' ').nth(1).and_then(|c| c.parse().ok()).ok_or("not an HTTP answer")?;
        let (mut len, mut chunked, mut close, mut to) = (None, false, false, None);
        loop {
            let l = self.line().await?;
            let Some((k, v)) = l.split_once(':') else { break };
            let v = v.trim();
            match k.to_ascii_lowercase().as_str() {
                "content-length" => len = v.parse::<usize>().ok(),
                "transfer-encoding" => chunked = v.eq_ignore_ascii_case("chunked"),
                "connection" => close = v.eq_ignore_ascii_case("close"),
                "location" => to = Some(v.to_string()),
                _ => {}
            }
        }
        let body = if chunked {
            let mut b = vec![];
            loop {
                let n = usize::from_str_radix(self.line().await?.split(';').next().unwrap_or("").trim(), 16).map_err(|_| "bad chunk")?;
                b.extend(self.take(n).await?);
                self.line().await?;
                if n == 0 { break; }
                if b.len() > MOST { return Err("the answer is too long".into()); }
            }
            b
        } else if let Some(n) = len { self.take(n).await? } else if code == 204 { vec![] } else {
            while self.more().await? > 0 {}
            close = true;
            std::mem::take(&mut self.rest)
        };
        if close { self.s = None; }
        Ok((code, to, body))
    }
}

pub fn host(url: &str) -> &str {
    url.split("://").nth(1).unwrap_or(url).split(['/', '?']).next().unwrap_or("")
}
