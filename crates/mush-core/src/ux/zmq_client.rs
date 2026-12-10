use crate::transport::LegacyTransportCommand;
use crate::transport::update::EngineUpdate;
use futures::{SinkExt, StreamExt};
use tmq::{Context, dealer, subscribe};

/// Client-side ZMQ transport.
///
/// One instance per shell. Connect to the `EngineMonitor` with
/// `ZmqClient::connect()` before sending commands or receiving
/// updates.
pub struct ZmqClient {
    dealer: tmq::dealer::Dealer,
    subscribe: tmq::subscribe::Subscribe,
}

impl ZmqClient {
    /// Connect both sockets to the `EngineMonitor`.
    pub fn connect(ctx: &Context, cmd_addr: &str, pub_addr: &str) -> Result<Self, tmq::TmqError> {
        let dealer = dealer(ctx).connect(cmd_addr)?;
        let subscribe = subscribe(ctx).connect(pub_addr)?.subscribe(b"")?;
        Ok(Self { dealer, subscribe })
    }

    /// Send a `LegacyTransportCommand` to the `EngineMonitor`.
    pub async fn send_command(&mut self, cmd: &LegacyTransportCommand) -> Result<(), String> {
        let payload = rmp_serde::to_vec(cmd).map_err(|e| e.to_string())?;
        self.dealer
            .send(vec![vec![], payload])
            .await
            .map_err(|e| e.to_string())
    }

    /// Receive the next `EngineUpdate` from the `EngineMonitor`.
    ///
    /// Suspends until a message arrives — does not block the thread.
    /// Returns `None` if the socket is closed or the message cannot
    /// be deserialised.
    pub async fn recv_update(&mut self) -> Option<EngineUpdate> {
        let msg = self.subscribe.next().await?;
        let msg = msg.ok()?;
        let frames: Vec<_> = msg.into_iter().collect();
        let payload = frames.get(1)?;
        rmp_serde::from_slice(payload).ok()
    }
}

/// A receive-only ZMQ subscriber.
///
/// Cheaper than a full `ZmqClient` — no DEALER socket, SUB only.
/// Intended for per-command-invocation use in the Nu plugin:
///
/// 1. Connect before sending the command — no race window.
/// 2. Send the command via `ZmqClient`.
/// 3. Call `recv_update()` to receive exactly the response.
/// 4. Drop — cleanup is automatic.
///
/// Inproc ZMQ connect is synchronous and effectively free, so
/// constructing one per plugin command invocation is safe.
pub struct ZmqSubscriber {
    subscribe: tmq::subscribe::Subscribe,
}

impl ZmqSubscriber {
    /// Connect to the PUB socket.
    ///
    /// Must be called **before** the corresponding command is sent
    /// to guarantee the response is not missed.
    pub fn connect(ctx: &Context, pub_addr: &str) -> Result<Self, tmq::TmqError> {
        let subscribe = subscribe(ctx).connect(pub_addr)?.subscribe(b"")?;
        Ok(Self { subscribe })
    }

    /// Connect and yield once to allow the inproc PUB/SUB handshake
    /// to complete before the caller sends a command.
    ///
    /// Without this yield the PUB socket may fire before the SUB
    /// socket is fully registered, causing recv_update to hang.
    pub async fn connect_ready(ctx: &Context, pub_addr: &str) -> Result<Self, tmq::TmqError> {
        let sub = Self::connect(ctx, pub_addr)?;
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        Ok(sub)
    }

    /// Receive the next `EngineUpdate`.
    ///
    /// Suspends until a message arrives or the socket is closed.
    /// Returns `None` if the socket is closed or deserialisation fails.
    pub async fn recv_update(&mut self) -> Option<EngineUpdate> {
        let msg = self.subscribe.next().await?;
        let msg = msg.ok()?;
        let frames: Vec<_> = msg.into_iter().collect();
        let payload = frames.get(1)?;
        rmp_serde::from_slice(payload).ok()
    }

    /// Receive the next `EngineUpdate`, or return `None` if cancelled.
    ///
    /// Races `recv_update` against a cancellation token — wakes every
    /// `interval` to check `cancelled()`, so Ctrl-C is handled even
    /// when no MIDI events are arriving.
    pub async fn recv_update_or_cancelled(
        &mut self,
        cancelled: impl Fn() -> bool,
        interval: std::time::Duration,
    ) -> Option<EngineUpdate> {
        loop {
            tokio::select! {
                msg = self.subscribe.next() => {
                    let msg    = msg?.ok()?;
                    let frames: Vec<_> = msg.into_iter().collect();
                    let payload = frames.get(1)?;
                    return rmp_serde::from_slice(payload).ok();
                }
                _ = tokio::time::sleep(interval) => {
                    if cancelled() {
                        return None;
                    }
                }
            }
        }
    }
}
