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

#[cfg(windows)]
mod zeromq_impl;
#[cfg(windows)]
pub use zeromq_impl::*;

#[cfg(not(any(unix, windows)))]
mod unsupported;
#[cfg(not(any(unix, windows)))]
pub use unsupported::*;
