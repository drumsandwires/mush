// crates/mush-core/src/wire/zmq/mod.rs

#[cfg(unix)]
mod tmq_impl;
#[cfg(unix)]
pub use tmq_impl::*;
#[cfg(unix)]
mod server;
#[cfg(unix)]
pub use server::*;
#[cfg(unix)]
pub type TransportError = tmq::TmqError;

#[cfg(not(unix))]
mod unsupported;
#[cfg(not(unix))]
pub use unsupported::*;
