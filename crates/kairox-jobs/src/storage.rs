//! Where finished job files are kept: local disk, or object storage.
//!
//! By default job files stay under `[jobs] dir` on the node that ran the
//! job. With `[jobs] storage` set, a finished job's files are uploaded
//! there, downloads stream from there, and they are deleted there when the
//! job expires. Any node that can reach the storage can then serve them.
//!
//! | `storage`                              | where                                         |
//! |----------------------------------------|-----------------------------------------------|
//! | `s3://bucket/folder`                   | Amazon S3; S3-compatible (MinIO, Ceph, R2) with the `endpoint` option |
//! | `az://container/folder`                | Azure Blob Storage (`account_name` option)    |
//! | `gs://bucket/folder`                   | Google Cloud Storage                          |
//! | `/mnt/share/kairox` or `file:///mnt/…` | a local or mounted directory                  |
//!
//! Credentials come from `[jobs.storage_options]` (the `object_store`
//! keys, with or without their `aws_`/`azure_`/`google_` prefix:
//! `access_key_id`, `secret_access_key`, `region`, `endpoint`,
//! `account_name`, `account_key`, `service_account_key`, ...), else from
//! the provider's usual environment variables (`AWS_ACCESS_KEY_ID`,
//! `AZURE_STORAGE_ACCOUNT_KEY`, `GOOGLE_SERVICE_ACCOUNT`, ...), else from
//! the machine's role or managed identity.
//!
//! Files are stored as `<folder>/<job id>/<file name>`. Jobs still write
//! their files under `[jobs] dir` first, so it needs room for the largest
//! file; the local copy is removed after the upload.
//!
//! Errors are put in words an admin can act on ("bucket not found",
//! "access denied", "cannot reach the storage service"), and
//! [`test_connection`] writes, reads back and deletes a small file so a
//! settings page can check a location before saving it.

use crate::random_hex;
use bytes::Bytes;
use futures::{StreamExt, TryStreamExt, stream::BoxStream};
use kairox_core::{Error, Result};
use object_store::aws::{AmazonS3Builder, AmazonS3ConfigKey};
use object_store::azure::{AzureConfigKey, MicrosoftAzureBuilder};
use object_store::gcp::{GoogleCloudStorageBuilder, GoogleConfigKey};
use object_store::local::LocalFileSystem;
use object_store::memory::InMemory;
use object_store::path::Path as Key;
use object_store::{ClientConfigKey, ObjectStore, ObjectStoreExt, PutPayload, RetryConfig};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

/// Where job files go. An empty `location` keeps them on local disk only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageConfig {
    /// `s3://bucket/folder`, `az://container/folder`, `gs://bucket/folder`,
    /// or a directory.
    pub location: String,
    /// Credentials and settings, e.g. `region`, `endpoint`,
    /// `access_key_id`, `secret_access_key`, `account_name`, `account_key`.
    #[serde(default)]
    pub options: BTreeMap<String, String>,
}

impl StorageConfig {
    pub fn new(location: impl Into<String>) -> Self {
        StorageConfig { location: location.into(), options: BTreeMap::new() }
    }

    /// Set an option (builder style).
    pub fn option(mut self, key: &str, value: &str) -> Self {
        self.options.insert(key.to_string(), value.to_string());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    S3,
    Azure,
    Gcs,
    Local,
    Memory,
}

impl Provider {
    /// What the top level is called.
    fn bucket(self) -> &'static str {
        match self {
            Provider::S3 | Provider::Gcs => "bucket",
            Provider::Azure => "container",
            Provider::Local | Provider::Memory => "directory",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Provider::S3 => "S3",
            Provider::Azure => "Azure Blob Storage",
            Provider::Gcs => "Google Cloud Storage",
            Provider::Local => "a directory",
            Provider::Memory => "memory",
        }
    }
}

/// An opened storage location.
#[derive(Clone, Debug)]
pub struct ObjectStorage {
    store: Arc<dyn ObjectStore>,
    prefix: Key,
    display: String,
    provider: Provider,
}

/// Parse an option key for one provider, with or without its prefix.
fn key<K: FromStr>(k: &str, prefix: &str, p: Provider) -> std::result::Result<K, String> {
    let k = k.trim().to_ascii_lowercase();
    k.parse().or_else(|_| format!("{prefix}{k}").parse()).map_err(|_| {
        format!("unknown storage option '{k}' for {}; see the storage options in docs/features.md", p.name())
    })
}

fn no_options(cfg: &StorageConfig, p: Provider) -> std::result::Result<(), String> {
    match cfg.options.keys().next() {
        Some(k) => Err(format!("the storage option '{k}' does not apply to {}", p.name())),
        None => Ok(()),
    }
}

impl ObjectStorage {
    /// Open a location. No network traffic: a wrong bucket or key shows
    /// up on first use, or with [`ObjectStorage::test`].
    pub fn open(cfg: &StorageConfig) -> std::result::Result<ObjectStorage, String> {
        Self::build(cfg, false)
    }

    fn build(cfg: &StorageConfig, quick: bool) -> std::result::Result<ObjectStorage, String> {
        let raw = cfg.location.trim();
        // `s3://` must stay a URL; `s3://b/x/` is shown as `s3://b/x`.
        let loc = match raw.trim_end_matches('/') {
            t if t.ends_with(':') => raw,
            t => t,
        };
        if loc.is_empty() {
            return Err(
                "the storage location is empty; give s3://bucket/folder, az://container/folder, gs://bucket/folder \
                 or a directory"
                    .into(),
            );
        }
        if !loc.contains("://") {
            return Self::local(std::path::Path::new(loc), cfg);
        }
        let url = url::Url::parse(loc).map_err(|e| format!("'{loc}' is not a valid storage location: {e}"))?;
        let scheme = url.scheme().to_ascii_lowercase();
        let provider = match scheme.as_str() {
            "s3" | "s3a" => Provider::S3,
            "az" | "azure" | "abfs" | "abfss" | "adl" => Provider::Azure,
            "gs" | "gcs" => Provider::Gcs,
            "file" => {
                let p = url.to_file_path().map_err(|_| format!("'{loc}' is not a valid directory"))?;
                return Self::local(&p, cfg);
            }
            "memory" => {
                no_options(cfg, Provider::Memory)?;
                let prefix = Key::from_url_path(url.path()).map_err(|e| e.to_string())?;
                return Ok(ObjectStorage {
                    store: Arc::new(InMemory::new()),
                    prefix,
                    display: loc.to_string(),
                    provider: Provider::Memory,
                });
            }
            "http" | "https" => {
                return Err("for S3-compatible storage give s3://bucket/folder and set the endpoint option to the \
                            service's URL"
                    .into());
            }
            other => return Err(format!("unknown storage type '{other}://'; use s3://, az://, gs:// or a directory")),
        };
        let bucket = provider.bucket();
        if url.host_str().is_none_or(str::is_empty) {
            return Err(format!("name the {bucket}: {scheme}://<{bucket}>/<folder>"));
        }
        let prefix = Key::from_url_path(url.path()).map_err(|e| format!("the folder in '{loc}': {e}"))?;
        let base = match provider {
            Provider::Gcs => format!("gs://{}", url.host_str().unwrap_or_default()),
            _ => url[..url::Position::BeforePath].to_string(),
        };
        let retry = if quick {
            RetryConfig { max_retries: 1, retry_timeout: Duration::from_secs(20), backoff: Default::default() }
        } else {
            RetryConfig::default()
        };
        let connect = if quick { "10s" } else { "30s" };
        let built = match provider {
            Provider::S3 => {
                let mut b = AmazonS3Builder::from_env()
                    .with_url(base)
                    .with_retry(retry)
                    .with_config(AmazonS3ConfigKey::Client(ClientConfigKey::ConnectTimeout), connect);
                for (k, v) in &cfg.options {
                    b = b.with_config(key(k, "aws_", provider)?, v);
                }
                b.build().map(|s| Arc::new(s) as Arc<dyn ObjectStore>)
            }
            Provider::Azure => {
                let mut b = MicrosoftAzureBuilder::from_env()
                    .with_url(base)
                    .with_retry(retry)
                    .with_config(AzureConfigKey::Client(ClientConfigKey::ConnectTimeout), connect);
                for (k, v) in &cfg.options {
                    b = b.with_config(key(k, "azure_", provider)?, v);
                }
                b.build().map(|s| Arc::new(s) as Arc<dyn ObjectStore>)
            }
            _ => {
                let mut b = GoogleCloudStorageBuilder::from_env()
                    .with_url(base)
                    .with_retry(retry)
                    .with_config(GoogleConfigKey::Client(ClientConfigKey::ConnectTimeout), connect);
                for (k, v) in &cfg.options {
                    b = b.with_config(key(k, "google_", provider)?, v);
                }
                b.build().map(|s| Arc::new(s) as Arc<dyn ObjectStore>)
            }
        };
        let store = built.map_err(|e| setup_error(&e, provider))?;
        Ok(ObjectStorage { store, prefix, display: loc.to_string(), provider })
    }

    fn local(p: &std::path::Path, cfg: &StorageConfig) -> std::result::Result<ObjectStorage, String> {
        no_options(cfg, Provider::Local)?;
        std::fs::create_dir_all(p).map_err(|e| format!("cannot create the directory {}: {e}", p.display()))?;
        let store = LocalFileSystem::new_with_prefix(p).map_err(|e| format!("directory {}: {e}", p.display()))?;
        Ok(ObjectStorage {
            store: Arc::new(store),
            prefix: Key::default(),
            display: p.display().to_string(),
            provider: Provider::Local,
        })
    }

    /// The location as configured, for display (no credentials in it).
    pub fn location(&self) -> &str {
        &self.display
    }

    pub fn provider(&self) -> Provider {
        self.provider
    }

    fn file_key(&self, job: &str, name: &str) -> Key {
        self.prefix.clone().join(job).join(name)
    }

    /// A key given by a user, relative to the location (a full
    /// `<location>/...` is accepted too).
    fn user_key(&self, k: &str) -> Result<Key> {
        let k = k.trim();
        let rel = k.strip_prefix(self.display.as_str()).unwrap_or(k).trim_start_matches('/');
        let bad = || Error::Storage(format!("'{k}' is not a valid file name in {}", self.display));
        if rel.is_empty() || rel.split('/').any(|s| s.is_empty() || s == "." || s == "..") {
            return Err(bad());
        }
        let rel = Key::parse(rel).map_err(|_| bad())?;
        Ok(Key::from_iter(self.prefix.parts().chain(rel.parts())))
    }

    /// An object store error in words, logged in full.
    fn explain(&self, e: &object_store::Error, doing: &str) -> Error {
        tracing::warn!(location = self.display, error = %e, "{doing} failed");
        Error::Storage(format!("{doing} {}: {}", self.display, reason(e, self.provider)))
    }

    fn explain_io(&self, e: std::io::Error, doing: &str) -> Error {
        match e.get_ref().and_then(|x| x.downcast_ref::<object_store::Error>()) {
            Some(os) => self.explain(os, doing),
            None => Error::Storage(format!("{doing} {}: {e}", self.display)),
        }
    }

    /// Upload a finished job file, streaming (multipart for big files).
    pub async fn upload(&self, job: &str, name: &str, local: &std::path::Path) -> Result<()> {
        let mut f = tokio::fs::File::open(local).await?;
        let mut w =
            object_store::buffered::BufWriter::with_capacity(self.store.clone(), self.file_key(job, name), 8 << 20);
        if let Err(e) = tokio::io::copy(&mut f, &mut w).await {
            let _ = w.abort().await;
            return Err(self.explain_io(e, "uploading to"));
        }
        w.shutdown().await.map_err(|e| self.explain_io(e, "uploading to"))
    }

    /// Size and contents of a job's file.
    pub async fn read(&self, job: &str, name: &str) -> Result<(u64, BoxStream<'static, std::io::Result<Bytes>>)> {
        self.get(&self.file_key(job, name)).await
    }

    async fn get(&self, k: &Key) -> Result<(u64, BoxStream<'static, std::io::Result<Bytes>>)> {
        let r = self.store.get(k).await.map_err(|e| self.explain(&e, "reading from"))?;
        let size = r.meta.size;
        Ok((size, r.into_stream().map_err(std::io::Error::from).boxed()))
    }

    /// Copy a file (named relative to the location) to local disk; its size.
    pub async fn download(&self, name: &str, local: &std::path::Path) -> Result<u64> {
        let k = self.user_key(name)?;
        let (_, mut s) = self.get(&k).await?;
        let mut f = tokio::fs::File::create(local).await?;
        let mut n = 0u64;
        while let Some(chunk) = s.next().await {
            let chunk = chunk.map_err(|e| self.explain_io(e, "reading from"))?;
            n += chunk.len() as u64;
            f.write_all(&chunk).await?;
        }
        f.sync_all().await?;
        Ok(n)
    }

    /// Delete every file of a job.
    pub async fn delete_job(&self, job: &str) -> Result<()> {
        let dir = self.prefix.clone().join(job);
        let keys: Vec<Key> = self
            .store
            .list(Some(&dir))
            .map_ok(|m| m.location)
            .try_collect()
            .await
            .map_err(|e| self.explain(&e, "listing"))?;
        for k in keys {
            match self.store.delete(&k).await {
                Ok(()) | Err(object_store::Error::NotFound { .. }) => {}
                Err(e) => return Err(self.explain(&e, "deleting from")),
            }
        }
        Ok(())
    }

    /// Write, read back and delete a small file.
    pub async fn test(&self) -> std::result::Result<(), String> {
        let k = self.prefix.clone().join(format!("kairox-test-{}", random_hex(6)).as_str());
        let body: &'static [u8] = b"KairoX storage test\n";
        self.store
            .put(&k, PutPayload::from_static(body))
            .await
            .map_err(|e| self.explain(&e, "writing a test file to").to_string())?;
        let got = async { self.store.get(&k).await?.bytes().await }
            .await
            .map_err(|e| self.explain(&e, "reading the test file back from").to_string())?;
        if got.as_ref() != body {
            return Err(format!("the test file read back from {} was different", self.display));
        }
        self.store.delete(&k).await.map_err(|e| self.explain(&e, "deleting the test file from").to_string())?;
        Ok(())
    }
}

/// An error building a store (no request made yet).
fn setup_error(e: &object_store::Error, p: Provider) -> String {
    let raw = e.to_string();
    let low = raw.to_ascii_lowercase();
    if low.contains("account") && p == Provider::Azure {
        return format!(
            "Azure needs the storage account: set the account_name option (or AZURE_STORAGE_ACCOUNT_NAME) ({raw})"
        );
    }
    format!("{} storage: {raw}", p.name())
}

/// The likely cause of a failed request, in words an admin can act on.
pub fn reason(e: &object_store::Error, p: Provider) -> String {
    use object_store::Error as E;
    let raw = e.to_string();
    let low = raw.to_ascii_lowercase();
    let b = p.bucket();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if has(&[
        "nosuchbucket",
        "bucket does not exist",
        "containernotfound",
        "container does not exist",
        "the specified bucket",
    ]) {
        return format!("{b} not found: check the {b} name and that it exists");
    }
    if has(&["permanentredirect", "authorizationheadermalformed", "wrong region", "incorrect region"]) {
        return "the bucket is in another region: set the region option".into();
    }
    if has(&["invalidaccesskeyid", "signaturedoesnotmatch", "authenticationfailed", "invalid_grant", "expiredtoken"])
        || matches!(e, E::Unauthenticated { .. })
    {
        return "the credentials were rejected: check the access key and secret (or the account key)".into();
    }
    if has(&["accessdenied", "authorizationpermissionmismatch", "authorizationfailure", "forbidden"])
        || matches!(e, E::PermissionDenied { .. })
    {
        return format!(
            "access denied: the credentials may not use this {b} (they need to list, read, write and delete)"
        );
    }
    if let E::NotFound { path, .. } = e {
        return format!("not found: {path}");
    }
    if has(&["credential", "no valid", "metadata endpoint", "imds"]) {
        return "no credentials found: set the access key options, or the provider's environment variables".into();
    }
    if has(&["error sending request", "dns", "connect", "timed out", "timeout", "unreachable", "refused"]) {
        return "cannot reach the storage service: check the endpoint, the network and the firewall".into();
    }
    raw
}

/// The result of [`test_connection`], ready to return from an API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageTest {
    pub ok: bool,
    pub location: String,
    pub provider: Option<Provider>,
    /// "Connected" or what went wrong.
    pub message: String,
    pub millis: u64,
}

/// Check a location before using it: open it, then write, read back and
/// delete a small file. Fails fast (a few retries, short timeouts).
pub async fn test_connection(cfg: &StorageConfig) -> StorageTest {
    let started = Instant::now();
    let done = |ok, provider, message: String| StorageTest {
        ok,
        location: cfg.location.trim().to_string(),
        provider,
        message,
        millis: started.elapsed().as_millis() as u64,
    };
    let s = match ObjectStorage::build(cfg, true) {
        Ok(s) => s,
        Err(m) => return done(false, None, m),
    };
    match s.test().await {
        Ok(()) => {
            done(true, Some(s.provider), format!("connected: wrote, read and deleted a test file in {}", s.display))
        }
        Err(m) => done(false, Some(s.provider), m),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations() {
        let s3 = ObjectStorage::open(&StorageConfig::new("s3://plant-data/kairox/jobs/").option("region", "eu-west-1"))
            .unwrap();
        assert_eq!(s3.provider(), Provider::S3);
        assert_eq!(s3.location(), "s3://plant-data/kairox/jobs");
        assert_eq!(s3.file_key("j1", "data.csv").as_ref(), "kairox/jobs/j1/data.csv");
        assert_eq!(s3.user_key("other/x.jsonl").unwrap().as_ref(), "kairox/jobs/other/x.jsonl");
        assert_eq!(s3.user_key("s3://plant-data/kairox/jobs/a/b").unwrap().as_ref(), "kairox/jobs/a/b");
        assert!(s3.user_key("../secret").is_err());
        assert!(s3.user_key("").is_err());

        let az = StorageConfig::new("az://backups/kx").option("account_name", "plant").option("account_key", "a2V5");
        assert_eq!(ObjectStorage::open(&az).unwrap().provider(), Provider::Azure);
        let gs = ObjectStorage::open(&StorageConfig::new("gcs://bucket")).unwrap();
        assert_eq!(gs.provider(), Provider::Gcs);
        assert_eq!(gs.file_key("j", "f").as_ref(), "j/f");

        let e = |c: StorageConfig| ObjectStorage::open(&c).unwrap_err();
        assert!(e(StorageConfig::new("")).contains("empty"));
        assert!(e(StorageConfig::new("ftp://x/y")).contains("unknown storage type"));
        assert!(e(StorageConfig::new("https://minio:9000/b")).contains("endpoint"));
        assert!(e(StorageConfig::new("s3://b").option("colour", "red")).contains("unknown storage option 'colour'"));
        assert!(e(StorageConfig::new("memory://").option("region", "x")).contains("does not apply"));
        // `allow_http` only exists as `aws_allow_http`; the prefix is added.
        ObjectStorage::open(
            &StorageConfig::new("s3://b").option("endpoint", "http://127.0.0.1:9000").option("allow_http", "true"),
        )
        .unwrap();
    }

    #[test]
    fn reasons() {
        let generic = |m: &str| object_store::Error::Generic { store: "S3", source: m.to_string().into() };
        assert!(
            reason(&generic("Client error with status 404: <Code>NoSuchBucket</Code>"), Provider::S3)
                .starts_with("bucket not found")
        );
        assert!(reason(&generic("<Code>ContainerNotFound</Code>"), Provider::Azure).starts_with("container not found"));
        assert!(reason(&generic("status 403: <Code>AccessDenied</Code>"), Provider::S3).starts_with("access denied"));
        assert!(
            reason(&generic("<Code>InvalidAccessKeyId</Code>"), Provider::S3).contains("credentials were rejected")
        );
        assert!(reason(&generic("error sending request for url"), Provider::S3).starts_with("cannot reach"));
        let denied = object_store::Error::PermissionDenied { path: "x".into(), source: "no".into() };
        assert!(reason(&denied, Provider::Gcs).contains("may not use this bucket"));
    }

    #[tokio::test]
    async fn local_directory_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("share");
        let t = test_connection(&StorageConfig::new(target.to_string_lossy())).await;
        assert!(t.ok, "{t:?}");
        assert_eq!(t.provider, Some(Provider::Local));
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0, "the test file is deleted");

        let s = ObjectStorage::open(&StorageConfig::new(target.to_string_lossy())).unwrap();
        let src = dir.path().join("src.bin");
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
        std::fs::write(&src, &data).unwrap();
        s.upload("job1", "data.bin", &src).await.unwrap();
        assert_eq!(std::fs::read(target.join("job1").join("data.bin")).unwrap(), data);

        let (size, stream) = s.read("job1", "data.bin").await.unwrap();
        assert_eq!(size, data.len() as u64);
        let got: Vec<Bytes> = stream.try_collect().await.unwrap();
        assert_eq!(got.concat(), data);

        let back = dir.path().join("back.bin");
        assert_eq!(s.download("job1/data.bin", &back).await.unwrap(), data.len() as u64);
        assert_eq!(std::fs::read(&back).unwrap(), data);
        let missing = s.download("job1/nope", &back).await.unwrap_err().to_string();
        assert!(missing.contains("not found"), "{missing}");

        s.delete_job("job1").await.unwrap();
        assert!(s.read("job1", "data.bin").await.is_err());
    }

    #[tokio::test]
    async fn memory_and_bad_locations() {
        let t = test_connection(&StorageConfig::new("memory:///jobs")).await;
        assert!(t.ok, "{t:?}");
        let t = test_connection(&StorageConfig::new("s3://")).await;
        assert!(!t.ok && t.message.contains("name the bucket"), "{t:?}");
    }
}
