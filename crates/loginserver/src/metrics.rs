use commons::network::HEADER_SIZE;
use commons::network::traffic::{
    bytes_in, bytes_out, connections_accepted, connections_open, packets_in, packets_out,
};

fn sessions_handshaking() -> &'static commons::metrics::Gauge {
    static G: std::sync::OnceLock<commons::metrics::Gauge> = std::sync::OnceLock::new();
    G.get_or_init(|| commons::metrics::gauge("sessions_handshaking"))
}

fn sessions_logged_in() -> &'static commons::metrics::Gauge {
    static G: std::sync::OnceLock<commons::metrics::Gauge> = std::sync::OnceLock::new();
    G.get_or_init(|| commons::metrics::gauge("sessions_logged_in"))
}

pub fn backups_failed() -> &'static commons::metrics::Counter {
    static C: std::sync::OnceLock<commons::metrics::Counter> = std::sync::OnceLock::new();
    C.get_or_init(|| commons::metrics::counter("backups_failed"))
}

pub struct LoginStage {
    _slot: commons::metrics::GaugeHold,
}

impl LoginStage {
    #[must_use]
    pub fn handshaking() -> Self {
        Self {
            _slot: sessions_handshaking().hold(),
        }
    }

    #[must_use]
    pub fn logged_in() -> Self {
        Self {
            _slot: sessions_logged_in().hold(),
        }
    }
}

/// `body_len` is the plain body length: the encryption happens below.
pub fn note_outbound_frame(body_len: usize) {
    let wire = (body_len + HEADER_SIZE) as u64;
    packets_out().incr();
    bytes_out().add(wire);
    crate::clients::note_outbound(wire);
}

#[must_use]
pub fn note_connection_opened() -> commons::metrics::GaugeHold {
    connections_accepted().incr();
    connections_open().hold()
}

pub fn register_metrics() {
    backups_failed();
    packets_in();
    bytes_in();
    packets_out();
    bytes_out();
    connections_accepted();
    connections_open().set(0);
    sessions_handshaking().set(0);
    sessions_logged_in().set(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use commons::monitor::clients::ConnectionStats;
    use commons::network::traffic::note_inbound_frame;

    #[test]
    fn inbound_and_outbound_frames_add_the_header_back() {
        // The counters are process-global and other tests touch them: assert on
        // deltas.
        let before_in = packets_in().get();
        let before_bytes_in = bytes_in().get();
        let conn = ConnectionStats::new();
        note_inbound_frame(&conn, 10);
        assert_eq!(packets_in().get(), before_in + 1);
        assert_eq!(bytes_in().get(), before_bytes_in + 10 + HEADER_SIZE as u64);
        assert_eq!(conn.traffic().bytes_in, 10 + HEADER_SIZE as u64);

        let before_out = packets_out().get();
        let before_bytes_out = bytes_out().get();
        note_outbound_frame(20);
        assert_eq!(packets_out().get(), before_out + 1);
        assert_eq!(
            bytes_out().get(),
            before_bytes_out + 20 + HEADER_SIZE as u64
        );
    }

    #[test]
    fn a_connection_holds_one_stage_at_a_time() {
        let (hs, li) = (sessions_handshaking().get(), sessions_logged_in().get());
        let mut session = (LoginStage::handshaking(),);
        assert_eq!(sessions_handshaking().get(), hs + 1);
        session.0 = LoginStage::logged_in();
        assert_eq!(sessions_handshaking().get(), hs);
        assert_eq!(sessions_logged_in().get(), li + 1);
        drop(session);
        assert_eq!(sessions_logged_in().get(), li);
    }

    #[test]
    fn connections_open_tracks_the_live_count() {
        let start = connections_open().get();
        let a = note_connection_opened();
        let b = note_connection_opened();
        assert_eq!(connections_open().get(), start + 2);
        drop(a);
        assert_eq!(connections_open().get(), start + 1);
        drop(b);
    }
}
