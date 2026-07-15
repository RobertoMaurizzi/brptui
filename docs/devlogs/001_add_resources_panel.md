# 001 — Add Resources Panel

Adds a Resources tab alongside the existing Entities tab, using the BRP resource
methods already available in `bevy_remote` 0.19.

## What was done

### brp.rs — backend request functions

Added four request functions and two background thread functions:

| Function | BRP method | Purpose |
|----------|-----------|---------|
| `resource_list_request` | `world.list_resources` | List all registered resource types |
| `resource_get_request` | `world.get_resources` | Get a resource's value |
| `resource_remove_request` | `world.remove_resources` | Remove a resource |
| `handle_resource_querying` | (thread) | Polls resource list on an interval |
| `handle_resource_value_querying` | (thread) | Polls selected resource's value on an interval |

### main.rs — model and UI

- Added `Tab` enum (`Entities` / `Resources`) to track the active tab
- Added `Focus::Resources` variant
- Added `Message` variants: `UpdateResources`, `UpdateResourceValue`,
  `SpawnResourceThread`, `ToggleTab`
- Added state fields: `resources`, `resources_list`, `selected_resource`,
  `resource_value`, `resource_thread_quitter`, `tab`
- Tab key toggles between Entities and Resources tabs
- Resources tab shows a 2-panel layout: resource list + inspector
- The existing Inspector widget renders resource values
- `x` key deletes the selected resource via `world.remove_resources`
- Search/filter works on resource type paths (short names)
- Navigation (arrows, page up/down, home/end) works on the resources list

### events.rs

- `KeyCode::Tab` maps to `Message::ToggleTab`

## Problems encountered

### Borrow checker with `handle_spawn_resource_thread`

The original implementation used `if let Some(&resource_path) = ...` to
destructure the filtered resource list. Since `filtered: Vec<&String>` produces
`Option<&&String>`, the `&resource_path` pattern attempted to destructure
`&String` into `String`, which fails because `String` does not implement `Copy`.
The error manifested as a confusing E0521 ("borrowed data escapes outside of
function") rather than a type mismatch.

**Fix:** Used `.cloned().cloned()` to get an owned `Option<String>` instead.

### Stale resource values on unreflectable resources

Some resources cannot be serialized (e.g., they don't implement `Reflect`). When
such a resource was selected after a displayable one, the previous resource's
value persisted in the inspector because the value thread silently exited.

**Fix:** Changed `UpdateResourceValue` from `(Value)` to `(Option<Value>)`.
When a resource can't be fetched, the thread sends `UpdateResourceValue(None)`.
The state clears `resource_value` to `None` when spawning a new resource thread.
The view shows a help message when `selected_resource` is set but
`resource_value` is `None`, explaining that the type may not implement
`Reflect`.

## Known limitations

- **Assets**: `bevy_remote` 0.19 has no asset-querying methods. Assets cannot
  be inspected via BRP at this time.
- **Tab-aware search escape**: When searching on the Resources tab, pressing
  Esc always returns focus to Entities rather than back to Resources. This is
  pre-existing behavior — search focus currently always resets to Entities.
- **Resource mutation**: `world.remove_resources` is wired up, but
  `world.mutate_resources` and `world.insert_resources` are not exposed in the
  UI yet.
