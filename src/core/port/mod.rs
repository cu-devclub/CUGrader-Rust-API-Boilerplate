//! Port traits. Inbound ports are called by driving adapters; outbound ports
//! are implemented by driven adapters.

mod inbound;
mod outbound;

pub use inbound::*;
pub use outbound::*;
