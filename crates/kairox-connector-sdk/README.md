# kairox-connector-sdk

Rust client for the KairoX connector API (`kairox.connector.v1`, gRPC). A
connector is a separate process (OPC UA, MQTT, Modbus, ...) that pushes data
points into a KairoX node.

```rust
use kairox_connector_sdk::{Client, ClientConfig, Sample, Value};

let client = Client::connect(
    ClientConfig::new("http://127.0.0.1:8090", "my-connector").api_key(Some("kx_...".into())),
).await?;
client.send(Sample::new("line1.speed", ts_ms, Value::Double(1.25)).tag("site", "north")).await?;
client.close().await?;
```

The SDK handles the handshake, batching, per-batch acks, backpressure
(`send` waits when the buffer is full), retries and reconnects. The protobuf
is compiled with `protox`, so no `protoc` is needed; the generated messages,
client and server trait are in `kairox_connector_sdk::proto`.

Example: `cargo run -p kairox-connector-sdk --example random_walk`.

Node setup, security and the protocol: [docs/connectors.md](../../docs/connectors.md).
