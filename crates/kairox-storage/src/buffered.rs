//! Write buffering in front of a backend (ADR 0007, "local WAL").
//!
//! [`BufferedStore`] acknowledges a write once it is in the local
//! write-ahead log. A background flusher tails the log and writes to the
//! backend in batches. When the backend fails, the flusher backs off
//! (circuit breaker, exponential delay up to 10 s) and keeps retrying the
//! same records; the log keeps accepting writes until its disk budget is
//! used up, then writes fail with [`Error::Unavailable`] (HTTP 503). When the
//! backend returns, the backlog is replayed oldest first, optionally capped
//! to `replay_points_per_sec`.
//!
//! Reads go straight to the backend, so points still in the log are not
//! visible yet (normally a few milliseconds; longer while the backend is
//! down). Deletes first wait until the log is flushed so a buffered write
//! cannot bring deleted data back.

use crate::{MetaStore, PointStore, SeriesData, SeriesIndex, Storage, TagFilter};
use async_trait::async_trait;
use kairox_core::{Error, Result, Tags, Timestamp, WriteBatch};
use kairox_wal::{Wal, WalConfig, WalReader, codec};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::JoinHandle;

#[derive(Debug, Clone)]
pub struct BufferConfig {
    pub wal: WalConfig,
    /// Most points sent to the backend in one call. Default 20,000.
    pub max_batch_points: usize,
    /// Cap on points per second written to the backend (0 = no cap).
    pub replay_points_per_sec: u64,
    /// How long a delete waits for the log to drain. Default 30 s.
    pub drain_timeout: Duration,
}

impl BufferConfig {
    pub fn new(wal: WalConfig) -> Self {
        BufferConfig { wal, max_batch_points: 20_000, replay_points_per_sec: 0, drain_timeout: Duration::from_secs(30) }
    }
}

struct State {
    backend_ok: AtomicBool,
    last_error: Mutex<Option<String>>,
    flushed_points: AtomicU64,
    /// LSN written to the backend; mirrors `Wal::acked`, published for waiters.
    flushed: watch::Sender<u64>,
}

/// Snapshot of the buffer, for status pages and metrics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferStats {
    pub head_lsn: u64,
    pub flushed_lsn: u64,
    pub wal_bytes: u64,
    pub backend_ok: bool,
    pub flushed_points: u64,
    pub last_error: Option<String>,
}

pub struct BufferedStore<S: Storage + 'static> {
    inner: Arc<S>,
    wal: Arc<Wal>,
    state: Arc<State>,
    cfg: BufferConfig,
    task: JoinHandle<()>,
}

impl<S: Storage + 'static> BufferedStore<S> {
    /// Open the log (replaying anything not yet flushed) and start the
    /// flusher. Must be called inside a Tokio runtime.
    pub fn open(inner: Arc<S>, cfg: BufferConfig) -> Result<Self> {
        let wal = Arc::new(Wal::open(cfg.wal.clone())?);
        let backlog = wal.head() - wal.acked();
        if backlog > 0 {
            tracing::info!(records = backlog, "wal: replaying unflushed records into the backend");
        }
        let (flushed, _) = watch::channel(wal.acked());
        let state = Arc::new(State {
            backend_ok: AtomicBool::new(true),
            last_error: Mutex::new(None),
            flushed_points: AtomicU64::new(0),
            flushed,
        });
        let task = tokio::spawn(flusher(inner.clone(), wal.clone(), state.clone(), cfg.clone()));
        Ok(BufferedStore { inner, wal, state, cfg, task })
    }

    pub fn stats(&self) -> BufferStats {
        BufferStats {
            head_lsn: self.wal.head(),
            flushed_lsn: *self.state.flushed.borrow(),
            wal_bytes: self.wal.bytes(),
            backend_ok: self.state.backend_ok.load(Ordering::Relaxed),
            flushed_points: self.state.flushed_points.load(Ordering::Relaxed),
            last_error: self.state.last_error.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }

    pub fn inner(&self) -> &Arc<S> {
        &self.inner
    }

    /// Wait until everything written so far is in the backend.
    pub async fn flush(&self, timeout: Duration) -> Result<()> {
        let target = self.wal.head();
        let mut rx = self.state.flushed.subscribe();
        let wait = rx.wait_for(|&f| f >= target);
        match tokio::time::timeout(timeout, wait).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(_)) => Err(Error::Unavailable("flusher stopped".into())),
            Err(_) => Err(Error::Unavailable(format!(
                "backend has not caught up with the write-ahead log after {timeout:?}{}",
                self.stats().last_error.map(|e| format!(": {e}")).unwrap_or_default()
            ))),
        }
    }
}

impl<S: Storage + 'static> Drop for BufferedStore<S> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn flusher<S: Storage + 'static>(inner: Arc<S>, wal: Arc<Wal>, state: Arc<State>, cfg: BufferConfig) {
    let mut head = wal.subscribe();
    let mut reader: Option<WalReader> = Some(wal.reader(wal.acked() + 1));
    let max_bytes = cfg.max_batch_points.saturating_mul(24).max(1 << 16);
    let started = Instant::now();
    let mut budget_points: u64 = 0;
    loop {
        // Read the next chunk off the async runtime.
        let mut r = reader.take().expect("reader present");
        let res = tokio::task::spawn_blocking(move || {
            let out = r.read(max_bytes);
            (r, out)
        })
        .await;
        let (r, recs) = match res {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "wal reader task failed");
                return;
            }
        };
        reader = Some(r);
        let recs = match recs {
            Ok(r) => r,
            Err(e) => {
                tracing::error!(error = %e, "wal: read failed; retrying");
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        };
        if recs.is_empty() {
            // Caught up: wait for new records.
            if head.changed().await.is_err() {
                return;
            }
            continue;
        }
        let last = recs.last().map(|r| r.0).expect("non-empty");
        let points: u64 = write_with_retry(inner.as_ref(), &recs, &state).await;

        if cfg.replay_points_per_sec > 0 {
            budget_points += points;
            let due = Duration::from_secs_f64(budget_points as f64 / cfg.replay_points_per_sec as f64);
            let elapsed = started.elapsed();
            if due > elapsed {
                tokio::time::sleep(due - elapsed).await;
            }
        }
        if let Err(e) = wal.ack(last) {
            tracing::error!(error = %e, "wal: ack failed");
        }
        state.flushed_points.fetch_add(points, Ordering::Relaxed);
        state.flushed.send_replace(last);
    }
}

/// Decode records and write them, retrying with backoff until it works.
/// Returns the number of points written.
async fn write_with_retry<S: Storage>(inner: &S, recs: &[(u64, Vec<u8>)], state: &State) -> u64 {
    let mut delay = Duration::from_millis(100);
    loop {
        let mut batches = Vec::new();
        for (lsn, rec) in recs {
            match codec::decode(rec) {
                Ok(b) => batches.extend(b),
                Err(e) => tracing::error!(lsn, error = %e, "wal: dropping undecodable record"),
            }
        }
        let points = batches.iter().map(|b| b.points.len() as u64).sum();
        match inner.write(batches).await {
            Ok(()) => {
                if !state.backend_ok.swap(true, Ordering::Relaxed) {
                    tracing::info!("backend is back; circuit closed");
                }
                return points;
            }
            Err(e) => {
                if state.backend_ok.swap(false, Ordering::Relaxed) {
                    tracing::warn!(error = %e, "backend write failed; buffering in the wal (circuit open)");
                }
                *state.last_error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e.to_string());
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(10));
            }
        }
    }
}

fn wal_error(e: std::io::Error) -> Error {
    match e.kind() {
        std::io::ErrorKind::StorageFull => {
            Error::Unavailable("write-ahead log is full; the backend is down or too slow".into())
        }
        _ => Error::Io(e),
    }
}

#[async_trait]
impl<S: Storage + 'static> SeriesIndex for BufferedStore<S> {
    async fn metric_names(&self) -> Result<Vec<String>> {
        self.inner.metric_names().await
    }
    async fn tag_names(&self) -> Result<Vec<String>> {
        self.inner.tag_names().await
    }
    async fn tag_values(&self) -> Result<Vec<String>> {
        self.inner.tag_values().await
    }
    async fn series(&self, metric: &str, filter: &TagFilter, start: Timestamp, end: Timestamp) -> Result<Vec<Tags>> {
        self.inner.series(metric, filter, start, end).await
    }
}

#[async_trait]
impl<S: Storage + 'static> PointStore for BufferedStore<S> {
    async fn write(&self, batches: Vec<WriteBatch>) -> Result<()> {
        if batches.is_empty() {
            return Ok(());
        }
        self.wal.append(codec::encode(&batches)).await.map_err(wal_error)?;
        Ok(())
    }

    async fn scan(
        &self,
        metric: &str,
        start: Timestamp,
        end: Timestamp,
        filter: &TagFilter,
    ) -> Result<Vec<SeriesData>> {
        self.inner.scan(metric, start, end, filter).await
    }

    async fn delete_range(&self, metric: &str, start: Timestamp, end: Timestamp, filter: &TagFilter) -> Result<()> {
        self.flush(self.cfg.drain_timeout).await?;
        self.inner.delete_range(metric, start, end, filter).await
    }

    async fn delete_metric(&self, metric: &str) -> Result<()> {
        self.flush(self.cfg.drain_timeout).await?;
        self.inner.delete_metric(metric).await
    }
}

#[async_trait]
impl<S: Storage + 'static> MetaStore for BufferedStore<S> {
    async fn health(&self) -> Result<()> {
        self.inner.health().await
    }

    async fn status(&self) -> Vec<String> {
        let mut v = self.inner.status().await;
        let s = self.stats();
        v.push(format!(
            "WAL: {} (backlog {} records, {} bytes on disk{})",
            if s.backend_ok { "OK" } else { "BUFFERING" },
            s.head_lsn.saturating_sub(s.flushed_lsn),
            s.wal_bytes,
            s.last_error.filter(|_| !s.backend_ok).map(|e| format!(", last error: {e}")).unwrap_or_default()
        ));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryStore;
    use kairox_core::Value;

    /// A backend that can be switched off to simulate Cassandra going down.
    struct Flaky {
        inner: MemoryStore,
        up: AtomicBool,
    }

    #[async_trait]
    impl SeriesIndex for Flaky {
        async fn metric_names(&self) -> Result<Vec<String>> {
            self.inner.metric_names().await
        }
        async fn tag_names(&self) -> Result<Vec<String>> {
            self.inner.tag_names().await
        }
        async fn tag_values(&self) -> Result<Vec<String>> {
            self.inner.tag_values().await
        }
        async fn series(&self, m: &str, f: &TagFilter, s: Timestamp, e: Timestamp) -> Result<Vec<Tags>> {
            self.inner.series(m, f, s, e).await
        }
    }

    #[async_trait]
    impl PointStore for Flaky {
        async fn write(&self, b: Vec<WriteBatch>) -> Result<()> {
            if !self.up.load(Ordering::SeqCst) {
                return Err(Error::Unavailable("down".into()));
            }
            self.inner.write(b).await
        }
        async fn scan(&self, m: &str, s: Timestamp, e: Timestamp, f: &TagFilter) -> Result<Vec<SeriesData>> {
            self.inner.scan(m, s, e, f).await
        }
        async fn delete_range(&self, m: &str, s: Timestamp, e: Timestamp, f: &TagFilter) -> Result<()> {
            self.inner.delete_range(m, s, e, f).await
        }
        async fn delete_metric(&self, m: &str) -> Result<()> {
            self.inner.delete_metric(m).await
        }
    }

    #[async_trait]
    impl MetaStore for Flaky {
        async fn health(&self) -> Result<()> {
            Ok(())
        }
    }

    fn wb(ts: i64) -> WriteBatch {
        WriteBatch {
            name: "m".into(),
            tags: [("h".to_string(), "1".to_string())].into(),
            points: vec![(ts, Value::Long(ts))],
        }
    }

    async fn count(s: &impl Storage) -> usize {
        s.scan("m", 0, i64::MAX, &TagFilter::all()).await.unwrap().first().map_or(0, |s| s.points.len())
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn buffers_while_backend_is_down_then_replays() {
        let dir = tempfile::tempdir().unwrap();
        let backend = Arc::new(Flaky { inner: MemoryStore::new(), up: AtomicBool::new(true) });
        let store = BufferedStore::open(backend.clone(), BufferConfig::new(WalConfig::new(dir.path()))).unwrap();
        store.write(vec![wb(1)]).await.unwrap();
        store.flush(Duration::from_secs(5)).await.unwrap();
        assert_eq!(count(&store).await, 1);

        backend.up.store(false, Ordering::SeqCst);
        for ts in 2..=100 {
            store.write(vec![wb(ts)]).await.expect("writes are accepted while the backend is down");
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!store.stats().backend_ok);
        assert_eq!(count(&store).await, 1, "nothing reached the backend");

        backend.up.store(true, Ordering::SeqCst);
        store.flush(Duration::from_secs(30)).await.unwrap();
        assert_eq!(count(&store).await, 100, "backlog replayed");
        let st = store.stats();
        assert!(st.backend_ok);
        assert_eq!(st.flushed_lsn, st.head_lsn);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn replays_after_restart() {
        let dir = tempfile::tempdir().unwrap();
        let backend = Arc::new(Flaky { inner: MemoryStore::new(), up: AtomicBool::new(false) });
        {
            let store = BufferedStore::open(backend.clone(), BufferConfig::new(WalConfig::new(dir.path()))).unwrap();
            for ts in 1..=10 {
                store.write(vec![wb(ts)]).await.unwrap();
            }
        } // "crash" with the backend down
        backend.up.store(true, Ordering::SeqCst);
        let store = BufferedStore::open(backend.clone(), BufferConfig::new(WalConfig::new(dir.path()))).unwrap();
        store.flush(Duration::from_secs(10)).await.unwrap();
        assert_eq!(count(&store).await, 10);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn full_wal_returns_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let backend = Arc::new(Flaky { inner: MemoryStore::new(), up: AtomicBool::new(false) });
        let cfg = BufferConfig::new(WalConfig { max_bytes: 2_000, ..WalConfig::new(dir.path()) });
        let store = BufferedStore::open(backend, cfg).unwrap();
        let mut err = None;
        for ts in 0..1000 {
            if let Err(e) = store.write(vec![wb(ts)]).await {
                err = Some(e);
                break;
            }
        }
        assert!(matches!(err, Some(Error::Unavailable(_))), "{err:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn delete_waits_for_buffered_writes() {
        let dir = tempfile::tempdir().unwrap();
        let backend = Arc::new(Flaky { inner: MemoryStore::new(), up: AtomicBool::new(true) });
        let store = BufferedStore::open(backend, BufferConfig::new(WalConfig::new(dir.path()))).unwrap();
        for ts in 1..=50 {
            store.write(vec![wb(ts)]).await.unwrap();
        }
        store.delete_metric("m").await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(count(&store).await, 0, "no buffered write resurrected the metric");
    }
}
