use crate::metrics::{Counter, Gauge};

pub fn packets_in() -> &'static Counter {
    static C: std::sync::OnceLock<Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| crate::metrics::counter("packets_in"))
}

pub fn bytes_in() -> &'static Counter {
    static C: std::sync::OnceLock<Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| crate::metrics::counter("bytes_in"))
}

pub fn packets_out() -> &'static Counter {
    static C: std::sync::OnceLock<Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| crate::metrics::counter("packets_out"))
}

pub fn bytes_out() -> &'static Counter {
    static C: std::sync::OnceLock<Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| crate::metrics::counter("bytes_out"))
}

/// Counted before decryption and rate limiting.
pub fn note_inbound_frame(conn: &crate::monitor::clients::ConnectionStats, payload_len: usize) {
    let wire = (payload_len + crate::network::HEADER_SIZE) as u64;
    packets_in().incr();
    bytes_in().add(wire);
    conn.note_in(wire);
}

pub fn connections_accepted() -> &'static Counter {
    static C: std::sync::OnceLock<Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| crate::metrics::counter("connections_accepted"))
}

pub fn connections_open() -> &'static Gauge {
    static G: std::sync::OnceLock<Gauge> = std::sync::OnceLock::new();
    G.get_or_init(|| crate::metrics::gauge("connections_open"))
}
