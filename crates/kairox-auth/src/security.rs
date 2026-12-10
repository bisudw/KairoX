//! Authentication and authorization for one node (ADR 0006, phase 1).
//!
//! - The admin password is mandatory. Until it is set, a one-time setup
//!   token is generated at start and written to the log; `setup` exchanges
//!   it for the password. Passwords are hashed with Argon2id.
//! - API keys are 32 random bytes (`kx_` + base64url), shown once and stored
//!   as SHA-256. Each key is limited to read, write or read_write.
//! - The UI logs in with the admin password and gets a session token
//!   (HttpOnly cookie), valid for 12 hours.
//! - Access modes: `passwordless` and `mixed` let anonymous clients read and
//!   write data (KairosDB behaviour; per-metric ACLs for `mixed` come in
//!   phase 2); `authenticated` needs an API key or the admin for everything
//!   except version and health. Admin APIs always need the admin.
//!
//! Records are cached in memory and reloaded from the store every
//! [`RELOAD_EVERY`], so all nodes sharing a store converge.

use crate::store::SecretStore;
use crate::{AccessMode, Permission};
use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use kairox_core::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

pub const ADMIN_USER: &str = "admin";
pub const MIN_PASSWORD_LEN: usize = 12;
pub const SESSION_TTL: Duration = Duration::from_secs(12 * 3600);
pub const RELOAD_EVERY: Duration = Duration::from_secs(30);
/// A successful Basic login is remembered this long, so Argon2 does not run
/// on every request.
const BASIC_CACHE_TTL: Duration = Duration::from_secs(300);

const KEY_ADMIN: &str = "admin";
const KEY_APIKEY: &str = "apikey/";

/// Who is making a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Principal {
    Anonymous,
    Admin,
    ApiKey { id: String, permission: Permission },
}

/// What a request needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Version, health, login: always allowed.
    Nothing,
    Read,
    Write,
    Admin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// No or bad credentials: HTTP 401.
    Unauthenticated(String),
    /// Valid credentials without the needed right: HTTP 403.
    Forbidden(String),
}

/// An API key as listed (never the secret).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiKey {
    pub id: String,
    pub name: String,
    pub permission: Permission,
    /// Milliseconds since the epoch.
    pub created: i64,
    /// Hex SHA-256 of the full key.
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub sha256: String,
}

#[derive(Serialize, Deserialize)]
struct AdminRecord {
    hash: String,
}

#[derive(Default)]
struct Cache {
    admin_hash: Option<String>,
    /// SHA-256 of the key -> key.
    keys: HashMap<[u8; 32], ApiKey>,
    /// Records were read from the store at least once.
    loaded: bool,
}

pub struct Security {
    mode: AccessMode,
    store: Arc<dyn SecretStore>,
    cache: RwLock<Cache>,
    /// Last reload attempt, successful or not.
    attempted: Mutex<Option<Instant>>,
    setup_token: Mutex<Option<String>>,
    sessions: Mutex<HashMap<[u8; 32], Instant>>,
    basic_ok: Mutex<HashMap<[u8; 32], Instant>>,
    argon: Argon2<'static>,
    argon_slots: tokio::sync::Semaphore,
}

/// Concurrent Argon2 computations (19 MiB each).
const ARGON_PARALLEL: usize = 4;

fn random_token(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    OsRng.fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}

fn sha(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Security {
    fn build(mode: AccessMode, store: Arc<dyn SecretStore>) -> Self {
        // OWASP 2023 Argon2id minimum: m=19 MiB, t=2, p=1. These are valid
        // parameters, so `Params::new` cannot fail.
        let params = Params::new(19 * 1024, 2, 1, None).unwrap_or_default();
        Security {
            mode,
            store,
            cache: RwLock::new(Cache::default()),
            attempted: Mutex::new(None),
            setup_token: Mutex::new(None),
            sessions: Mutex::new(HashMap::new()),
            basic_ok: Mutex::new(HashMap::new()),
            argon: Argon2::new(Algorithm::Argon2id, Version::V0x13, params),
            argon_slots: tokio::sync::Semaphore::new(ARGON_PARALLEL),
        }
    }

    fn new_setup_token(&self) {
        let token = random_token(24);
        tracing::warn!(
            setup_token = %token,
            "no admin password is set: open the web UI, or POST /api/v1/auth/setup with this token, to set it"
        );
        *self.setup_token.lock().unwrap_or_else(|e| e.into_inner()) = Some(token);
    }

    /// Load records from `store`. If no admin password is set yet, a setup
    /// token is generated and logged. If the store cannot be read (Cassandra
    /// down), the node starts anyway and retries every [`RELOAD_EVERY`];
    /// until then only open routes and anonymous access (where the mode
    /// allows it) work, and no setup token is issued.
    pub async fn open(mode: AccessMode, store: Arc<dyn SecretStore>) -> Self {
        let s = Self::build(mode, store);
        *s.attempted.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        if let Err(e) = s.reload().await {
            tracing::warn!(error = %e, "security records cannot be read yet; retrying");
        }
        s
    }

    /// Records kept in memory only, nothing set yet (tests, embedding).
    pub fn in_memory(mode: AccessMode) -> Self {
        let s = Self::build(mode, Arc::new(crate::store::MemorySecretStore::default()));
        s.cache.write().unwrap_or_else(|e| e.into_inner()).loaded = true;
        *s.attempted.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        s.new_setup_token();
        s
    }

    pub fn mode(&self) -> AccessMode {
        self.mode
    }

    /// Records have been read from the store at least once.
    pub fn ready(&self) -> bool {
        self.cache.read().unwrap_or_else(|e| e.into_inner()).loaded
    }

    pub fn admin_set(&self) -> bool {
        self.cache.read().unwrap_or_else(|e| e.into_inner()).admin_hash.is_some()
    }

    /// The pending setup token, if the admin password is not set (tests and CLI).
    pub fn setup_token(&self) -> Option<String> {
        self.setup_token.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Reload every record from the store.
    pub async fn reload(&self) -> Result<()> {
        let mut cache = Cache { loaded: true, ..Default::default() };
        for (k, v) in self.store.list().await? {
            if k == KEY_ADMIN {
                match serde_json::from_str::<AdminRecord>(&v) {
                    Ok(a) => cache.admin_hash = Some(a.hash),
                    Err(e) => tracing::error!(error = %e, "security: bad admin record"),
                }
            } else if k.starts_with(KEY_APIKEY) {
                match serde_json::from_str::<ApiKey>(&v) {
                    Ok(key) => match unhex(&key.sha256) {
                        Some(h) => {
                            cache.keys.insert(h, key);
                        }
                        None => tracing::error!(key = %k, "security: bad api key hash"),
                    },
                    Err(e) => tracing::error!(key = %k, error = %e, "security: bad api key record"),
                }
            }
        }
        let admin_now_set = cache.admin_hash.is_some();
        *self.cache.write().unwrap_or_else(|e| e.into_inner()) = cache;
        if admin_now_set {
            // Possibly set on another node.
            self.setup_token.lock().unwrap_or_else(|e| e.into_inner()).take();
        } else if self.setup_token().is_none() {
            self.new_setup_token();
        }
        Ok(())
    }

    /// Reload if the last attempt is older than [`RELOAD_EVERY`]. Only one
    /// caller reloads; the others keep using the cached records.
    pub async fn reload_if_stale(&self) {
        {
            let mut a = self.attempted.lock().unwrap_or_else(|e| e.into_inner());
            if a.is_some_and(|t| t.elapsed() < RELOAD_EVERY) {
                return;
            }
            *a = Some(Instant::now());
        }
        if let Err(e) = self.reload().await {
            tracing::warn!(error = %e, "security: reload failed; keeping cached records");
        }
    }

    /// Argon2 needs 19 MiB and tens of milliseconds per call: run it on the
    /// blocking pool, at most [`ARGON_PARALLEL`] at a time, so a flood of
    /// login attempts cannot exhaust memory or stall the async workers.
    async fn argon<T: Send + 'static>(&self, f: impl FnOnce(&Argon2<'static>) -> T + Send + 'static) -> T {
        let _permit = self.argon_slots.acquire().await;
        let argon = self.argon.clone();
        match tokio::task::spawn_blocking(move || f(&argon)).await {
            Ok(v) => v,
            Err(e) => std::panic::resume_unwind(e.into_panic()),
        }
    }

    async fn hash_password(&self, password: &str) -> Result<String> {
        let password = password.to_string();
        self.argon(move |a| {
            let salt = SaltString::generate(&mut OsRng);
            a.hash_password(password.as_bytes(), &salt).map(|h| h.to_string())
        })
        .await
        .map_err(|e| Error::Storage(format!("argon2: {e}")))
    }

    async fn verify_admin(&self, password: &str) -> bool {
        let Some(hash) = self.cache.read().unwrap_or_else(|e| e.into_inner()).admin_hash.clone() else {
            return false;
        };
        let password = password.to_string();
        self.argon(move |a| match PasswordHash::new(&hash) {
            Ok(h) => a.verify_password(password.as_bytes(), &h).is_ok(),
            Err(_) => false,
        })
        .await
    }

    fn check_new_password(password: &str) -> std::result::Result<(), String> {
        if password.chars().count() < MIN_PASSWORD_LEN {
            return Err(format!("password must be at least {MIN_PASSWORD_LEN} characters"));
        }
        Ok(())
    }

    async fn save_admin(&self, password: &str) -> Result<()> {
        let rec = AdminRecord { hash: self.hash_password(password).await? };
        self.store.put(KEY_ADMIN, &serde_json::to_string(&rec).map_err(|e| Error::Storage(e.to_string()))?).await?;
        self.cache.write().unwrap_or_else(|e| e.into_inner()).admin_hash = Some(rec.hash);
        self.basic_ok.lock().unwrap_or_else(|e| e.into_inner()).clear();
        Ok(())
    }

    /// First start: set the admin password with the setup token.
    pub async fn setup(&self, token: &str, password: &str) -> std::result::Result<(), AuthError> {
        // Never overwrite a password set elsewhere: read the store first.
        self.reload().await.map_err(|e| AuthError::Forbidden(format!("security store unavailable: {e}")))?;
        let expected = self.setup_token();
        let Some(expected) = expected.filter(|_| !self.admin_set()) else {
            return Err(AuthError::Forbidden("the admin password is already set".into()));
        };
        if !bool::from(expected.as_bytes().ct_eq(token.as_bytes())) {
            tokio::time::sleep(Duration::from_millis(500)).await;
            return Err(AuthError::Unauthenticated("invalid setup token".into()));
        }
        Self::check_new_password(password).map_err(AuthError::Forbidden)?;
        self.save_admin(password).await.map_err(|e| AuthError::Forbidden(e.to_string()))?;
        self.setup_token.lock().unwrap_or_else(|e| e.into_inner()).take();
        tracing::info!("admin password set");
        Ok(())
    }

    /// Change the admin password (needs the current one).
    pub async fn change_password(&self, current: &str, new: &str) -> std::result::Result<(), AuthError> {
        if !self.verify_admin(current).await {
            tokio::time::sleep(Duration::from_millis(500)).await;
            return Err(AuthError::Unauthenticated("current password is wrong".into()));
        }
        Self::check_new_password(new).map_err(AuthError::Forbidden)?;
        self.save_admin(new).await.map_err(|e| AuthError::Forbidden(e.to_string()))?;
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).clear();
        tracing::info!("admin password changed; sessions ended");
        Ok(())
    }

    /// Log in as admin; returns a session token for the cookie.
    pub async fn login(&self, user: &str, password: &str) -> std::result::Result<String, AuthError> {
        self.reload_if_stale().await;
        if user != ADMIN_USER || !self.verify_admin(password).await {
            tokio::time::sleep(Duration::from_millis(500)).await;
            return Err(AuthError::Unauthenticated("invalid user name or password".into()));
        }
        let token = random_token(32);
        let mut s = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        s.retain(|_, t| t.elapsed() < SESSION_TTL);
        s.insert(sha(token.as_bytes()), Instant::now());
        Ok(token)
    }

    pub fn logout(&self, session: &str) {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).remove(&sha(session.as_bytes()));
    }

    /// Create an API key. Returns the record and the secret (shown once).
    pub async fn create_key(&self, name: &str, permission: Permission) -> Result<(ApiKey, String)> {
        let secret = format!("kx_{}", random_token(32));
        let h = sha(secret.as_bytes());
        let key = ApiKey { id: hex(&h[..6]), name: name.to_string(), permission, created: now_ms(), sha256: hex(&h) };
        let rec = serde_json::to_string(&key).map_err(|e| Error::Storage(e.to_string()))?;
        self.store.put(&format!("{KEY_APIKEY}{}", key.id), &rec).await?;
        self.cache.write().unwrap_or_else(|e| e.into_inner()).keys.insert(h, key.clone());
        Ok((ApiKey { sha256: String::new(), ..key }, secret))
    }

    pub fn list_keys(&self) -> Vec<ApiKey> {
        let mut v: Vec<ApiKey> = self
            .cache
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .keys
            .values()
            .map(|k| ApiKey { sha256: String::new(), ..k.clone() })
            .collect();
        v.sort_by(|a, b| (a.created, &a.name, &a.id).cmp(&(b.created, &b.name, &b.id)));
        v
    }

    /// Revoke a key by id. `Ok(false)` if there is no such key.
    pub async fn revoke_key(&self, id: &str) -> Result<bool> {
        let found = self.cache.read().unwrap_or_else(|e| e.into_inner()).keys.values().any(|k| k.id == id);
        if !found {
            return Ok(false);
        }
        self.store.delete(&format!("{KEY_APIKEY}{id}")).await?;
        self.cache.write().unwrap_or_else(|e| e.into_inner()).keys.retain(|_, k| k.id != id);
        Ok(true)
    }

    fn key_principal(&self, secret: &str) -> Option<Principal> {
        let h = sha(secret.as_bytes());
        self.cache
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .keys
            .get(&h)
            .map(|k| Principal::ApiKey { id: k.id.clone(), permission: k.permission })
    }

    /// Identify a request from its `Authorization` header and session cookie.
    pub async fn authenticate(
        &self,
        authorization: Option<&str>,
        session: Option<&str>,
    ) -> std::result::Result<Principal, AuthError> {
        if let Some(h) = authorization {
            let (scheme, rest) = h.split_once(' ').unwrap_or((h, ""));
            let rest = rest.trim();
            if scheme.eq_ignore_ascii_case("bearer") {
                return self.key_principal(rest).ok_or_else(|| AuthError::Unauthenticated("invalid api key".into()));
            }
            if scheme.eq_ignore_ascii_case("basic") {
                let decoded = STANDARD.decode(rest).ok().and_then(|b| String::from_utf8(b).ok());
                let Some((user, pass)) = decoded.as_deref().and_then(|d| d.split_once(':')) else {
                    return Err(AuthError::Unauthenticated("malformed basic credentials".into()));
                };
                // An API key may be sent as the Basic password (any user name),
                // for clients that only support Basic auth.
                if pass.starts_with("kx_") {
                    return self
                        .key_principal(pass)
                        .ok_or_else(|| AuthError::Unauthenticated("invalid api key".into()));
                }
                let fp = sha(format!("{user}\0{pass}").as_bytes());
                let cached = self
                    .basic_ok
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&fp)
                    .is_some_and(|t| t.elapsed() < BASIC_CACHE_TTL);
                if cached {
                    return Ok(Principal::Admin);
                }
                if user == ADMIN_USER && self.verify_admin(pass).await {
                    self.basic_ok.lock().unwrap_or_else(|e| e.into_inner()).insert(fp, Instant::now());
                    return Ok(Principal::Admin);
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
                return Err(AuthError::Unauthenticated("invalid user name or password".into()));
            }
            return Err(AuthError::Unauthenticated(format!("unsupported authorization scheme '{scheme}'")));
        }
        if let Some(s) = session {
            let ok = self
                .sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(&sha(s.as_bytes()))
                .is_some_and(|t| t.elapsed() < SESSION_TTL);
            if ok {
                return Ok(Principal::Admin);
            }
        }
        Ok(Principal::Anonymous)
    }

    /// May `p` do something that needs `need`?
    pub fn authorize(&self, p: &Principal, need: Need) -> std::result::Result<(), AuthError> {
        let allowed = match (p, need) {
            (_, Need::Nothing) | (Principal::Admin, _) => true,
            (Principal::ApiKey { .. }, Need::Admin) => false,
            (Principal::ApiKey { permission, .. }, Need::Read) => permission.allows(Permission::Read),
            (Principal::ApiKey { permission, .. }, Need::Write) => permission.allows(Permission::Write),
            (Principal::Anonymous, Need::Admin) => false,
            (Principal::Anonymous, _) => self.mode != AccessMode::Authenticated,
        };
        if allowed {
            Ok(())
        } else if *p == Principal::Anonymous {
            Err(AuthError::Unauthenticated("authentication required".into()))
        } else {
            Err(AuthError::Forbidden(format!("{need:?} access denied")))
        }
    }

    /// Telnet `auth <key>`: the key must allow writes.
    pub fn telnet_key_ok(&self, secret: &str) -> bool {
        matches!(self.key_principal(secret), Some(Principal::ApiKey { permission, .. }) if permission.allows(Permission::Write))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemorySecretStore;

    async fn sec(mode: AccessMode) -> Security {
        Security::open(mode, Arc::new(MemorySecretStore::default())).await
    }

    #[tokio::test]
    async fn setup_login_and_password_change() {
        let s = sec(AccessMode::Passwordless).await;
        assert!(!s.admin_set());
        let token = s.setup_token().expect("token generated");
        assert!(matches!(s.setup("wrong", "long enough password").await, Err(AuthError::Unauthenticated(_))));
        assert!(matches!(s.setup(&token, "short").await, Err(AuthError::Forbidden(_))));
        s.setup(&token, "correct horse battery").await.unwrap();
        assert!(s.admin_set() && s.setup_token().is_none());
        assert!(s.setup(&token, "correct horse battery").await.is_err(), "setup only once");

        assert!(s.login("admin", "nope").await.is_err());
        let session = s.login("admin", "correct horse battery").await.unwrap();
        assert_eq!(s.authenticate(None, Some(&session)).await.unwrap(), Principal::Admin);
        let basic = format!("Basic {}", STANDARD.encode("admin:correct horse battery"));
        assert_eq!(s.authenticate(Some(&basic), None).await.unwrap(), Principal::Admin);

        s.change_password("correct horse battery", "another long password").await.unwrap();
        assert_eq!(s.authenticate(None, Some(&session)).await.unwrap(), Principal::Anonymous, "sessions ended");
        assert!(s.authenticate(Some(&basic), None).await.is_err(), "basic cache cleared");
        s.logout(&session);
    }

    #[tokio::test]
    async fn api_keys_and_modes() {
        let open = sec(AccessMode::Passwordless).await;
        assert!(open.authorize(&Principal::Anonymous, Need::Write).is_ok());
        assert!(open.authorize(&Principal::Anonymous, Need::Admin).is_err());

        let s = sec(AccessMode::Authenticated).await;
        assert!(matches!(s.authorize(&Principal::Anonymous, Need::Read), Err(AuthError::Unauthenticated(_))));
        assert!(s.authorize(&Principal::Anonymous, Need::Nothing).is_ok());

        let (ro, ro_secret) = s.create_key("dashboards", Permission::Read).await.unwrap();
        let (_, rw_secret) = s.create_key("collector", Permission::ReadWrite).await.unwrap();
        assert!(ro.sha256.is_empty(), "hash not returned");
        let p = s.authenticate(Some(&format!("Bearer {ro_secret}")), None).await.unwrap();
        assert!(s.authorize(&p, Need::Read).is_ok());
        assert!(matches!(s.authorize(&p, Need::Write), Err(AuthError::Forbidden(_))));
        assert!(s.authorize(&p, Need::Admin).is_err());
        let basic = format!("Basic {}", STANDARD.encode(format!("x:{rw_secret}")));
        let p = s.authenticate(Some(&basic), None).await.unwrap();
        assert!(s.authorize(&p, Need::Write).is_ok());
        assert!(s.telnet_key_ok(&rw_secret) && !s.telnet_key_ok(&ro_secret));
        assert!(s.authenticate(Some("Bearer kx_nope"), None).await.is_err());

        assert_eq!(s.list_keys().len(), 2);
        assert!(s.revoke_key(&ro.id).await.unwrap());
        assert!(!s.revoke_key(&ro.id).await.unwrap());
        assert!(s.authenticate(Some(&format!("Bearer {ro_secret}")), None).await.is_err());
    }

    #[tokio::test]
    async fn records_survive_reopen() {
        let store: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());
        let s = Security::open(AccessMode::Authenticated, store.clone()).await;
        s.setup(&s.setup_token().unwrap(), "correct horse battery").await.unwrap();
        let (_, secret) = s.create_key("k", Permission::Write).await.unwrap();
        let s2 = Security::open(AccessMode::Authenticated, store).await;
        assert!(s2.admin_set() && s2.setup_token().is_none());
        assert!(s2.login("admin", "correct horse battery").await.is_ok());
        assert!(s2.telnet_key_ok(&secret));
    }
}
