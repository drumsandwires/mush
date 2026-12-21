// crates/mush-core/src/wire/zmq/mod.rs

//! ZeroMQ backend. `tmq` on Unix, a stub elsewhere.

#[cfg(unix)]
mod tmq_impl;
#[cfg(unix)]
pub use tmq_impl::*;

/// One error name for callers, whichever backend is compiled in.
#[cfg(unix)]
pub type TransportError = tmq::TmqError;

#[cfg(not(unix))]
mod unsupported;
#[cfg(not(unix))]
pub use unsupported::*;