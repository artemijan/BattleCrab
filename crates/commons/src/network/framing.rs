//! L2 packet framing: a 2-byte little-endian length header whose value
//! includes the header itself (`ConnectionConfig.HEADER_SIZE = 2`).

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const HEADER_SIZE: usize = 2;

/// The largest payload one frame can carry: the 16-bit length counts the header.
pub const MAX_FRAME_PAYLOAD: usize = u16::MAX as usize - HEADER_SIZE;

/// The payload length that a frame's header announces. Too long or too short is
/// an IO error.
fn payload_len(header: [u8; HEADER_SIZE], max_payload: usize) -> std::io::Result<usize> {
    let total = u16::from_le_bytes(header) as usize;
    match total.checked_sub(HEADER_SIZE) {
        Some(len) if len <= max_payload => Ok(len),
        _ => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("bad frame length {total}"),
        )),
    }
}

/// Reads frames for a task that waits for other things too. Dropping
/// [`next`](Self::next) in a `select!` loses nothing: what has arrived of a
/// frame stays here. [`read_frame`] would lose it, and read the rest as the
/// start of a frame.
#[derive(Default)]
pub struct FrameReader {
    received: Vec<u8>,
}

impl FrameReader {
    /// The next payload, or `None` when the peer has closed between two frames.
    ///
    /// # Errors
    ///
    /// When reading fails, the peer closes inside a frame, or the length in the
    /// header is not allowed.
    pub async fn next<R: AsyncRead + Unpin>(
        &mut self,
        read: &mut R,
        max_payload: usize,
    ) -> std::io::Result<Option<Vec<u8>>> {
        loop {
            if let Some((header, rest)) = self.received.split_first_chunk() {
                let len = payload_len(*header, max_payload)?;
                if let Some(payload) = rest.get(..len) {
                    let payload = payload.to_vec();
                    self.received.drain(..HEADER_SIZE + len);
                    return Ok(Some(payload));
                }
            }
            self.received.reserve(READ_AHEAD);
            let end = match read.read_buf(&mut self.received).await {
                Ok(0) => std::io::ErrorKind::UnexpectedEof.into(),
                Ok(_) => continue,
                Err(e) => e,
            };
            // A TLS peer that hangs up without a goodbye is an `UnexpectedEof` too.
            if end.kind() == std::io::ErrorKind::UnexpectedEof && self.received.is_empty() {
                return Ok(None);
            }
            return Err(end);
        }
    }
}

/// Room for one read. A client's packets are far smaller.
const READ_AHEAD: usize = 1024;

/// Reads one frame; returns the payload (without header), or `None` on a
/// clean EOF before the header. Oversized/undersized frames are IO errors.
///
/// Not for a `select!`: see [`FrameReader`].
///
/// # Errors
///
/// When reading fails, the peer closes inside a frame, or the length in the
/// header is not allowed.
pub async fn read_frame<R: AsyncRead + Unpin>(
    read: &mut R,
    max_payload: usize,
) -> std::io::Result<Option<Vec<u8>>> {
    let mut header = [0u8; HEADER_SIZE];
    match read.read_exact(&mut header).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let mut payload = vec![0u8; payload_len(header, max_payload)?];
    read.read_exact(&mut payload).await?;
    Ok(Some(payload))
}

/// Appends one framed packet — header (payload length + 2, LE) then the
/// payload — to `buf`, without touching the socket.
///
/// The building block for coalescing: sockets here run with `TCP_NODELAY`, so
/// a header written separately from its body leaves the wire as its own 2-byte
/// segment. Callers with several packets to send should frame them all into
/// one buffer and issue a single `write_all` (see the game server's
/// per-connection task), which collapses both the syscall count and the
/// segment count to one per wakeup instead of two per packet.
///
/// A payload over [`MAX_FRAME_PAYLOAD`] is an `InvalidInput` error and leaves
/// `buf` as it was. Its length would wrap in the header, and the receiver would
/// read the rest of the payload as packets of its own.
///
/// # Errors
///
/// When the payload is over [`MAX_FRAME_PAYLOAD`].
pub fn frame_into(buf: &mut Vec<u8>, payload: &[u8]) -> std::io::Result<()> {
    let Ok(total) = u16::try_from(payload.len() + HEADER_SIZE) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("a payload of {} bytes does not fit a frame", payload.len()),
        ));
    };
    buf.extend_from_slice(&total.to_le_bytes());
    buf.extend_from_slice(payload);
    Ok(())
}

/// Writes one frame: header (payload length + 2, LE) followed by the payload.
///
/// Header and payload go out in a **single** `write_all`; splitting them was
/// worth a wasted syscall and a 2-byte TCP segment per packet under
/// `TCP_NODELAY`. Use [`frame_into`] directly when more than one packet is
/// ready, so they share a write too. A payload that does not fit a frame is an
/// error, and nothing is written.
///
/// # Errors
///
/// When the payload does not fit a frame or writing fails.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    write: &mut W,
    payload: &[u8],
) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(payload.len() + HEADER_SIZE);
    frame_into(&mut buf, payload)?;
    write.write_all(&buf).await?;
    write.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The header holds every length up to its own maximum, and a payload one
    /// byte longer is refused instead of announced as an empty frame.
    #[test]
    fn a_payload_too_long_for_the_header_is_refused() {
        let mut buf = vec![7];
        frame_into(&mut buf, &vec![1; MAX_FRAME_PAYLOAD]).unwrap();
        assert_eq!(buf[..3], [7, 0xFF, 0xFF]);
        assert_eq!(buf.len(), 1 + HEADER_SIZE + MAX_FRAME_PAYLOAD);

        let mut buf = vec![7];
        let err = frame_into(&mut buf, &vec![1; MAX_FRAME_PAYLOAD + 1]).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(buf, [7], "nothing of the refused packet is left behind");
    }

    /// Frames cut at every byte, with the read given up on after each.
    #[tokio::test]
    async fn a_read_that_is_given_up_on_loses_nothing() {
        let (mut peer, mut ours) = tokio::io::duplex(64);
        let mut frames = FrameReader::default();
        let mut wire = Vec::new();
        for payload in [&[1, 2, 3][..], &[], &[4; 9]] {
            frame_into(&mut wire, payload).unwrap();
        }
        let mut got = Vec::new();
        for byte in wire {
            peer.write_all(&[byte]).await.unwrap();
            tokio::select! {
                biased;
                frame = frames.next(&mut ours, 9) => got.push(frame.unwrap().unwrap()),
                () = std::future::ready(()) => {}
            }
        }
        assert_eq!(got, [vec![1, 2, 3], vec![], vec![4; 9]]);

        drop(peer);
        assert!(frames.next(&mut ours, 9).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_bad_length_or_a_cut_frame_is_an_error() {
        for (wire, why) in [
            (&[1, 0][..], "shorter than its header"),
            (&[12, 0], "longer than allowed, seen from the header alone"),
            (&[5, 0, 1], "cut short"),
        ] {
            let read = FrameReader::default().next(&mut &wire[..], 9).await;
            assert!(read.is_err(), "{why}");
        }
    }
}
