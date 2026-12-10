//! Cluster membership (phase 3; ADR 0007).
//!
//! One binary runs in a role. Nodes find the cluster through one discovery
//! method, then learn about each other by gossip (`chitchat`). Every series
//! hashes to one of [`VIRTUAL_SHARDS`] shards, spread over ingest nodes by
//! rendezvous hashing; points for a shard another node owns are forwarded
//! over gRPC (`tonic`).

use serde::Deserialize;

/// Number of virtual shards series are hashed into.
pub const VIRTUAL_SHARDS: u16 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeRole {
    /// Accept REST, telnet and connector writes; own shards; keep WAL and tails.
    Ingest,
    /// Serve queries and the UI; never write points.
    Query,
    /// Hold the shard map and schedule rollups (any 3 nodes).
    Coordinator,
    /// Everything on one node, for small installs and development.
    #[default]
    All,
}

/// How a new node finds the cluster.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "method", rename_all = "lowercase")]
pub enum Discovery {
    /// Fixed list of `host:port` seeds.
    Seeds { seeds: Vec<String> },
    /// DNS SRV or A records (`hickory-resolver`).
    Dns { name: String },
    /// Pods by label selector (`kube`).
    Kubernetes { namespace: String, label_selector: String },
    /// Multicast DNS on the local network (`mdns-sd`), for labs and small sites.
    Mdns,
}
