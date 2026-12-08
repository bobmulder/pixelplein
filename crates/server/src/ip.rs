//! The address a request comes from, for limits per visitor.
//!
//! On the testserver Caddy runs in front of the server on the same
//! machine, so every connection comes from the loopback address and Caddy
//! puts the visitor's address last in `X-Forwarded-For`. That header is
//! believed only from loopback: anyone else could write anything in it.
//! IPv6 addresses count per /64, the block one visitor usually has.
//! A connection from loopback without that header is someone on the
//! machine itself, such as a local loadtest: no limits per address.

use std::convert::Infallible;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::HeaderValue;
use axum::http::request::Parts;

/// The visitor's address, if the server knows it. Tests that serve
/// without connection info get `None`, and no limits per address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub Option<IpAddr>);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0.ip());
        Ok(Self(client_ip(peer, parts.headers.get("x-forwarded-for"))))
    }
}

/// The visitor behind a connection from `peer` with this
/// `X-Forwarded-For`, as the key for its limits.
pub fn client_ip(peer: Option<IpAddr>, forwarded: Option<&HeaderValue>) -> Option<IpAddr> {
    let peer = peer?;
    if !peer.is_loopback() {
        return Some(block(peer));
    }
    let forwarded = forwarded?;
    let ip = forwarded
        .to_str()
        .ok()
        .and_then(|v| v.rsplit(',').next())
        .and_then(|last| last.trim().parse().ok())
        .unwrap_or(peer);
    Some(block(ip))
}

/// An IPv6 address cut to its /64; IPv4 as it is.
fn block(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let s = v6.segments();
                IpAddr::V6(Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().expect("ip")
    }

    #[test]
    fn forwarded_is_believed_only_from_loopback() {
        let header = HeaderValue::from_static("1.2.3.4, 5.6.7.8");
        assert_eq!(
            client_ip(Some(ip("127.0.0.1")), Some(&header)),
            Some(ip("5.6.7.8"))
        );
        assert_eq!(
            client_ip(Some(ip("9.9.9.9")), Some(&header)),
            Some(ip("9.9.9.9"))
        );
        assert_eq!(client_ip(Some(ip("127.0.0.1")), None), None);
        let junk = HeaderValue::from_static("onzin");
        assert_eq!(client_ip(Some(ip("::1")), Some(&junk)), Some(ip("::")));
        assert_eq!(client_ip(None, Some(&header)), None);
    }

    #[test]
    fn ipv6_counts_per_block() {
        assert_eq!(
            client_ip(Some(ip("2001:db8:1:2:aaaa::1")), None),
            Some(ip("2001:db8:1:2::"))
        );
        assert_eq!(
            client_ip(Some(ip("::ffff:1.2.3.4")), None),
            Some(ip("1.2.3.4"))
        );
    }
}
