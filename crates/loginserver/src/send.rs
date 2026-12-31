use std::io::{Error, ErrorKind, Result};
use std::time::Duration;

use commons::network::write_frame;
use tokio::io::AsyncWrite;

pub const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// [`write_frame`], or a `TimedOut` error after `limit`. Close the connection
/// then: part of the frame may be out.
///
/// # Errors
///
/// When the socket fails, or `limit` runs out.
pub async fn write_frame_within<W: AsyncWrite + Unpin>(
    write: &mut W,
    payload: &[u8],
    limit: Duration,
) -> Result<()> {
    tokio::time::timeout(limit, write_frame(write, payload))
        .await
        .unwrap_or_else(|_| Err(Error::from(ErrorKind::TimedOut)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_peer_that_does_not_read_is_given_up_on() {
        let (mut ours, _theirs) = tokio::io::duplex(8);
        let limit = Duration::from_millis(50);
        write_frame_within(&mut ours, &[0; 4], limit).await.unwrap();
        let sent = write_frame_within(&mut ours, &[0; 100], limit);
        let sent = tokio::time::timeout(Duration::from_secs(5), sent)
            .await
            .expect("the write gave up");
        assert_eq!(sent.unwrap_err().kind(), ErrorKind::TimedOut);
    }
}
