# Module Reference

Detailed documentation for each source module in `brptui`.

## `main.rs` - Application Core

### Entry Point

`fn main()` initializes the application:
1. Sets up ratatui terminal backend
2. Builds the keybind configuration
3. Creates an MPSC channel for inter-thread messaging
4. Spawns the event handler thread and entity query thread
5. Enters the main event loop: receive message → update state → render → repeat
6. Restores terminal on exit

### State Management

The `Model` struct holds all application state:

```rust
struct Model {
    state: State,                        // Current state (Disconnected/Connected/Done)
    socket: SocketAddr,                  // BRP server address (127.0.0.1:15702)
    message_tx: mpsc::Sender<Message>,   // Channel sender for spawning threads
    keybinds: KeybindSet,                // Active keybind configuration
}
```

### Update Function

`fn update(model, msg)` is the core state transition function. It pattern-matches on `(message, state)` pairs to handle:

- **Panel navigation**: `MoveLeft`/`MoveRight` shift focus between Entities → Components → Inspector
- **List navigation**: `MoveUp`/`MoveDown`/`PageUp`/`PageDown`/`Home`/`End` operate on the currently focused list
- **Deletion**: `Delete` despawns entities (in Entities panel) or removes components (in Components panel) via background threads
- **Component thread management**: `SpawnComponnentsThread` kills the old component polling thread and spawns a new one for the newly selected entity
- **State updates**: `UpdateEntities` and `UpdateComponents` replace data from background threads
- **State transitions**: `CommunicationFailed` → Disconnected, `Quit` → Done

### View Function

`fn view(model, frame)` renders the three-panel layout using ratatui:
- Header: "brptui" label with green background
- Body: Three columns (Entities | Components | Inspector) with ratio 1:1:2
- Footer: Active keybinds displayed via `KeybindDisplay` widget

### `ThreadQuitToken`

A thread-safe cancellation token using `Arc<AtomicBool>`:
- `new()`: Creates a token with `false`
- `quit()`: Sets the flag to `true`
- `should_quit()`: Returns the current flag value

Used to gracefully shut down component polling threads when the user selects a different entity.

### `handle_movement!` Macro

A macro that reduces boilerplate for movement handling. It pattern-matches on the current focus and calls the appropriate method on the corresponding list state:

```rust
handle_movement!(state, {
    Focus::Entities => entities_list select_previous => Message::SpawnComponnentsThread,
    Focus::Components => components_list select_previous,
    Focus::Inspector => inspector select_previous,
});
```

The optional `=> Message::...` suffix triggers a follow-up message after the movement (used to respawn the component thread when entity selection changes).

---

## `brp.rs` - BRP Protocol

### Constants

| Constant | Value | Purpose |
|----------|-------|---------|
| `DEFAULT_SOCKET` | `127.0.0.1:15702` | Default BRP server address |
| `QUERY_COOLDOWN` | `100ms` | Minimum interval between polling requests |

### `EntityMeta`

Struct holding entity identification data:
- `id: Entity` - The Bevy entity ID
- `name: Option<String>` - Optional name from the `Name` component

Provides `title()` for rendering (bold name + dimmed ID) and `name()` which defaults to "Entity" if no name is set.

### Public Functions

| Function | Purpose |
|----------|---------|
| `handle_entity_querying(tx, socket)` | Background thread: polls `world.query` every ~100ms |
| `handle_components_querying(tx, socket, entity, quit)` | Background thread: polls `world.get_components` for a specific entity |
| `get_request(socket, params)` | Sends `world.get_components` request |
| `query_request(socket, params)` | Sends `world.query` request |
| `destroy_request(socket, params)` | Sends `world.despawn_entity` request |
| `remove_request(socket, params)` | Sends `world.remove_components` request |
| `list_request(socket, params)` | Sends `world.list_components` request |

### Private Functions

`fn request<Params, Response>(socket, method, params)` - Generic JSON-RPC request handler:
1. Constructs `BrpRequest` with method name and serialized params
2. POSTs to `http://{socket}` via `ureq`
3. Deserializes response into `BrpResponse`
4. Returns the result payload or an error

### `BrpResponse`

A local copy of `bevy_remote::BrpResponse` that can be deserialized. The original uses `&'static str` for method names which serde cannot deserialize.

---

## `events.rs` - Keyboard Input

### `handle_events(tx)`

Runs in a background thread. Blocks on `crossterm::event::read()` and maps key presses to `Message` variants:

| Key(s) | Message |
|--------|---------|
| `h` / `←` | `MoveLeft` |
| `l` / `→` | `MoveRight` |
| `k` / `↑` | `MoveUp` |
| `j` / `↓` | `MoveDown` |
| `[` / `PageUp` | `PageUp` |
| `]` / `PageDown` | `PageDown` |
| `Home` | `Home` |
| `End` | `End` |
| `x` / `Delete` | `Delete` |
| `q` / `Ctrl+C` | `Quit` |

Only processes `KeyEventKind::Press` events (ignores repeat and release).

---

## `paginated_list.rs` - Paginated List Widget

### `PaginatedList`

A custom ratatui `StatefulWidget` that renders a scrollable, paginated list of `Line` items.

Builder pattern:
```rust
PaginatedList::new(items, focused)
    .block(Block::default().borders(Borders::RIGHT))
```

### `PaginatedListState`

Tracks selection and pending cursor movements:
- `selected: usize` - Currently selected item index
- `cursor_move: Option<CursorMove>` - Pending movement (applied during render)

Movement methods set `cursor_move` which is applied in `render()`:

| Method | Behavior |
|--------|----------|
| `select_previous()` | Move up, wrap to last if at top |
| `select_next()` | Move down, wrap to first if at bottom |
| `select_previous_page()` | Move up by one page, wrap |
| `select_next_page()` | Move down by one page, wrap |
| `select_first()` | Jump to first item |
| `select_last()` | Jump to last item |

### Rendering

- Shows one page of items at a time (page size = area height - 2)
- Selected item is prefixed with `>` (colored if focused)
- Pagination dots rendered at the bottom when multiple pages exist
- Current page dot is bright, others are dim

---

## `inspector.rs` - JSON Inspector Widget

### `Inspector`

A custom `StatefulWidget` that renders a `serde_json::Value` as a navigable tree view.

### `InspectorState`

Tracks selection within the flattened JSON tree:
- `selected: usize` - Index into the selectable items
- `paths: Vec<String>` - JSON paths for each selectable item
- `value_types: Vec<ValueType>` - Types of each selectable item
- `scroll: usize` - Scroll offset for keeping selection visible

### `ValueType`

Enum representing JSON value types: `Null`, `Bool`, `Number`, `String`, `Array`, `Object`.

### Flattening

`flatten_value()` converts a nested `serde_json::Value` into a flat list of `InspectorLine` entries with:
- `name`: Field name (if applicable)
- `path`: JSON path (e.g., `.translation.x`)
- `indent_level`: Nesting depth for visual indentation
- `kind`: The line kind (ObjectStart, ObjectEnd, ArrayStart, ArrayEnd, or Item with primitive value)

Only primitive values and container start markers are selectable.

### Scroll Logic

Keeps the selected item visible with a 6-line top margin and corresponding bottom margin.

---

## `keybinds.rs` - Keybind System

### `Keybind`

Represents a single keybind with keys, description, and a condition for when it's active.

### `KeybindCondition`

| Variant | When Active |
|---------|-------------|
| `Always` | Always shown |
| `Connected` | Only when connected to a Bevy app |
| `Focus(Vec<Focus>)` | Only when a specific panel is focused |
| `InspectorValue(Vec<ValueType>)` | Only when inspector shows a specific value type |

### `KeybindSet`

Collection of keybinds with builder methods:
- `always(keys, desc)` - Always visible
- `when_connected(keys, desc)` - Only when connected
- `when_focus(keys, desc, [focuses])` - Only in specific panels
- `when_inspector_value(keys, desc, [types])` - Only for specific JSON types

`active_keybinds(state)` filters keybinds based on the current application state.

### `KeybindDisplay`

A ratatui `Widget` that renders active keybinds in the footer:
```
s search  x despawn  hjkl move  q quit
```
Keys are bold, descriptions are dim, separated by bullet points.
