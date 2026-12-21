//! `stellwerk healthcheck`: fragt `/api/health` der eigenen Zentrale ab, für `HEALTHCHECK` im
//! Image. Das Image ist distroless, ohne Shell und curl; ein HTTP/1.0-Aufruf über TCP reicht
//! und braucht keinen HTTP-Client.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// Docker bricht nach 30 Sekunden ab; der Endpunkt selbst wartet höchstens 5 auf den Hub.
const TIMEOUT: Duration = Duration::from_secs(20);

/// Wohin die Prüfung geht: `0.0.0.0` und `::` sind keine Ziele, dort ist es die eigene Maschine.
pub fn target(listen: SocketAddr) -> SocketAddr {
    let ip = match listen.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, listen.port())
}

/// `Ok`, wenn die Zentrale unter `addr` mit `200` antwortet.
pub fn check(addr: SocketAddr) -> anyhow::Result<()> {
    let mut stream = TcpStream::connect_timeout(&addr, TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    write!(
        stream,
        "GET /api/health HTTP/1.0\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    let status =
        status_code(&answer).ok_or_else(|| anyhow::anyhow!("no HTTP answer from {addr}"))?;
    anyhow::ensure!(status == 200, "{addr} answered {status}");
    Ok(())
}

/// Der Statuscode aus der ersten Zeile, etwa `HTTP/1.1 503 Service Unavailable`.
fn status_code(answer: &str) -> Option<u16> {
    let line = answer.lines().next()?;
    let mut parts = line.split(' ');
    parts
        .next()
        .filter(|version| version.starts_with("HTTP/"))?;
    parts.next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unspecified_listen_address_is_checked_on_this_machine() {
        let check = |listen: &str| target(listen.parse().unwrap()).to_string();
        assert_eq!(check("0.0.0.0:8080"), "127.0.0.1:8080");
        assert_eq!(check("[::]:8080"), "[::1]:8080");
        assert_eq!(check("192.168.1.5:9000"), "192.168.1.5:9000");
    }

    #[test]
    fn the_status_comes_from_the_first_line() {
        assert_eq!(status_code("HTTP/1.1 200 OK\r\n\r\n"), Some(200));
        assert_eq!(
            status_code("HTTP/1.0 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n"),
            Some(503)
        );
        assert_eq!(status_code("SSH-2.0-OpenSSH\r\n"), None);
        assert_eq!(status_code(""), None);
    }
}
