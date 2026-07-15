---
status: done
priority: high
scheduled: 2026-07-15
projects:
  - brptui
dateCreated: 2026-07-15T12:34:21.403+08:00
dateModified: 2026-07-15T13:57:33.193+08:00
tags:
  - task
completedDate: 2026-07-15
---

## Design

Extend the model to support a resources panel alongside the existing entities panel.

### New Message variants

```rust
UpdateResources(Vec<String>),      // List of resource type paths
UpdateResourceValue(Value),        // Value of selected resource
SpawnResourceThread,               // Trigger resource value polling
```

### New Focus variant

```rust
Focus::Resources,  // When the resources panel is focused
```

### New fields in `State::Connected`

```rust
resources: Vec<String>,                       // List of resource type paths
resources_list: PaginatedListState,           // Pagination state for resources
selected_resource: Option<String>,            // Currently selected resource path
resource_value: Option<Value>,                // Value of selected resource
resource_thread_quitter: Option<ThreadQuitToken>, // Signal to stop resource polling
```

### Defaults
In `handle_update_entities` (the first connection handler), set:
- `resources: Vec::new()`
- `resources_list: PaginatedListState::default()`
- `selected_resource: None`
- `resource_value: None`
- `resource_thread_quitter: None`

Also spawn the resource list thread: after spawning entity query thread, also spawn `brp::handle_resource_querying`.

### New message handlers

- **`handle_update_resources(model, Vec<String>)`**: Replaces `resources` field in state
- **`handle_update_resource_value(model, Value)`**: Replaces `resource_value` field in state
- **`handle_spawn_resource_thread(model)`**: Kills existing resource thread, spawns new one for the selected resource using `brp::handle_resource_value_querying`

### Updated navigation handlers

In `handle_move_left`, `handle_move_right`, `handle_move_up`, `handle_move_down`, etc., add cases for `Focus::Resources`. When navigating up/down in Resources list, trigger `SpawnResourceThread` (same pattern as `SpawnComponnentsThread` for entities).

### Updated delete handler

When `Focus::Resources` is active and Delete is pressed: call `brp::remove_resource_request` (to be added in task 1) with `BrpRemoveResourcesParams { resource }` in a spawned thread.

Note: `BrpRemoveResourcesParams` is already available in `bevy_remote::builtin_methods`.

### New search support

Extend `SearchState::matches_resource(&self, path: &str, value: &Value) -> bool` to filter resources by name or value content.
