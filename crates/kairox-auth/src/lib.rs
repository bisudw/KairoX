//! Security and access control (ADR 0006).
//!
//! Phase 1: access modes, mandatory admin password (Argon2id), API keys
//! (32 random bytes, stored as SHA-256), session cookies for the UI.
//! Phase 2: users, groups, per-metric ACL, mixed mode, audit log.
//! All security data lives in the Cassandra keyspace `kairos_security`
//! (tables users, api_keys, acl_rules, sessions, tls_material, audit_log)
//! and is cached in memory on every node.

pub mod acl;
pub mod security;
pub mod store;

use serde::{Deserialize, Serialize};

pub use acl::{AclRule, MetricPattern, Permission};
pub use security::{ApiKey, AuthError, Need, Principal, Security};
pub use store::{FileStore, MemorySecretStore, SecretStore};

/// How a node treats unauthenticated requests. The admin pages and APIs
/// always need the admin password, whatever the mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccessMode {
    /// Anyone who can reach the server can read and write (KairosDB behaviour).
    #[default]
    Passwordless,
    /// Open by default; metrics marked protected need a matching ACL entry.
    Mixed,
    /// Every request needs a user or API key; the ACL denies anything not granted.
    Authenticated,
}
