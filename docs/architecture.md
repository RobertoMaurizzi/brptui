# brptui Architecture

`brptui` is a terminal-based client for the [Bevy Remote Protocol (BRP)](https://bevyengine.org/news/bevy-0-15/#bevy-remote-protocol-brp). It connects to a running Bevy game over HTTP/JSON-RPC and allows interactive inspection and manipulation of entities and their components.

**BRP Version**: `brptui` uses `bevy_remote` 0.18, which uses `world.*` method names (e.g., `world.query`). This is incompatible with Bevy apps using `bevy_remote` 0.15 or earlier (which use `bevy/*` method names).

## High-Level Architecture

The application follows the **Model-View-Update (Elm-like)** pattern with background threads for I/O:

```
┌─────────────────────────────────────────────────────────┐
│                     Main Thread                         │
│                                                         │
│  ┌──────────┐    ┌───────────┐    ┌──────────────────┐ │
│  │  events   │───▶│   Model   │───▶│  Terminal View   │ │
│  │  thread   │    │  (State)  │    │  (ratatui)       │ │
│  └──────────┘    └─────┬─────┘    └──────────────────┘ │
│                        │                                │
│              MPSC Channel (rx)                          │
└────────────────────────┼────────────────────────────────┘
                         │
         ┌───────────────┼───────────────┐
         │               │               │
  ┌──────▼──────┐ ┌──────▼──────┐ ┌──────▼──────┐
  │  Keyboard   │ │   Entity    │ │  Component  │
  │  Events     │ │   Query     │ │   Query     │
  │  Thread     │ │   Thread    │ │   Thread    │
  └─────────────┘ └──────┬──────┘ └──────┬──────┘
                         │               │
                    HTTP POST        HTTP POST
                    world.query      world.list_components
                                     world.get_components
                         │               │
                         ▼               ▼
              ┌──────────────────────────────────┐
              │   Bevy App (BRP Server)          │
              │   127.0.0.1:15702                │
              │   RemotePlugin + RemoteHttpPlugin│
              └──────────────────────────────────┘
```

## State Machine

The application has three states defined in the `State` enum:

| State | Description |
|-------|-------------|
| `Disconnected` | Default state. No BRP connection established. Shows "Disconnected" in the UI. |
| `Connected` | Successfully communicating with a Bevy app. Contains entity list, component data, focus state, paginated list states, and inspector state. |
| `Done` | Application is shutting down. Exits the main loop. |

### State Transitions

- **Disconnected → Connected**: Triggered by `Message::UpdateEntities` when the entity polling thread receives its first successful response from the Bevy app.
- **Connected → Disconnected**: Triggered by `Message::CommunicationFailed` when the entity polling thread detects a connection failure (only sent once per disconnection event, not repeatedly).
- **Any → Done**: Triggered by `Message::Quit` (press `q` or `Ctrl+C`).

## Message System

All inter-thread communication happens through a single MPSC channel (`mpsc::Sender<Message>`). The main thread blocks on `rx.recv()` and processes messages one at a time.

### Message Types

| Message | Source | Effect |
|---------|--------|--------|
| `MoveLeft/Right/Up/Down` | Keyboard thread | Navigate between panels or within lists |
| `PageUp/PageDown` | Keyboard thread | Page through lists |
| `Home/End` | Keyboard thread | Jump to first/last item |
| `Delete` | Keyboard thread | Despawn entity or remove component |
| `SpawnComponnentsThread` | Main thread (self-generated) | Spawn/restart component polling for selected entity |
| `UpdateEntities` | Entity query thread | Replace entity list; transitions to Connected if needed |
| `UpdateComponents` | Component query thread | Replace component data for selected entity |
| `CommunicationFailed` | Entity query thread | Transition to Disconnected state |
| `Quit` | Keyboard thread | Set state to Done, exit loop |

## UI Layout

The terminal is divided into three horizontal sections:

```
┌──────────────────────────────────────────────────────┐
│  brptui                                              │  ← Header (1 row)
├────────────┬───────────────────┬─────────────────────┤
│  Entities  │   Components      │     Inspector       │  ← Body (fill)
│  (1/4)     │   (1/4)           │     (2/4)           │
│            │                   │                     │
│ >Entity 0  │   Transform       │   {                 │
│  Entity 1  │ > Sprite          │     translation:    │
│  Entity 2  │   Name            │       x: 0.0        │
│  ...       │   ...             │       y: 0.0        │
│  • • •     │                   │   }                 │
├────────────┴───────────────────┴─────────────────────┤
│  s search  x despawn  hjkl move  q quit              │  ← Footer (1 row)
└──────────────────────────────────────────────────────┘
```

### Panels

1. **Entities** (left): Lists all entities with their optional `Name` component and entity ID. Sorted by entity ID.
2. **Components** (center): Lists all reflectable components on the selected entity. Type names are shortened using the `disqualified` crate.
3. **Inspector** (right): Displays the JSON value of the selected component as a navigable tree.

### Focus System

Navigation between panels uses the `Focus` enum: `Entities` → `Components` → `Inspector`. Movement keys (`h`/`l` or `←`/`→`) shift focus left/right. Each panel has its own selection state.

## Threading Model

### Main Thread
- Runs the event loop
- Processes messages from the MPSC channel
- Renders the UI via ratatui
- Mutates application state

### Event Handler Thread (`events.rs`)
- Blocks on `crossterm::event::read()`
- Maps key presses to `Message` variants
- Sends messages through the MPSC channel

### Entity Query Thread (`brp::handle_entity_querying`)
- Polls the Bevy app every ~100ms with `world.query`
- Requests optional `Name` component from all entities
- On success: sends `UpdateEntities` with sorted entity list
- On failure: sends `CommunicationFailed` once (tracked via `was_connected` flag)
- Automatically reconnects when the Bevy app becomes available again

### Component Query Thread (`brp::handle_components_querying`)
- Spawned when an entity is selected
- First performs `world.list_components` to discover all components on the entity
- Then polls every ~100ms with `world.get_components` (lenient mode) to fetch component values
- Uses `ThreadQuitToken` (AtomicBool) for graceful shutdown when selection changes
- Silently exits if the entity is deleted (does not send `CommunicationFailed`)

## Key Files

| File | Purpose |
|------|---------|
| `src/main.rs` | Entry point, state machine, UI rendering, update loop |
| `src/brp.rs` | BRP protocol communication (HTTP/JSON-RPC) |
| `src/events.rs` | Crossterm keyboard event handling |
| `src/inspector.rs` | Custom widget for inspecting JSON values |
| `src/keybinds.rs` | Keybind definitions and conditional footer display |
| `src/paginated_list.rs` | Custom stateful widget for paginated, scrollable lists |
