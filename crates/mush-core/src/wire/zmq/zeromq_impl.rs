//! Windows backend: `zeromq` over TCP loopback. `inproc://` names are mapped
//! to ephemeral 127.0.0.1 ports by `Context`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use zeromq::{
    DealerSocket, PubSocket, RouterSocket, Socket, SocketRecv, SocketSend, SubSocket, ZmqMessage,
};

use crate::transport::Command;
use crate::transport::update::EngineUpdate;

#[derive(Debug)]
pub struct TransportError(pub String);

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for TransportError {}
impl From<zeromq::ZmqError> for TransportError {
    fn from(e: zeromq::ZmqError) -> Self {
        Self(e.to_string())
    }
}

/// Owns the logical-name registry. Clones share it, like `tmq::Context`.
#[derive(Debug, Default, Clone)]
pub struct Context {
    names: Arc<Mutex<HashMap<String, String>>>,
}

impl Context {
    pub fn new() -> Self {
        Self::default()
    }

    fn register(&self, logical: &str, real: String) {
        self.names.lock().unwrap().insert(logical.to_owned(), real);
    }

    fn resolve(&self, addr: &str) -> Result<String, TransportError> {
        if !addr.starts_with("inproc://") {
            return Ok(addr.to_owned());
        }
        self.names
            .lock()
            .unwrap()
            .get(addr)
            .cloned()
            .ok_or_else(|| TransportError(format!("{addr} is not bound in this context")))
    }
}

fn message(payload: Vec<u8>) -> Result<ZmqMessage, String> {
    // Same layout as the Unix side: [empty, payload].
    ZmqMessage::try_from(vec![Bytes::new(), Bytes::from(payload)])
        .map_err(|_| "empty message".to_string())
}

fn decode<T: serde::de::DeserializeOwned>(msg: &ZmqMessage, idx: usize) -> Option<T> {
    rmp_serde::from_slice(msg.get(idx)?).ok()
}

async fn connect_dealer(ctx: &Context, addr: &str) -> Result<DealerSocket, TransportError> {
    let mut s = DealerSocket::new();
    s.connect(&ctx.resolve(addr)?).await?;
    Ok(s)
}

async fn connect_sub(ctx: &Context, addr: &str) -> Result<SubSocket, TransportError> {
    let mut s = SubSocket::new();
    s.connect(&ctx.resolve(addr)?).await?;
    s.subscribe("").await?;
    Ok(s)
}

// ---- client -------------------------------------------------------------

pub struct ZmqClient {
    ctx: Context,
    cmd_addr: String,
    pub_addr: String,
    dealer: Option<DealerSocket>,
    sub: Option<SubSocket>,
}

impl ZmqClient {
    /// Lazy: the real connect happens on first use (zeromq's connect is async).
    pub fn connect(ctx: &Context, cmd_addr: &str, pub_addr: &str) -> Result<Self, TransportError> {
        Ok(Self {
            ctx: ctx.clone(),
            cmd_addr: cmd_addr.to_owned(),
            pub_addr: pub_addr.to_owned(),
            dealer: None,
            sub: None,
        })
    }

    async fn ensure(&mut self) -> Result<(), TransportError> {
        if self.dealer.is_none() {
            self.dealer = Some(connect_dealer(&self.ctx, &self.cmd_addr).await?);
        }
        if self.sub.is_none() {
            let sub = connect_sub(&self.ctx, &self.pub_addr).await?;
            // PUB drops messages for subscribers it has not registered yet.
            tokio::time::sleep(Duration::from_millis(50)).await;
            self.sub = Some(sub);
        }
        Ok(())
    }

    pub async fn send_command(&mut self, cmd: &Command) -> Result<(), String> {
        self.ensure().await.map_err(|e| e.to_string())?;
        let payload = rmp_serde::to_vec(cmd).map_err(|e| e.to_string())?;
        let msg = message(payload)?;
        let dealer = self.dealer.as_mut().ok_or("not connected")?;
        dealer.send(msg).await.map_err(|e| e.to_string())
    }

    pub async fn recv_update(&mut self) -> Option<EngineUpdate> {
        self.ensure().await.ok()?;
        let msg = self.sub.as_mut()?.recv().await.ok()?;
        decode(&msg, 1)
    }
}

// ---- subscriber ---------------------------------------------------------

pub struct ZmqSubscriber {
    ctx: Context,
    pub_addr: String,
    sub: Option<SubSocket>,
}

impl ZmqSubscriber {
    pub fn connect(ctx: &Context, pub_addr: &str) -> Result<Self, TransportError> {
        Ok(Self {
            ctx: ctx.clone(),
            pub_addr: pub_addr.to_owned(),
            sub: None,
        })
    }

    /// Connects and waits for the subscription to propagate (same 50 ms
    /// as the Unix backend; a hello-based signal is a later improvement).
    pub async fn connect_ready(ctx: &Context, pub_addr: &str) -> Result<Self, TransportError> {
        let sub = connect_sub(ctx, pub_addr).await?;
        tokio::time::sleep(Duration::from_millis(50)).await;
        Ok(Self {
            ctx: ctx.clone(),
            pub_addr: pub_addr.to_owned(),
            sub: Some(sub),
        })
    }

    async fn ensure(&mut self) -> Result<(), TransportError> {
        if self.sub.is_none() {
            self.sub = Some(connect_sub(&self.ctx, &self.pub_addr).await?);
        }
        Ok(())
    }

    pub async fn recv_update(&mut self) -> Option<EngineUpdate> {
        self.ensure().await.ok()?;
        let msg = self.sub.as_mut()?.recv().await.ok()?;
        decode(&msg, 1)
    }

    pub async fn recv_update_or_cancelled(
        &mut self,
        cancelled: impl Fn() -> bool,
        interval: Duration,
    ) -> Option<EngineUpdate> {
        self.ensure().await.ok()?;
        let sub = self.sub.as_mut()?;
        loop {
            tokio::select! {
                msg = sub.recv() => return decode(&msg.ok()?, 1),
                _ = tokio::time::sleep(interval) => {
                    if cancelled() {
                        return None;
                    }
                }
            }
        }
    }
}

// ---- server -------------------------------------------------------------

pub struct ZmqTransport {
    router: RouterSocket,
    publisher: PubSocket,
}

impl ZmqTransport {
    /// Sync wrapper. Needs a multi-thread tokio runtime (`block_in_place`).
    pub fn bind(ctx: &Context, cmd_addr: &str, pub_addr: &str) -> Result<Self, TransportError> {
        let handle = tokio::runtime::Handle::try_current()
            .map_err(|_| TransportError("bind requires a tokio runtime".into()))?;
        tokio::task::block_in_place(|| handle.block_on(Self::bind_async(ctx, cmd_addr, pub_addr)))
    }

    pub async fn bind_async(
        ctx: &Context,
        cmd_addr: &str,
        pub_addr: &str,
    ) -> Result<Self, TransportError> {
        let mut router = RouterSocket::new();
        let mut publisher = PubSocket::new();
        bind_one(ctx, &mut router, cmd_addr).await?;
        bind_one(ctx, &mut publisher, pub_addr).await?;
        Ok(Self { router, publisher })
    }

    pub async fn recv_command(&mut self) -> Option<Command> {
        loop {
            let msg = self.router.recv().await.ok()?;
            // [identity, empty, payload]; skip malformed messages.
            if let Some(cmd) = decode(&msg, 2) {
                return Some(cmd);
            }
        }
    }

    pub async fn send_update(&mut self, update: &EngineUpdate) -> Result<(), String> {
        let msg = message(rmp_serde::to_vec(update).map_err(|e| e.to_string())?)?;
        self.publisher.send(msg).await.map_err(|e| e.to_string())
    }
}

async fn bind_one<S: Socket>(
    ctx: &Context,
    sock: &mut S,
    addr: &str,
) -> Result<(), TransportError> {
    if addr.starts_with("inproc://") {
        let ep = sock.bind("tcp://127.0.0.1:0").await?;
        ctx.register(addr, ep.to_string());
    } else {
        sock.bind(addr).await?;
    }
    Ok(())
}
