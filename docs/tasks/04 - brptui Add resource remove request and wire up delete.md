---
status: done
priority: medium
scheduled: 2026-07-15
projects:
  - brptui
dateCreated: 2026-07-15T12:34:38.272+08:00
dateModified: 2026-07-15T13:57:34.152+08:00
tags:
  - task
completedDate: 2026-07-15
---

## Design

Add `resource_remove_request` to `brp.rs` and wire up the Delete key in the Resources panel.

### 1. `resource_remove_request` in brp.rs
- Takes `&SocketAddr` + `BrpRemoveResourcesParams { resource: String }`
- Uses `BRP_REMOVE_RESOURCE_METHOD` (`"world.remove_resources"`)
- Returns `anyhow::Result<()>` (response is null)
- Signature: `pub fn resource_remove_request(socket: &SocketAddr, params: BrpRemoveResourcesParams) -> anyhow::Result<()>`

### 2. Delete handler in main.rs
In `handle_delete`, add a case for `Focus::Resources`:
- Get the selected resource path from `resources_list.selected()` (filtering by search if active)
- Spawn a thread calling `resource_remove_request`
- Import `BrpRemoveResourcesParams` from `bevy_remote::builtin_methods` (already available)

### 3. Update keybinds
Already covered in Task 3 — `when_focus("x", "remove", [Focus::Resources])`
