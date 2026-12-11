//! Running queries and kill query (KairoX's own API; KairosDB 1.3 has none).
//!
//! | Method   | Path                     | Needs | Does                              |
//! |----------|--------------------------|-------|-----------------------------------|
//! | `GET`    | `/api/v1/queries`        | admin | the queries running on this node  |
//! | `DELETE` | `/api/v1/queries/{id}`   | admin | cancel one; it answers 409        |
//!
//! Cancelling drops the query's work: storage requests in flight are
//! abandoned and nothing more is read. A client that disconnects cancels its
//! query the same way. Ids are per node and restart from 1 when it restarts.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use tokio::sync::Notify;

use crate::Ctx;

/// One running query, as listed.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RunningQuery {
    pub id: u64,
    /// `query`, `query_tags` or `delete`.
    pub kind: &'static str,
    /// The metric names the query asked for.
    pub metrics: Vec<String>,
    /// Who sent it: `admin`, `api_key:<id>` or `anonymous`.
    pub principal: String,
    /// When it started, ms since the epoch.
    pub started: i64,
}

#[derive(Default)]
pub struct Running {
    next: AtomicU64,
    map: Mutex<HashMap<u64, (RunningQuery, Arc<Notify>)>>,
}

/// Removes its query from the list when dropped (finished, failed,
/// cancelled or abandoned by the client).
pub struct Registration<'a> {
    running: &'a Running,
    pub id: u64,
    pub cancel: Arc<Notify>,
}

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        self.running.lock().remove(&self.id);
    }
}

impl Running {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u64, (RunningQuery, Arc<Notify>)>> {
        self.map.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn register(&self, kind: &'static str, metrics: Vec<String>, principal: String, now: i64) -> Registration<'_> {
        let id = self.next.fetch_add(1, Relaxed) + 1;
        let cancel = Arc::new(Notify::new());
        let q = RunningQuery { id, kind, metrics, principal, started: now };
        self.lock().insert(id, (q, cancel.clone()));
        Registration { running: self, id, cancel }
    }

    /// Running queries, oldest first.
    pub fn list(&self) -> Vec<RunningQuery> {
        let mut v: Vec<RunningQuery> = self.lock().values().map(|(q, _)| q.clone()).collect();
        v.sort_by_key(|q| q.id);
        v
    }

    /// Ask query `id` to stop. False if no such query is running.
    pub fn cancel(&self, id: u64) -> bool {
        match self.lock().get(&id) {
            Some((_, n)) => {
                // notify_one keeps the wake-up even if the query is not waiting yet.
                n.notify_one();
                true
            }
            None => false,
        }
    }
}

pub(crate) async fn list(State(api): State<Ctx>) -> Response {
    Json(serde_json::json!({ "queries": api.running.list() })).into_response()
}

pub(crate) async fn kill(State(api): State<Ctx>, Path(id): Path<u64>) -> Response {
    if api.running.cancel(id) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        crate::errors(StatusCode::NOT_FOUND, vec![format!("no running query {id}")])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn register_list_cancel_and_drop() {
        let r = Running::default();
        let a = r.register("query", vec!["m1".into()], "admin".into(), 5);
        let b = r.register("delete", vec![], "anonymous".into(), 6);
        assert_eq!(r.list().iter().map(|q| q.id).collect::<Vec<_>>(), vec![1, 2]);
        assert!(r.cancel(a.id));
        // The wake-up is kept for a waiter that comes later.
        tokio::time::timeout(std::time::Duration::from_secs(1), a.cancel.notified()).await.unwrap();
        drop(a);
        assert!(!r.cancel(1), "finished queries leave the list");
        assert_eq!(r.list().len(), 1);
        drop(b);
        assert!(r.list().is_empty());
    }
}
