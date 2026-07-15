---
status: done
priority: high
scheduled: 2026-07-15
projects:
  - brptui
dateCreated: 2026-07-15T12:34:11.238+08:00
dateModified: 2026-07-15T13:57:32.717+08:00
tags:
  - task
completedDate: 2026-07-15
---

## Design

Add two new request functions and one background thread function to `src/brp.rs`, mirroring the existing entity patterns.

### 1. `resource_list_request`
- Takes `&SocketAddr`, no params needed
- Uses `BRP_LIST_RESOURCES_METHOD` (`"world.list_resources"`)  
- Returns `BrpListResourcesResponse` which is `Vec<String>` (resource type paths)
- Signature: `pub fn resource_list_request(socket: &SocketAddr) -> anyhow::Result<BrpListResourcesResponse>`

### 2. `resource_get_request`
- Takes `&SocketAddr` + `BrpGetResourcesParams { resource: String }`
- Uses `BRP_GET_RESOURCE_METHOD` (`"world.get_resources"`)
- Returns `BrpGetResourcesResponse { value: Value }`
- Signature: `pub fn resource_get_request(socket: &SocketAddr, params: BrpGetResourcesParams) -> anyhow::Result<BrpGetResourcesResponse>`

### 3. `handle_resource_querying` background thread
- Receives `mpsc::Sender<Message>` + `&SocketAddr`
- Loops on `QUERY_COOLDOWN`, calling `resource_list_request`
- Sends `Message::UpdateResources(Vec<String>)` to main thread
- On failure, sends `Message::CommunicationFailed`
- Tracks `was_connected` like the entity query thread does

### 4. `handle_resource_value_querying` background thread  
- Receives `mpsc::Sender<Message>`, `&SocketAddr`, `resource: String`, `ThreadQuitToken`
- Loops on `QUERY_COOLDOWN`, calling `resource_get_request`
- Sends `Message::UpdateResourceValue(Value)` to main thread
- On failure, returns (resource may have been removed)
- Checks `quit.should_quit()` each iteration

### Imports needed
Import `BrpGetResourcesParams`, `BrpGetResourcesResponse`, `BrpListResourcesResponse` plus the two method constants from `bevy_remote::builtin_methods`.
