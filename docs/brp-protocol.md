# BRP Protocol Communication

This document describes how `brptui` communicates with Bevy applications using the Bevy Remote Protocol (BRP).

## Version Compatibility

`brptui` uses **`bevy_remote` 0.18**, which uses the `world.*` method naming convention. This is incompatible with Bevy apps using `bevy_remote` 0.15 or earlier (which use `bevy/*` method names).

| BRP Version | Method Prefix | Example |
|-------------|---------------|---------|
| 0.15 and earlier | `bevy/` | `bevy/query`, `bevy/get` |
| 0.18+ | `world.` | `world.query`, `world.get_components` |

## Connection Details

| Setting | Value |
|---------|-------|
| Host | `127.0.0.1` |
| Port | `15702` |
| Protocol | HTTP POST |
| Format | JSON-RPC 2.0 |

The socket address is defined as a constant in `src/brp.rs`:

```rust
pub const DEFAULT_SOCKET: SocketAddr =
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 15702);
```

## JSON-RPC Request Format

All BRP requests follow the JSON-RPC 2.0 specification:

```json
{
  "jsonrpc": "2.0",
  "method": "world.query",
  "id": null,
  "params": { ... }
}
```

The `request()` function in `brp.rs` (line 176-198) constructs and sends these requests:

1. Builds a `BrpRequest` struct with the method name and serialized params
2. POSTs to `http://127.0.0.1:15702` using `ureq`
3. Deserializes the response into a custom `BrpResponse` struct
4. Extracts the result payload or returns an error

### Why a Custom `BrpResponse`?

The `bevy_remote::BrpResponse` type uses `&'static str` for method names, which cannot be deserialized from JSON. `brptui` defines its own `BrpResponse` struct (line 201-206) that mirrors the original but uses owned `String` types.

## Supported BRP Methods

### `world.query`

Queries entities matching component filters. Used by the entity polling thread.

```rust
BrpQueryParams {
    data: BrpQuery {
        option: ComponentSelector::Paths(vec!["bevy_core::name::Name"]),  // optional components
        ..Default::default()
    },
    filter: BrpQueryFilter::default(),  // no filter = all entities
    strict: false,
}
```

Returns a list of entity rows, each containing the entity ID and requested component data.

### `world.list_components`

Lists all registered component types present on a specific entity. Used once when an entity is selected.

```rust
BrpListComponentsParams { entity: Entity }
```

Returns a `Vec<String>` of fully-qualified component type names.

### `world.get_components`

Retrieves the actual values of specified components on an entity. Used by the component polling thread.

```rust
BrpGetComponentsParams {
    entity: Entity,
    components: vec!["bevy_transform::components::transform::Transform", ...],
    strict: false,  // lenient mode: missing components return errors instead of failing
}
```

Returns a `BrpGetComponentsResponse::Lenient` with a map of component type names to their JSON-serialized values, plus a separate errors map.

### `world.despawn_entity`

Despawns (removes) an entity from the world. Triggered by pressing `x` in the Entities panel.

```rust
BrpDespawnEntityParams { entity: Entity }
```

### `world.remove_components`

Removes specific components from an entity. Triggered by pressing `x` in the Components panel.

```rust
BrpRemoveComponentsParams {
    entity: Entity,
    components: vec!["bevy_sprite::sprite::Sprite"],
}
```

## Polling Behavior

### Entity Polling

The entity query thread runs continuously, polling every ~100ms:

```
request → measure elapsed → sleep(100ms - elapsed) → repeat
```

The cooldown timing accounts for request duration, preventing tight loops when requests are slow. If a request takes longer than 100ms, the next request fires immediately.

### Component Polling

When an entity is selected:
1. A `world.list_components` request discovers all components on that entity
2. A background thread repeatedly sends `world.get_components` requests (~100ms interval)
3. When the user selects a different entity, the old thread is gracefully shut down via `ThreadQuitToken`
4. If the entity is deleted, the `world.get_components` fails and the thread exits silently

### Connection State Tracking

The entity thread tracks whether it was previously connected using a `was_connected` flag. `CommunicationFailed` is only sent once when transitioning from connected to disconnected, preventing message spam. When the Bevy app comes back online, the next successful query automatically transitions back to `Connected`.

## HTTP Client

`brptui` uses `ureq` (v2.12.1) as its HTTP client with these features:
- `json` feature enabled for automatic JSON serialization/deserialization
- `default-features = false` (no TLS needed for localhost communication)

`ureq` is a synchronous HTTP client, making it suitable for use in background threads without async runtime overhead.

## Bevy App Requirements

For `brptui` to connect, the Bevy app must have both plugins registered and use **`bevy_remote` 0.18+**:

```rust
use bevy::prelude::*;
use bevy::remote::{http::RemoteHttpPlugin, RemotePlugin};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(RemotePlugin::default())
        .add_plugins(RemoteHttpPlugin::default())
        .run();
}
```

This requires the `bevy_remote` feature enabled on the `bevy` crate:

```toml
[dependencies]
bevy = { version = "0.18", features = ["bevy_remote"] }
```

**Note**: `brptui` uses `bevy_remote` 0.18 which uses `world.*` method names. Bevy apps using older versions (0.15 and earlier) use `bevy/*` method names and are incompatible.
