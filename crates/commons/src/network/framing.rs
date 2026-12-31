//! The 2-byte little-endian length header counts itself.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const HEADER_SIZE: usize = 2;

pub const MAX_FRAME_PAYLOAD: usize = u16::MAX as usize - HEADER_SIZE;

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

/// Safe in a `select!`: dropping [`next`](Self::next) keeps the partial frame,
/// which [`read_frame`] would lose.
#[derive(Default)]
pub struct FrameReader {
    received: Vec<u8>,
}

impl FrameReader {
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
            if end.kind() == std::io::ErrorKind::UnexpectedEof && self.received.is_empty() {
                return Ok(None);
            }
            return Err(end);
        }
    }
}

const READ_AHEAD: usize = 1024;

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

/// A payload over [`MAX_FRAME_PAYLOAD`] is refused: its length would wrap and
/// the receiver would read the rest as packets.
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

/// Header and payload go out in one `write_all`: sockets run with
/// `TCP_NODELAY`.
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
