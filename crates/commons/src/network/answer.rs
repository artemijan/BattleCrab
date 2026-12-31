use std::sync::Arc;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::net::tcp::OwnedReadHalf;
use tracing::warn;

pub async fn answer_connections<C, F>(
    listener: TcpListener,
    channel: &'static str,
    ctx: Arc<C>,
    answer: impl Fn(Arc<C>, OwnedReadHalf) -> F,
) where
    F: Future<Output = String> + Send + 'static,
{
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(pair) => pair,
            Err(e) => {
                warn!("{channel}: accept failed: {e}");
                continue;
            }
        };
        let (read, mut write) = stream.into_split();
        let answer = answer(ctx.clone(), read);
        tokio::spawn(async move {
            if let Err(e) = write.write_all(answer.await.as_bytes()).await {
                warn!("{channel}: write to {peer} failed: {e}");
            }
            let _ = write.shutdown().await;
        });
    }
}
