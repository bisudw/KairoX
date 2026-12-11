//! Authentication middleware and the security endpoints.
//!
//! | Endpoint                         | Needs  | Notes                                         |
//! |----------------------------------|--------|-----------------------------------------------|
//! | `GET    /api/v1/auth/status`     | -      | mode, whether setup is needed, who you are    |
//! | `POST   /api/v1/auth/setup`      | -      | `{token, password}`: first admin password     |
//! | `POST   /api/v1/auth/login`      | -      | `{username, password}`: sets session cookie   |
//! | `POST   /api/v1/auth/logout`     | -      | clears the session                            |
//! | `POST   /api/v1/auth/password`   | admin  | `{current, new}`                              |
//! | `GET    /api/v1/apikeys`         | admin  | list (never the secret)                       |
//! | `POST   /api/v1/apikeys`         | admin  | `{name, permission}`: returns the key once    |
//! | `DELETE /api/v1/apikeys/{id}`    | admin  | revoke                                        |
//!
//! Credentials: `Authorization: Bearer <api key>`, `Authorization: Basic`
//! (admin password, or any user name with an API key as the password), or
//! the `kairox_session` cookie set by login.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use kairox_auth::{AuthError, Need, Permission, Principal, Security};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

pub const SESSION_COOKIE: &str = "kairox_session";

#[derive(Clone)]
pub struct AuthState {
    pub security: Arc<Security>,
    /// Mark the session cookie `Secure` (HTTPS listeners).
    pub secure_cookie: bool,
}

/// What a request needs, from its method and path.
pub fn need_for(method: &Method, path: &str) -> Need {
    if path == "/metrics" {
        return Need::Read;
    }
    let Some(api) = path.strip_prefix("/api/v1/") else {
        // The web UI's static files: the UI logs in through the API.
        return Need::Nothing;
    };
    let api = api.trim_end_matches('/');
    if api == "version" || api == "openapi.json" || api.starts_with("health/") {
        return Need::Nothing;
    }
    if let Some(a) = api.strip_prefix("auth/") {
        return if a == "password" { Need::Admin } else { Need::Nothing };
    }
    if api == "apikeys"
        || api.starts_with("apikeys/")
        || api.starts_with("config/")
        || api == "schedules"
        || api.starts_with("schedules/")
        || api == "queries"
        || api.starts_with("queries/")
    {
        return Need::Admin;
    }
    if (api == "rollups" || api.starts_with("rollups/")) && method != Method::GET {
        return Need::Admin;
    }
    if let Some(m) = api.strip_prefix("metadata/")
        && (method == Method::POST || method == Method::DELETE)
    {
        // Services starting with `_` hold KairoX's own records (rollups).
        return if m.starts_with('_') { Need::Admin } else { Need::Write };
    }
    match (method, api) {
        (&Method::POST, "annotations") => Need::Write,
        (&Method::DELETE, a) if a.starts_with("annotations/") => Need::Write,
        // KairoX's own metrics (correction history) are kept from writers.
        (&Method::DELETE, a) if a.starts_with("metric/_kairox.") => Need::Admin,
        (&Method::POST, "datapoints")
        | (&Method::POST, "datapoints/delete")
        | (&Method::POST, "datapoints/corrections") => Need::Write,
        (&Method::DELETE, a) if a.starts_with("metric/") => Need::Write,
        _ => Need::Read,
    }
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

fn auth_error(e: AuthError) -> Response {
    match e {
        AuthError::Unauthenticated(m) => {
            let mut r = (StatusCode::UNAUTHORIZED, Json(json!({ "errors": [m] }))).into_response();
            r.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Basic realm=\"KairoX\""));
            r
        }
        AuthError::Forbidden(m) => (StatusCode::FORBIDDEN, Json(json!({ "errors": [m] }))).into_response(),
    }
}

/// Whether the caller may write data; checked by routes that only
/// sometimes write (a query with `save_as`).
#[derive(Clone, Copy, Debug)]
pub struct MayWrite(pub bool);

/// Identify the caller, check it may do what the route needs, and store
/// the [`Principal`] in the request extensions.
pub async fn middleware(State(st): State<AuthState>, mut req: Request, next: Next) -> Response {
    st.security.reload_if_stale().await;
    let need = need_for(req.method(), req.uri().path());
    let authz = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    let session = cookie(req.headers(), SESSION_COOKIE);
    let principal = match st.security.authenticate(authz, session).await {
        Ok(p) => p,
        // Open routes still work with bad credentials (login, health).
        Err(_) if need == Need::Nothing => Principal::Anonymous,
        Err(e) => return auth_error(e),
    };
    if let Err(e) = st.security.authorize(&principal, need) {
        return auth_error(e);
    }
    let may_write = st.security.authorize(&principal, Need::Write).is_ok();
    req.extensions_mut().insert(MayWrite(may_write));
    req.extensions_mut().insert(principal);
    next.run(req).await
}

pub fn routes(st: AuthState) -> Router {
    Router::new()
        .route("/api/v1/auth/status", get(status))
        .route("/api/v1/auth/setup", post(setup))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/password", post(change_password))
        .route("/api/v1/apikeys", get(list_keys).post(create_key))
        .route("/api/v1/apikeys/{id}", delete(revoke_key))
        .with_state(st)
}

fn bad_request(m: String) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "errors": [m] }))).into_response()
}

fn parse<T: for<'de> Deserialize<'de>>(body: &Bytes) -> Result<T, Response> {
    serde_json::from_slice(body).map_err(|e| bad_request(format!("Invalid json: {e}")))
}

fn internal(e: kairox_core::Error) -> Response {
    tracing::error!(error = %e, "security store");
    (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "errors": [e.to_string()] }))).into_response()
}

async fn status(State(st): State<AuthState>, req: Request) -> Response {
    let principal = req.extensions().get::<Principal>().cloned().unwrap_or(Principal::Anonymous);
    let who = match principal {
        Principal::Anonymous => json!({ "kind": "anonymous" }),
        Principal::Admin => json!({ "kind": "admin" }),
        Principal::ApiKey { id, permission } => json!({ "kind": "api_key", "id": id, "permission": permission }),
    };
    Json(json!({
        "access_mode": st.security.mode(),
        "setup_required": st.security.ready() && !st.security.admin_set(),
        "ready": st.security.ready(),
        "principal": who,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct SetupBody {
    token: String,
    password: String,
}

async fn setup(State(st): State<AuthState>, body: Bytes) -> Response {
    let b: SetupBody = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    match st.security.setup(b.token.trim(), &b.password).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => auth_error(e),
    }
}

#[derive(Deserialize)]
struct LoginBody {
    #[serde(default = "admin")]
    username: String,
    password: String,
}

fn admin() -> String {
    kairox_auth::security::ADMIN_USER.to_string()
}

fn session_cookie(st: &AuthState, value: &str, max_age: u64) -> HeaderValue {
    let secure = if st.secure_cookie { "; Secure" } else { "" };
    let c = format!("{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}");
    HeaderValue::from_str(&c).unwrap_or_else(|_| HeaderValue::from_static(""))
}

async fn login(State(st): State<AuthState>, body: Bytes) -> Response {
    let b: LoginBody = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    match st.security.login(&b.username, &b.password).await {
        Ok(token) => {
            let mut r = StatusCode::NO_CONTENT.into_response();
            let ttl = kairox_auth::security::SESSION_TTL.as_secs();
            r.headers_mut().insert(header::SET_COOKIE, session_cookie(&st, &token, ttl));
            r
        }
        Err(e) => auth_error(e),
    }
}

async fn logout(State(st): State<AuthState>, headers: HeaderMap) -> Response {
    if let Some(s) = cookie(&headers, SESSION_COOKIE) {
        st.security.logout(s);
    }
    let mut r = StatusCode::NO_CONTENT.into_response();
    r.headers_mut().insert(header::SET_COOKIE, session_cookie(&st, "", 0));
    r
}

#[derive(Deserialize)]
struct PasswordBody {
    current: String,
    new: String,
}

async fn change_password(State(st): State<AuthState>, body: Bytes) -> Response {
    let b: PasswordBody = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    match st.security.change_password(&b.current, &b.new).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => auth_error(e),
    }
}

async fn list_keys(State(st): State<AuthState>) -> Response {
    Json(json!({ "keys": st.security.list_keys() })).into_response()
}

#[derive(Deserialize)]
struct CreateKeyBody {
    name: String,
    permission: Permission,
}

async fn create_key(State(st): State<AuthState>, body: Bytes) -> Response {
    let b: CreateKeyBody = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let name = b.name.trim();
    if name.is_empty() || name.len() > 100 {
        return bad_request("name must be 1 to 100 characters".into());
    }
    match st.security.create_key(name, b.permission).await {
        Ok((key, secret)) => (StatusCode::CREATED, Json(json!({ "key": key, "secret": secret }))).into_response(),
        Err(e) => internal(e),
    }
}

async fn revoke_key(State(st): State<AuthState>, Path(id): Path<String>) -> Response {
    match st.security.revoke_key(&id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, Json(json!({ "errors": ["no such api key"] }))).into_response(),
        Err(e) => internal(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_needs() {
        assert_eq!(need_for(&Method::GET, "/api/v1/version"), Need::Nothing);
        assert_eq!(need_for(&Method::GET, "/api/v1/health/check"), Need::Nothing);
        assert_eq!(need_for(&Method::POST, "/api/v1/auth/login"), Need::Nothing);
        assert_eq!(need_for(&Method::POST, "/api/v1/auth/password"), Need::Admin);
        assert_eq!(need_for(&Method::GET, "/api/v1/apikeys"), Need::Admin);
        assert_eq!(need_for(&Method::DELETE, "/api/v1/apikeys/abc"), Need::Admin);
        assert_eq!(need_for(&Method::POST, "/api/v1/datapoints"), Need::Write);
        assert_eq!(need_for(&Method::POST, "/api/v1/datapoints/delete"), Need::Write);
        assert_eq!(need_for(&Method::DELETE, "/api/v1/metric/x"), Need::Write);
        assert_eq!(need_for(&Method::GET, "/api/v1/metadata/s/k/n"), Need::Read);
        assert_eq!(need_for(&Method::POST, "/api/v1/metadata/s/k/n"), Need::Write);
        assert_eq!(need_for(&Method::DELETE, "/api/v1/metadata/_rollups/k/n"), Need::Admin);
        assert_eq!(need_for(&Method::GET, "/api/v1/features/aggregators"), Need::Read);
        assert_eq!(need_for(&Method::GET, "/api/v1/rollups"), Need::Read);
        assert_eq!(need_for(&Method::POST, "/api/v1/rollups"), Need::Admin);
        assert_eq!(need_for(&Method::POST, "/api/v1/rollups/x/run"), Need::Admin);
        assert_eq!(need_for(&Method::POST, "/api/v1/datapoints/query"), Need::Read);
        assert_eq!(need_for(&Method::GET, "/api/v1/metricnames"), Need::Read);
        assert_eq!(need_for(&Method::GET, "/index.html"), Need::Nothing);
    }

    #[test]
    fn cookies() {
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, HeaderValue::from_static("a=1; kairox_session=xyz; b=2"));
        assert_eq!(cookie(&h, SESSION_COOKIE), Some("xyz"));
        assert_eq!(cookie(&h, "c"), None);
    }
}
