//! KairosDB telnet listener (default port 4242).
//!
//! One command per line: `put`, `putm` (see [`kairox_ingest::telnet`]),
//! `version` (answers with the server version) and `exit`. Lines are
//! batched: a batch is written when the connection has no more buffered
//! input or holds 10,000 points. Like KairosDB, bad lines are logged and
//! skipped without a reply.
//!
//! Backpressure: while the store answers `Unavailable` (write-ahead log
//! full), the connection stops reading and retries every second, so TCP
//! flow control slows the sender instead of points being dropped.

use crate::{AppState, VERSION};
use futures::StreamExt;
use kairox_core::{Error, WriteBatch};
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio_util::codec::{FramedRead, LinesCodec, LinesCodecError};

/// Longest accepted line.
pub const MAX_LINE: usize = 64 * 1024;
const BATCH_POINTS: usize = 10_000;

/// Counters for status and metrics.
#[derive(Debug, Default)]
pub struct TelnetStats {
    pub connections: AtomicU64,
    pub points: AtomicU64,
    pub bad_lines: AtomicU64,
}

/// Accept connections until `shutdown` resolves.
pub async fn serve(
    listener: TcpListener,
    store: AppState,
    stats: Arc<TelnetStats>,
    shutdown: impl Future<Output = ()>,
) -> std::io::Result<()> {
    tokio::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown => return Ok(()),
            accepted = listener.accept() => {
                let (sock, peer) = match accepted {
                    Ok(a) => a,
                    Err(e) => {
                        tracing::warn!(error = %e, "telnet: accept failed");
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                };
                stats.connections.fetch_add(1, Ordering::Relaxed);
                let store = store.clone();
                let stats = stats.clone();
                tokio::spawn(async move {
                    if let Err(e) = connection(sock, store, &stats).await {
                        tracing::debug!(%peer, error = %e, "telnet connection ended");
                    }
                });
            }
        }
    }
}

async fn connection(sock: TcpStream, store: AppState, stats: &TelnetStats) -> std::io::Result<()> {
    let _ = sock.set_nodelay(true);
    let (r, mut w) = sock.into_split();
    let mut lines = FramedRead::new(r, LinesCodec::new_with_max_length(MAX_LINE));
    let mut batch: Vec<WriteBatch> = Vec::new();
    let mut points = 0usize;
    loop {
        let next = lines.next().await;
        match next {
            None => break,
            Some(Err(LinesCodecError::MaxLineLengthExceeded)) => {
                stats.bad_lines.fetch_add(1, Ordering::Relaxed);
                tracing::debug!("telnet: line longer than {MAX_LINE} bytes skipped");
            }
            Some(Err(LinesCodecError::Io(e))) => {
                flush(&store, &mut batch, stats).await;
                return Err(e);
            }
            Some(Ok(line)) => {
                let trimmed = line.trim();
                match trimmed.split_ascii_whitespace().next() {
                    Some("version") => {
                        flush(&store, &mut batch, stats).await;
                        points = 0;
                        w.write_all(format!("{VERSION}\n").as_bytes()).await?;
                    }
                    Some("exit") => break,
                    _ => match kairox_ingest::telnet::parse_line(trimmed) {
                        Ok(Some(b)) => {
                            points += b.points.len();
                            batch.push(b);
                        }
                        Ok(None) => {}
                        Err(e) => {
                            stats.bad_lines.fetch_add(1, Ordering::Relaxed);
                            tracing::debug!(error = %e, "telnet: bad line skipped");
                        }
                    },
                }
            }
        }
        if !batch.is_empty() && (points >= BATCH_POINTS || lines.read_buffer().is_empty()) {
            flush(&store, &mut batch, stats).await;
            points = 0;
        }
    }
    flush(&store, &mut batch, stats).await;
    Ok(())
}

async fn flush(store: &AppState, batch: &mut Vec<WriteBatch>, stats: &TelnetStats) {
    if batch.is_empty() {
        return;
    }
    let n: u64 = batch.iter().map(|b| b.points.len() as u64).sum();
    let mut warned = false;
    loop {
        match store.write(batch.clone()).await {
            Ok(()) => {
                stats.points.fetch_add(n, Ordering::Relaxed);
                break;
            }
            Err(Error::Unavailable(e)) => {
                if !warned {
                    tracing::warn!(error = %e, "telnet: store unavailable; pausing connection");
                    warned = true;
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            Err(e) => {
                tracing::error!(error = %e, points = n, "telnet: write failed; points dropped");
                break;
            }
        }
    }
    batch.clear();
}
