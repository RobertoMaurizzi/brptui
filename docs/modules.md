# Module Reference

Detailed documentation for each source module in `brptui`.

## `main.rs` - Application Core

### Entry Point

`fn main()` initializes the application:
1. Sets up ratatui terminal backend
2. Builds the keybind configuration
3. Creates an MPSC channel for inter-thread messaging
4. Spawns the event handler thread and entity query thread
5. Enters the main event loop: receive message → preprocess → update → render → repeat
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

### Update Pipeline

Messages flow through two stages:

1. **`preprocess_message()`** — Reinterprets messages based on current state. When search is active, arrow up/down still navigate the entity list, but arrow left/right are ignored.
2. **`update()`** — Dispatches to focused handler functions (`handle_move_up`, `handle_search_char`, etc.)

This separation keeps the state machine maintainable as features grow.

### View Function

`fn view(model, frame)` renders the four-section layout using ratatui:
- Header: "brptui" label with green background
- Body: Three columns (Entities | Components | Inspector) with ratio 1:1:2
- Search bar: Shows active search input or filter summary with result count
- Footer: Active keybinds displayed via `KeybindDisplay` widget

When a search query is active, the entity panel switches from the hierarchy tree to a flat list of search results, each showing the full parent path (e.g., `World > Ldtk Level > Player`).

### `ThreadQuitToken`

A thread-safe cancellation token using `Arc<AtomicBool>`:
- `new()`: Creates a token with `false`
- `quit()`: Sets the flag to `true`
- `should_quit()`: Returns the current flag value

Used to gracefully shut down component polling threads when the user selects a different entity.

---

## `brp.rs` - BRP Protocol

### Constants

| Constant | Value | Purpose |
|----------|-------|---------|
| `DEFAULT_SOCKET` | `127.0.0.1:15702` | Default BRP server address |
| `QUERY_COOLDOWN` | `100ms` | Minimum interval between polling requests |

### `EntityMeta`

Struct holding entity identification and hierarchy data:
- `id: Entity` - The Bevy entity ID
- `name: Option<String>` - Optional name from the `Name` component
- `parent: Option<Entity>` - Parent entity from `ChildOf`
- `children: Vec<Entity>` - Child entities from `Children`

Provides:
- `title(depth)` — Renders with tree indentation and `└─` prefix
- `title_with_path(path, is_match)` — Renders search results with parent chain, matched entity highlighted in green

### Hierarchy Functions

| Function | Purpose |
|----------|---------|
| `flatten_hierarchy(entities, expanded)` | Converts the entity tree into a flat list with depth, respecting expansion state |
| `search_entities(entities, query)` | Searches ALL entities (even collapsed), returns results with parent paths and ancestor lists |
| `build_entity_path(entity, map)` | Walks up the parent chain to build a path like `["World", "Level", "Player"]` |
| `build_ancestor_list(entity, map)` | Collects ancestor entity IDs for auto-expansion on search confirm |

### Public Functions

| Function | Purpose |
|----------|---------|
| `handle_entity_querying(tx, socket)` | Background thread: polls `world.query` every ~100ms for Name, ChildOf, Children |
| `handle_components_querying(tx, socket, entity, quit)` | Background thread: polls `world.get_components` for a specific entity |
| `get_request(socket, params)` | Sends `world.get_components` request |
| `query_request(socket, params)` | Sends `world.query` request |
| `destroy_request(socket, params)` | Sends `world.despawn_entity` request |
| `remove_request(socket, params)` | Sends `world.remove_components` request |
| `list_request(socket, params)` | Sends `world.list_components` request |

### Private Functions

`fn request<Params, Response>(socket, method, params)` — Generic JSON-RPC request handler:
1. Constructs `BrpRequest` with method name and serialized params
2. POSTs to `http://{socket}/` via `ureq`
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
| `←` | `MoveLeft` |
| `→` | `MoveRight` |
| `↑` | `MoveUp` |
| `↓` | `MoveDown` |
| `PageUp` | `PageUp` |
| `PageDown` | `PageDown` |
| `Home` | `Home` |
| `End` | `End` |
| `x` / `Delete` | `Delete` |
| `s` | `ToggleSearch` |
| `Enter` | `SearchConfirm` |
| `Esc` | `SearchEscape` |
| `Backspace` | `SearchBackspace` |
| Any char | `SearchChar(c)` |
| `q` / `Ctrl+C` | `Quit` |

Only arrow keys are used for navigation (no `hjkl`). Character keys are always sent as `SearchChar`, which the state machine interprets contextually.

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
- `selected: usize` — Currently selected item index
- `cursor_move: Option<CursorMove>` — Pending movement (applied during render)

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
- `selected: usize` — Index into the selectable items
- `paths: Vec<String>` — JSON paths for each selectable item
- `value_types: Vec<ValueType>` — Types of each selectable item
- `scroll: usize` — Scroll offset for keeping selection visible

`selected_path()` and `selected_value_type()` return `Option` to handle empty selections safely.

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
| `Searching` | Only when search input is active |

### `KeybindSet`

Collection of keybinds with builder methods:
- `always(keys, desc)` — Always visible
- `when_connected(keys, desc)` — Only when connected
- `when_focus(keys, desc, [focuses])` — Only in specific panels
- `when_inspector_value(keys, desc, [types])` — Only for specific JSON types
- `when_searching(keys, desc)` — Only when search is active

`active_keybinds(state)` filters keybinds based on the current application state.

### `KeybindDisplay`

A ratatui `Widget` that renders active keybinds in the footer:
```
Enter: expand/collapse  s: search  x: despawn  ←↓↑→: move  q: quit
```
Keys are bold, descriptions are dim, separated by two-space gaps.
