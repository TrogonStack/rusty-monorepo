use std::net::SocketAddr;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LoopbackAddrError {
    #[error("`{text}` is not a socket address such as `127.0.0.1:7878`: {cause}")]
    Malformed {
        text: String,
        #[source]
        cause: std::net::AddrParseError,
    },

    #[error("`{0}` is not a loopback address: the gateway forwards with your credentials, so it only listens on 127.0.0.0/8 or [::1]")]
    NotLoopback(SocketAddr),

    #[error("`{0}` has port 0, which asks the system for any free port: name the port hosts should connect to")]
    PortZero(SocketAddr),
}
