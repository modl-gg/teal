mod nginx;
mod traits;

pub use nginx::NginxProxy;
pub use traits::{Proxy, UpstreamConfig};
