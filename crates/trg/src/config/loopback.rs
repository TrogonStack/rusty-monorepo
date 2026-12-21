//! The address `trg mcp serve` listens on, loopback only.

mod error;

use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;

use serde::{Deserialize, Deserializer};

pub use error::LoopbackAddrError;

/// A socket address that can only be reached from this machine.
///
/// The gateway forwards requests with the operator's credentials attached, so
/// the only thing standing between a neighbour on the network and those
/// credentials is where it listens. Holding the address in this type means a
/// non-loopback one never gets as far as a bind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopbackAddr(SocketAddr);

impl LoopbackAddr {
    pub fn socket_addr(self) -> SocketAddr {
        self.0
    }
}

impl TryFrom<SocketAddr> for LoopbackAddr {
    type Error = LoopbackAddrError;

    fn try_from(addr: SocketAddr) -> Result<Self, Self::Error> {
        if !addr.ip().is_loopback() {
            return Err(LoopbackAddrError::NotLoopback(addr));
        }
        if addr.port() == 0 {
            return Err(LoopbackAddrError::PortZero(addr));
        }
        Ok(Self(addr))
    }
}

impl FromStr for LoopbackAddr {
    type Err = LoopbackAddrError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let addr = text
            .trim()
            .parse::<SocketAddr>()
            .map_err(|cause| LoopbackAddrError::Malformed {
                text: text.to_owned(),
                cause,
            })?;
        Self::try_from(addr)
    }
}

impl<'de> Deserialize<'de> for LoopbackAddr {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for LoopbackAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
#[path = "loopback_tests.rs"]
mod tests;
