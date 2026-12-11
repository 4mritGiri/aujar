//! Helpers shared by the integration tests.

use std::sync::atomic::{AtomicU32, Ordering};

/// The first port tried, and how many ports there are to try.
const FIRST: u32 = 20_000;
const RANGE: u32 = 12_000;

/// A port on 127.0.0.1 that is free now and that no other test in this binary has been given.
///
/// The ports are below 32768, outside the range Linux, macOS and Windows take ports from for
/// outgoing connections, so a connection cannot take one between here and the engine binding
/// it. (Binding port 0 and closing it raced: that port could go to anyone before it was used.)
pub fn free_port() -> u16 {
    static NEXT: AtomicU32 = AtomicU32::new(0);

    // Test binaries running at the same time start in different places.
    let start = (std::process::id() % 500) * 20;

    for _ in 0..RANGE {
        let candidate = FIRST + (start + NEXT.fetch_add(1, Ordering::Relaxed)) % RANGE;
        let port = u16::try_from(candidate).unwrap();

        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }

    panic!("no free port between {FIRST} and {}", FIRST + RANGE);
}
