// crates/mush-core/src/wire/mod.rs

//! Wire layer: how shells and plugins talk to the core.
//!
//! Backend-neutral names live here. Each technology gets a submodule.

pub mod zmq;

/// Backend-neutral error name. Callers use this, not `tmq::TmqError`.
pub use zmq::TransportError as WireError;
