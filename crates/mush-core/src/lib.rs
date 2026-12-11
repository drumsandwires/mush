pub mod audio;
pub mod conductor;
pub mod file;
pub mod midi;
pub mod transport;
pub mod ux;
pub mod version;

#[cfg(test)]
pub mod test_utils;

// Stable re-exports — remove once downstream crates updated to new paths
pub use transport::state::{LegacyTransportCommand, MidiEvent};
pub use transport::state::{LegacyTransportCommand, MidiEvent};
pub use transport::state::{MidiEvent, TransportCommand};
pub use transport::update::{self, AudioUpdate, EngineUpdate, MidiUpdate};
pub use transport::update::{self, AudioUpdate, EngineUpdate, MidiUpdate};
pub use transport::update::{self, AudioUpdate, EngineUpdate, MidiUpdate};
pub use ux::addrs;
pub use ux::format::format_update;
#[cfg(feature = "reedline-shell")]
pub use ux::shell::Shell;
pub use ux::subscription::{self, SubscriptionHandle};
pub use ux::zmq_client::{self, ZmqClient, ZmqSubscriber};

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
