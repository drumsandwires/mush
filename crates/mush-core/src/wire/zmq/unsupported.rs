// crates/mush-core/src/wire/zmq/unsupported.rs

//! Placeholder transport for targets without tmq (Windows for now).
//! Every operation fails cleanly. Nothing panics.

use std::time::Duration;

use crate::transport::command::Command;
use crate::transport::update::EngineUpdate;

#[derive(Debug)]
pub struct TransportError(pub &'static str);

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for TransportError {}

const MSG: &str = "ZMQ transport is not implemented on this platform";

/// Stand-in for `tmq::Context`, so callers compile unchanged.
#[derive(Debug, Default, Clone)]
pub struct Context;

impl Context {
    pub fn new() -> Self {
        Self
    }
}

pub struct ZmqClient;

impl ZmqClient {
    pub fn connect(
        _ctx: &Context,
        _cmd_addr: &str,
        _pub_addr: &str,
    ) -> Result<Self, TransportError> {
        Err(TransportError(MSG))
    }

    pub async fn send_command(&mut self, _cmd: &Command) -> Result<(), String> {
        Err(MSG.into())
    }

    pub async fn recv_update(&mut self) -> Option<EngineUpdate> {
        None
    }
}

pub struct ZmqSubscriber;

impl ZmqSubscriber {
    pub fn connect(_ctx: &Context, _pub_addr: &str) -> Result<Self, TransportError> {
        Err(TransportError(MSG))
    }

    pub async fn connect_ready(_ctx: &Context, _pub_addr: &str) -> Result<Self, TransportError> {
        Err(TransportError(MSG))
    }

    pub async fn recv_update(&mut self) -> Option<EngineUpdate> {
        None
    }

    pub async fn recv_update_or_cancelled(
        &mut self,
        _cancelled: impl Fn() -> bool,
        _interval: Duration,
    ) -> Option<EngineUpdate> {
        None
    }
}

// crates/mush-core/src/wire/zmq/unsupported.rs  (append)

/// Server side of the ZMQ transport. Not available on this platform.
pub struct ZmqTransport;

impl ZmqTransport {
    pub fn bind(_ctx: &Context, _cmd_addr: &str, _pub_addr: &str) -> Result<Self, TransportError> {
        tracing::warn!("{MSG}");
        Err(TransportError(MSG))
    }

    pub async fn recv_command(&mut self) -> Option<Command> {
        None
    }

    pub async fn send_update(&mut self, _update: &EngineUpdate) -> Result<(), String> {
        Err(MSG.into())
    }
}

