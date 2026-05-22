<div align="center">

# brptui

A [Bevy Remote Protocol](https://bevyengine.org/news/bevy-0-15/#bevy-remote-protocol-brp) client for the terminal.

</div>

## Features

- **Entity browser** — View all entities in your Bevy world with their `Name` component
- **Hierarchy tree** — Expandable parent/child structure; press <kbd>Enter</kbd> to expand/collapse nodes
- **Component inspector** — Select an entity to see all its components, then drill into values in the inspector panel
- **Hierarchical search** — Search across ALL entities (even collapsed ones); results show the full parent path so you know exactly where each entity lives in the hierarchy
- **Live updates** — Entity list refreshes automatically as your game runs
- **Entity management** — Despawn entities and remove components directly from the TUI

## Layout

```
┌─────────────────────────────────────────────────────────┐
│  brptui                                                 │  Header
├──────────────┬──────────────┬───────────────────────────┤
│  Entities    │  Components  │  Inspector                │  Body
│  (tree)      │  (list)      │  (selected value)         │
│              │              │                           │
├──────────────┴──────────────┴───────────────────────────┤
│  Filter: "Player" (3 results)                           │  Search bar
├─────────────────────────────────────────────────────────┤
│  Enter: expand/collapse  s: search  x: despawn  ...     │  Keybinds
└─────────────────────────────────────────────────────────┘
```

## Controls

### Navigation

| Key          | Action                                                        |
| ------------ | ------------------------------------------------------------- |
| `←` `→`      | Move focus between panels (Entities → Components → Inspector) |
| `↑` `↓`      | Move selection within the focused panel                       |
| `[` `]`      | Page up / Page down in entity or component lists              |
| `Home` `End` | Jump to first / last item                                     |

### Hierarchy

| Key     | Action                                            |
| ------- | ------------------------------------------------- |
| `Enter` | Expand or collapse the selected entity's children |

### Search

| Key         | Action                                                                                |
| ----------- | ------------------------------------------------------------------------------------- |
| `s`         | Open search input                                                                     |
| (type)      | Filter entities by name or ID — searches the entire hierarchy, not just visible nodes |
| `Enter`     | Confirm search — auto-expands the parent chain of the selected result                 |
| `Esc`       | Cancel search and clear filter                                                        |
| `Backspace` | Delete last character                                                                 |

### Entity Management

| Key | Action                    | Context          |
| --- | ------------------------- | ---------------- |
| `x` | Despawn selected entity   | Entities panel   |
| `x` | Remove selected component | Components panel |

### Inspector

| Key | Action                      | Context              |
| --- | --------------------------- | -------------------- |
| `t` | Toggle boolean value        | Boolean fields       |
| `e` | Edit number or string value | Number/String fields |

### General

| Key      | Action           |
| -------- | ---------------- |
| `q`      | Quit             |
| `Ctrl+C` | Quit (emergency) |

## Installation

- **Source:** `cargo install --git https://github.com/LiamGallagher737/brptui`

## Usage

### Enable BRP in your Bevy app

There are 2 options here: the first is to use Bevy's default plugins for BRP.

#### Option 1

Add `bevy_remote` feature to Bevy in your project Cargo.toml file:

```toml
[dependencies]
bevy = { version = "0.18", features = ["bevy_remote"] }
```

Then add `RemotePlugin` and `RemoteHttpPlugin` to your app:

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

#### Option 2

For additional BRP capabilities like clean shutdown, screenshots, input simulation, and diagnostics, add the optional `bevy_brp_extras` crate:

```toml
[dependencies]
bevy_brp_extras = { version = "0.19.0", optional = true }
```

Then conditionally register the plugin in your app:

```rust
#[cfg(feature = "dev_native")]
use bevy_brp_extras::BrpExtrasPlugin;

// ...

#[cfg(feature = "dev_native")]
app.add_plugins(BrpExtrasPlugin);
```

This is typically gated behind a dev feature so it's only included in development builds.

> **Note:** `bevy_brp_extras` is also the backend for the [Bevy BRP MCP](https://github.com/anomalyco/opencode) tools, enabling AI assistants to interact with your running game — examining entities and their components, taking screenshots, simulating input, and more.

### 3. Run brptui

Start your Bevy app, then run:

```
brptui
```

It connects to `127.0.0.1:15702` by default. The entity list will populate automatically and refresh as your game runs.

### 4. Navigate and inspect

- Use arrow keys to move between the three panels
- Press `Enter` on entities to expand/collapse their children
- Press `s` to search — type any text to filter entities by name or ID across the full hierarchy
- Press `Enter` on a search result to auto-expand its parent chain and see where it lives
- Select a component to inspect its full value structure in the right panel
