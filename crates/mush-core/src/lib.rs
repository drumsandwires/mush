pub mod audio;
pub mod conductor;
pub mod file;
pub mod midi;
#[cfg(test)]
pub mod test_utils;
pub mod transport;
pub mod ux;
pub mod version;
pub mod wire;

// Stable re-exports — remove once downstream crates updated to new paths
pub use transport::command::TransportCommand;
pub use transport::state::MidiEvent;
pub use transport::update::{self, AudioUpdate, EngineUpdate, MidiUpdate};
pub use ux::addrs;
pub use ux::format::format_update;
#[cfg(feature = "reedline-shell")]
pub use ux::shell::Shell;
pub use ux::subscription::{self, SubscriptionHandle};
pub use wire::zmq::ZmqSubscriber;

// Module-level re-exports for downstream path compatibility
pub mod format {
    pub use crate::ux::format::format_update;
}
pub mod shell {
    #[cfg(feature = "reedline-shell")]
    pub use crate::ux::shell::Shell;
    #[cfg(feature = "reedline-shell")]
    pub use crate::ux::shell::run;
}
#[cfg(feature = "terminal")]
pub mod live_view {
    pub use crate::ux::live_view::*;
}

#[doc = " The response returned after evaluating one line of user input."]
#[derive(Debug, PartialEq)]
pub enum Response {
    Output(String),
    Empty,
    Exit(String),
}

// Temporary shim so downstream crates keep building.
// Remove it once they use `wire::zmq`.
// pub mod zmq_client {
//    pub use crate::wire::zmq::*;
// }
