use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Params(pub Vec<(String, String)>);

impl Params {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        match self.0.iter_mut().find(|(k, _)| k == name) {
            Some(pair) => pair.1 = value,
            None => self.0.push((name.to_string(), value)),
        }
    }
}

pub type ParamsHook =
    Arc<dyn Fn(Params) -> Pin<Box<dyn Future<Output = Params> + Send>> + Send + Sync>;

#[derive(Clone)]
pub struct ProxyOptions {
    pub restore_params: bool,
    pub refresh_params: Option<ParamsHook>,
    pub refresh_timeout: Duration,
}

impl Default for ProxyOptions {
    fn default() -> Self {
        Self {
            restore_params: true,
            refresh_params: None,
            refresh_timeout: Duration::from_secs(10),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ProxyEvent {
    Connected {
        conn: u64,
        peer: SocketAddr,
    },
    Login {
        conn: u64,
        repeat: bool,
        restored: bool,
    },
    Closed(CloseReport),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Client,
    Server,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Eof,
    ReadError(io::ErrorKind),
    WriteError(io::ErrorKind),
}

#[derive(Debug, Clone)]
pub struct CloseReport {
    pub conn: u64,
    pub first: Side,
    pub client: End,
    pub server: End,
    pub gap: Duration,
    pub lifetime: Duration,
    pub sent: u64,
    pub received: u64,
    pub client_goodbye: bool,
    pub logged_in: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseKind {
    ClientLeft,
    ServerClosed,
    Lost,
}

impl CloseReport {
    pub fn kind(&self) -> CloseKind {
        CloseKind::Lost
    }
}

pub struct Proxy {
    addr: SocketAddr,
}

/// Stub implementation. Release builds replace this crate with the real session bridge via CI
/// (see scripts/inject-modules.sh); here it never starts, so connections go directly.
impl Proxy {
    pub async fn start(
        _upstream: impl Into<String>,
        _options: ProxyOptions,
    ) -> io::Result<(Proxy, mpsc::UnboundedReceiver<ProxyEvent>)> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "session bridge not built in",
        ))
    }

    pub async fn start_on(
        _listen: SocketAddr,
        _upstream: impl Into<String>,
        _options: ProxyOptions,
    ) -> io::Result<(Proxy, mpsc::UnboundedReceiver<ProxyEvent>)> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "session bridge not built in",
        ))
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }
}
