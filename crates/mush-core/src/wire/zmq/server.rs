use futures::SinkExt;
use tmq::publish::Publish;
use tmq::router::Router;
use tmq::{Context, publish, router};

use crate::transport::Command;
use crate::transport::update::EngineUpdate;

/// Server-side ZMQ transport.
///
/// Owned by the `EngineMonitor`. Not `Clone` — only one instance
/// should exist per process.
pub struct ZmqTransport {
    router: Router,
    pub_socket: Publish,
}

impl ZmqTransport {
    /// Bind both sockets and return a ready-to-use transport.
    ///
    /// # Arguments
    /// - `cmd_addr` — address to bind the ROUTER socket
    /// - `pub_addr` — address to bind the PUB socket
    ///
    /// # Examples
    /// ```rust,ignore
    /// // Same process
    /// ZmqTransport::bind(addrs::CMD_INPROC, addrs::PUB_INPROC)?;
    ///
    /// // Separate process
    /// ZmqTransport::bind(addrs::CMD_TCP, addrs::PUB_TCP)?;
    /// ```
    ///
    /// # Errors
    /// Returns `Err` if either socket fails to bind — typically
    /// because the address is already in use.
    pub fn bind(
        ctx: &Context,
        cmd_addr: &str,
        pub_addr: &str,
    ) -> Result<Self, super::TransportError> {
        let router = router(ctx).bind(cmd_addr)?;

        let pub_socket = publish(ctx).bind(pub_addr)?;

        Ok(Self { router, pub_socket })
    }
    /// Receive the next `Command` from any connected shell.
    ///
    /// Suspends until a message arrives — does not block the thread.
    /// Returns `None` if the socket is closed or the message cannot
    /// be deserialised.
    #[tracing::instrument(skip(self), name = "zmq.recv_command")]
    pub async fn recv_command(&mut self) -> Option<Command> {
        use futures::StreamExt;

        let msg = self.router.next().await?;
        let msg = msg.ok()?;

        // ROUTER frames: [identity, empty delimiter, payload]
        let frames: Vec<_> = msg.into_iter().collect();
        let payload = frames.get(2)?;

        let cmd: Option<Command> = rmp_serde::from_slice(payload).ok();
        tracing::debug!(success = cmd.is_some(), "recv_command decoded");
        cmd
    }

    /// Publish an `EngineUpdate` to all connected shell subscribers.
    ///
    /// Empty topic — all subscribers receive all messages.
    #[tracing::instrument(skip(self, update), name = "zmq.send_update")]
    pub async fn send_update(&mut self, update: &EngineUpdate) -> Result<(), String> {
        let payload = rmp_serde::to_vec(update).map_err(|e| e.to_string())?;

        // PUB frame: [topic, payload] — empty topic
        self.pub_socket
            .send(vec![vec![], payload])
            .await
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::{AudioUpdate, EngineUpdate};

    #[test]
    fn roundtrip_command_play() {
        use crate::transport::command::TransportCommand;
        let cmd = Command::Transport(TransportCommand::Play);
        let bytes = rmp_serde::to_vec(&cmd).unwrap();
        let decoded: Command = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(cmd, decoded);
    }

    #[test]
    fn roundtrip_command_stop() {
        use crate::transport::command::TransportCommand;
        let cmd = Command::Transport(TransportCommand::Stop);
        let bytes = rmp_serde::to_vec(&cmd).unwrap();
        let decoded: Command = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(cmd, decoded);
    }

    #[test]
    fn roundtrip_command_set_bpm() {
        use crate::transport::command::TransportCommand;
        let cmd = Command::Transport(TransportCommand::SetBpm(140.0));
        let bytes = rmp_serde::to_vec(&cmd).unwrap();
        let decoded: Command = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(cmd, decoded);
    }

    #[test]
    fn roundtrip_command_load_midi() {
        use crate::transport::command::FileCommand;
        let cmd = Command::File(FileCommand::LoadMidi("/tmp/test.mid".into()));
        let bytes = rmp_serde::to_vec(&cmd).unwrap();
        let decoded: Command = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(cmd, decoded);
    }

    #[test]
    fn roundtrip_engine_update_audio() {
        let update = EngineUpdate::Audio(AudioUpdate::PlayheadMoved(44_100));
        let bytes = rmp_serde::to_vec(&update).unwrap();
        let decoded: EngineUpdate = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(update, decoded);
    }

    #[test]
    fn roundtrip_engine_update_error() {
        let update = EngineUpdate::Audio(AudioUpdate::Error("test error".into()));
        let bytes = rmp_serde::to_vec(&update).unwrap();
        let decoded: EngineUpdate = rmp_serde::from_slice(&bytes).unwrap();
        assert_eq!(update, decoded);
    }
}
