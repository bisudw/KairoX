//! Annotations API: `POST /api/v1/annotations` (create),
//! `POST /api/v1/annotations/query` and
//! `DELETE /api/v1/annotations/{id}?metric=...`. See
//! [`kairox_query::annotations`].

use crate::{AccessExt, Caller, Ctx, auth, errors, now_ms, parse_json, storage_error};
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use kairox_auth::Permission;
use kairox_query::annotations::{self, ALL, NewAnnotation};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

pub async fn create(State(api): State<Ctx>, caller: Caller, access: AccessExt, body: Bytes) -> Response {
    let new: NewAnnotation = match parse_json(&body).and_then(|b| {
        serde_json::from_value(b).map_err(|e| errors(StatusCode::BAD_REQUEST, vec![format!("invalid annotation: {e}")]))
    }) {
        Ok(n) => n,
        Err(r) => return r,
    };
    if let Err(e) = new.validate() {
        return errors(StatusCode::BAD_REQUEST, vec![e]);
    }
    if let Some(m) = &new.metric
        && let Err(r) = auth::check_access(&access, [m.as_str()], Permission::Write)
    {
        return r;
    }
    let by = caller.map(|axum::Extension(p)| crate::jobs::owner(&p)).unwrap_or_else(|| "anonymous".into());
    match annotations::create(api.store.as_ref(), new, &by, now_ms()).await {
        Ok(a) => (StatusCode::CREATED, Json(a)).into_response(),
        Err(e) => storage_error(e),
    }
}

#[derive(Deserialize)]
pub struct AnnotationQuery {
    #[serde(default)]
    metrics: Vec<String>,
    start_absolute: Option<i64>,
    end_absolute: Option<i64>,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

pub async fn query(State(api): State<Ctx>, access: AccessExt, body: Bytes) -> Response {
    let q: AnnotationQuery = match parse_json(&body).and_then(|b| {
        serde_json::from_value(b).map_err(|e| errors(StatusCode::BAD_REQUEST, vec![format!("invalid query: {e}")]))
    }) {
        Ok(q) => q,
        Err(r) => return r,
    };
    if let Err(r) = auth::check_access(&access, q.metrics.iter().map(String::as_str), Permission::Read) {
        return r;
    }
    let (start, end) = (q.start_absolute.unwrap_or(0), q.end_absolute.unwrap_or_else(now_ms));
    if end < start {
        return errors(StatusCode::BAD_REQUEST, vec!["end_absolute must not be before start_absolute".into()]);
    }
    match annotations::query(api.store.as_ref(), &q.metrics, start, end, &q.labels, &q.tags).await {
        Ok(list) => Json(json!({"annotations": list})).into_response(),
        Err(e) => storage_error(e),
    }
}

#[derive(Deserialize)]
pub struct Which {
    metric: Option<String>,
}

pub async fn delete(
    State(api): State<Ctx>,
    access: AccessExt,
    Path(id): Path<String>,
    Query(w): Query<Which>,
) -> Response {
    let metric = w.metric.unwrap_or_else(|| ALL.into());
    if metric != ALL
        && let Err(r) = auth::check_access(&access, [metric.as_str()], Permission::Write)
    {
        return r;
    }
    match annotations::delete(api.store.as_ref(), &metric, &id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => errors(StatusCode::NOT_FOUND, vec![format!("no annotation {id} on {metric}")]),
        Err(e) => storage_error(e),
    }
}
