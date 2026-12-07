use std::net::{Ipv4Addr, SocketAddrV4};

use tokio::net::TcpListener;

/// Checks a real TCP bind on loopback; it does not rely on a static list.
pub async fn is_free(port: u16) -> bool {
    if port == 0 {
        return false;
    }
    TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
        .await
        .is_ok()
}

pub async fn find_free(start: u16, end: u16) -> Option<u16> {
    let start = start.max(1);
    for port in start..=end.max(start) {
        if is_free(port).await {
            return Some(port);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn detects_a_port_held_by_a_listener() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("bind");
        let port = listener.local_addr().expect("addr").port();
        assert!(!is_free(port).await);
        drop(listener);
        assert!(is_free(port).await);
    }

    #[tokio::test]
    async fn finds_a_free_port_in_range() {
        let port = find_free(45_000, 46_000).await.expect("free port");
        assert!((45_000..=46_000).contains(&port));
    }
}
