//! A small example connector: a few simulated sensors doing a random walk,
//! one sample per sensor per second, plus a health report every 10 s.
//!
//! ```text
//! KAIROX_CONNECTOR_URL=http://127.0.0.1:8090 KAIROX_API_KEY=kx_... \
//!     cargo run -p kairox-connector-sdk --example random_walk
//! ```
//! Stop it with Ctrl-C; it flushes before it exits.

use kairox_connector_sdk::{Client, ClientConfig, Health, Quality, Sample, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SETTINGS_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "sensors": { "type": "integer", "minimum": 1, "default": 3, "title": "Simulated sensors" }
  }
}"#;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    let url = std::env::var("KAIROX_CONNECTOR_URL").unwrap_or_else(|_| "http://127.0.0.1:8090".into());
    let sensors: usize = std::env::var("SENSORS").ok().and_then(|s| s.parse().ok()).unwrap_or(3);

    let cfg = ClientConfig::new(url, "random-walk")
        .connector_version(env!("CARGO_PKG_VERSION"))
        .api_key(std::env::var("KAIROX_API_KEY").ok())
        .settings_schema(SETTINGS_SCHEMA);
    let client = Client::connect(cfg).await?;
    println!("connected; writing example.random_walk for {sensors} sensors, Ctrl-C to stop");

    let mut values = vec![50.0f64; sensors];
    // A tiny xorshift generator keeps the example free of extra dependencies.
    let mut rng = 0x2545_f491_4f6c_dd1du64;
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut n = 0u64;
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = tokio::signal::ctrl_c() => break,
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
        for (i, v) in values.iter_mut().enumerate() {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            *v += (rng % 2001) as f64 / 1000.0 - 1.0;
            // Out-of-range readings are kept, flagged as uncertain.
            let q = if (0.0..=100.0).contains(v) { Quality::Good } else { Quality::Uncertain };
            let s =
                Sample::new("example.random_walk", now, Value::Double(*v)).tag("sensor", format!("s{i}")).quality(q);
            client.send(s).await?;
        }
        n += 1;
        if n.is_multiple_of(10) {
            let h = Health { healthy: true, message: format!("{sensors} sensors"), samples_per_second: sensors as f64 };
            match client.report_health(&h).await {
                Ok(r) if !r.node_healthy => println!("node reports a problem: {}", r.message),
                Ok(_) => {}
                Err(e) => println!("health report failed: {e}"),
            }
            println!("{:?}", client.stats());
        }
    }
    let stats = client.close().await?;
    println!("stopped: {stats:?}");
    Ok(())
}
