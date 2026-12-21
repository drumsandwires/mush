// crates/nu_plugin_midi/src/lib.rs

mod commands;
mod path;

use mush_core::wire::zmq::Context;
use mush_core::wire::zmq::ZmqClient;
use nu_plugin::{Plugin, PluginCommand};
use std::sync::Mutex;
use tokio::runtime::Handle;
mod midi_value;
pub(crate) use midi_value::make_midi_record;

pub struct MidiPlugin {
    /// ZMQ DEALER — sends `TransportCommand`s to the conductor.
    /// Shared across commands; guarded by a `Mutex` because Nu may
    /// call commands from multiple threads.
    pub(crate) client: Mutex<ZmqClient>,

    /// Shared ZMQ context.
    ///
    /// Inproc transport requires all sockets to share the same context.
    /// Cloned from `Conductor::context()` at startup and stored here so
    /// each command can construct a fresh `ZmqSubscriber` per invocation.
    pub(crate) ctx: Context,

    /// Handle to the Tokio runtime started in `main`.
    ///
    /// Used by `SimplePluginCommand::run` (synchronous) to block on
    /// async ZMQ operations without spawning a second runtime.
    pub(crate) rt: Handle,
}

impl MidiPlugin {
    pub fn new(client: ZmqClient, ctx: Context, rt: Handle) -> Self {
        Self {
            client: Mutex::new(client),
            ctx,
            rt,
        }
    }
}

impl Plugin for MidiPlugin {
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }

    fn commands(&self) -> Vec<Box<dyn PluginCommand<Plugin = Self>>> {
        vec![
            Box::new(commands::Load),
            Box::new(commands::Save),
            Box::new(commands::Ports),
            Box::new(commands::Port),
            Box::new(commands::PortIn),
            Box::new(commands::PortOut),
            Box::new(commands::Send),
            Box::new(commands::Receive),
            Box::new(commands::Play),
            Box::new(commands::Stop),
            Box::new(commands::Record),
            Box::new(commands::Monitor),
        ]
    }
}
