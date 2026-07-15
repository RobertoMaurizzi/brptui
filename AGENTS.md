# brptui — AGENTS.md

## Project Overview

`brptui` is a terminal-based client for the [Bevy Remote Protocol (BRP)](https://bevyengine.org/learn/recipes/remote/). It connects to a running Bevy game over HTTP/JSON-RPC and provides an interactive TUI for inspecting and manipulating entities, components, and hierarchy.

**Primary goals:**

- Keep up to date with recent Bevy versions
- Support new BRP protocol features as they are added
- Provide a useful debugging/inspection tool for Bevy developers

## Architecture

### Model-View-Update with Background Threads

```
┌──────────┐    ┌───────────┐    ┌──────────────────┐
│  events  │───▶│   Model   │───▶│  Terminal View   │
│  thread  │    │  (State)  │    │  (ratatui)       │
└──────────┘    └─────┬─────┘    └──────────────────┘
              MPSC Channel (rx)
         ┌─────────────┼─────────────┐
         │             │             │
  ┌──────▼──────┐ ┌───▼──────┐ ┌───▼──────┐
  │  Keyboard   │ │  Entity  │ │ Component│
  │  Events     │ │  Query   │ │  Query   │
  └─────────────┘ └──────────┘ └──────────┘
```

- **Main thread**: Event loop with `recv_timeout(100ms)`, processes messages through `preprocess_message()` → `update()`, renders via ratatui
- **Event thread**: Blocks on `crossterm::event::read()`, maps keys to `Message` variants
- **Entity query thread**: Polls `world.query` every ~100ms for all entities (Name, ChildOf, Children)
- **Component query thread**: Spawned per selected entity, polls `world.list_components` + `world.get_components`

### Key Files

| File                    | Purpose                                                    |
| ----------------------- | ---------------------------------------------------------- |
| `src/main.rs`           | Entry point, state machine, UI rendering, message dispatch |
| `src/brp.rs`            | BRP HTTP communication, hierarchy flattening, search       |
| `src/events.rs`         | Crossterm keyboard → Message mapping                       |
| `src/inspector.rs`      | JSON value tree widget                                     |
| `src/keybinds.rs`       | Conditional keybind definitions                            |
| `src/paginated_list.rs` | Scrollable list widget                                     |

## BRP Protocol

### Current Version: `bevy_remote` 0.19

All method names use the `world.*` prefix. This changed from `bevy/*` in 0.15 → 0.18.

| Method                    | Purpose                               |
| ------------------------- | ------------------------------------- |
| `world.query`             | Query entities with component filters |
| `world.list_components`   | List components on an entity          |
| `world.get_components`    | Get component values for an entity    |
| `world.despawn_entity`    | Remove an entity                      |
| `world.remove_components` | Remove components from an entity      |

### Connection

- Default: `127.0.0.1:15702`
- Protocol: HTTP POST, JSON-RPC 2.0
- Client: `ureq` (sync, no TLS)

### Bevy App Requirements

The target Bevy app must have:

```rust
app.add_plugins(RemotePlugin::default())
   .add_plugins(RemoteHttpPlugin::default());
```

Optionally, `bevy_brp_extras` (`BrpExtrasPlugin`) for enhanced features (clean shutdown, screenshots, input simulation, diagnostics).

## State Machine

Three states: `Disconnected { error }`, `Connected { ... }`, `Done`.

Messages pass through `preprocess_message()` before `update()`, which reinterprets them based on current state (e.g., arrow keys navigate when not searching, but left/right are ignored during search input).

## Development Conventions

### Code Style

- Short, focused functions
- Prefer `Option` over panics on potentially empty collections
- Exhaustive pattern matching (no `_` arms where variants are known)

### Adding BRP Methods

1. Check `bevy_remote` source for new `Brp*Params` / `Brp*Response` types
2. Add request function in `brp.rs` using the `BRP_*_METHOD` constant
3. Add corresponding `Message` variant and handler in `main.rs`
4. Wire up a keybind if user-triggered

### Upgrading Bevy Version

When `bevy_remote` changes version:

1. Update `Cargo.toml` version
2. Check for method name changes (`bevy/*` → `world.*` happened at 0.18)
3. Check for param/response type renames
4. Check for new component paths (e.g., `bevy_core::name::Name` → `bevy_ecs::name::Name`)
5. Run `cargo check` and fix compilation errors
6. Test against a running Bevy app

### Testing

- Build: `cargo check` / `cargo build`
- Run: `cargo run` (requires a Bevy app with BRP on port 15702)
- The TUI cannot be tested in a headless environment — requires a real terminal

## Known Limitations

- No resource editing (blocked by BRP capabilities)
- No component value editing beyond bool toggle (blocked by BRP mutation support)
- Entity query requests ALL entities every 100ms — could be optimized with filters

## Project Development Tracking (Tasks & Devlogs)

You will manage project execution using a strict "Task-to-Devlog" tracking system. Tasks are managed via the
`TaskNotes` MCP tool (which task files stored in `./docs/tasks/`) using a symlink and detailed task implementation
history is recorded in Devlogs (`./docs/devlogs/`).

Every single task must have a dedicated Task card, with a descriptiona containing a comprehensive Technical Design
section within that card, and (when it is available) a cross-link to the relevant Devlog or Devlogs.

### Task Creation Triggers

When the user says any of the following, you MUST create TaskNotes card(s) before writing code:

- "let's start a new task" / "start a task" / "create a task"
- "let's work on..." / "let's tackle..." / "let's fix..."
- "next task" / "continue with the next task"
- "I need you to..." (when describing a feature, refactor, or bug fix)
- Any explicit request to track work via TaskNotes

**What to do:**

1. Parse the user's request into one or more task cards
2. Name the cards with a progressive number so they can be tracked in TaskNotes views
3. Use the current project directory as the `project` field
4. Create a Technical Design section in each card before coding
5. Link cards to devlogs when closing
6. Manage the lifecycle: open → in-progress → done → archive

### 1. Task Creation & Design (via TaskNotes MCP)

When a new feature, refactor, or bug fix is assigned:

1. **Initialize the Task:** Use the TaskNotes MCP to create a new task card with its `project` set to the name of the
   current project you are working on.
   - **Naming Convention:** `nnn_short_description.md` (e.g., `001_refactor_player_movement.md`).
     Increment `nnn` based on the highest existing number.
2. **Structure the Task Card:** The document must contain:
   - **Summary:** A clear description of the user request and success criteria.
   - **Technical Design:** Before writing code, outline the architecture, modified files, data structures, and
     edge cases considered.
   - **Implementation Checklist:** A granular Markdown checklist (`- [ ]`) breaking down the implementation steps.
   - **Traceability Links:** A section at the top will link to the task's corresponding Devlog file once it is
     created at the moment the task is moved to "Done". Teh link should use relative paths so Obsidian resolves
     them correctly.
3. **Create subtasks** when warranted, TaskNotes supports them.

### 2. Task Execution & Live Tracking

As you work on the task:

- **Progress Updates:** Update the task card frequently.
- **Scope Changes:** If the user requests modifications during development, update the Technical Design and
  Checklist sections of the task card immediately before proceeding.
- If the task becomes too big, add new subtasks to it, moving the relevant information to the new task cards.

### 3. Devlog Management

Devlogs serve as our engineering memory. For every task, maintain a companion file in `./docs/devlogs/`
named `nnn-short-description.md` (matching the task number).

Inside the Devlog, document:

- **Work Completed:** High-level summary of what was built or changed.
- **Problems Encountered:** Technical hurdles, unexpected bugs, or API limitations.
- **Solutions Tried & Adopted:** What failed, what worked, and _why_ the final solution was chosen.
- **Traceability Links:** A link back to the task: `Task: [[../tasks/nnn_short_description.md]]`.

_(Note: If a task is massive, you may split it into multiple sequential devlogs like `001a-...`, `001b-...`, linking all
of them back to the primary task card)._

### 4. Task Closure & Git Commit

When all sub-tasks in a task card are marked complete:

1. Ensure the Devlog is fully populated with the final outcomes and solutions and the Task card contains links to
   the relevant devlogs and vice-versa. The Task card link format needs to be a full Markdown link to the full path of
   tge devlog file or files, since they're outside the Vault, for example:
   **See devlog** [007-gated-level-loading](file:///home/robm/Devel/personal/Bevy/bevy_new_ldtk/docs/devlogs/007-gated-level-loading.md)
2. Ask the user to confirm that the task is officially completed.
3. Update the CHANGELOG.md file adding an entry at the top of the file. This entry should have on the first line
   the date, a dash, then a one-line summary of the most important changed performed. Then a short paragraph will
   follow containing a concise but more detailed description, including links to other documents or devlogs if
   needed. Create the CHANGELOG.md file if necessary.
4. **Archive the Task:** Once confirmed, use the TaskNotes MCP/File tools to move the task's card to Done.
5. **Generate Commit Message:** Provide the user with a clean Git commit message summarizing the changes, explicitly
   referencing the closed task and the created devlog files. Don't use `#` headers in the message, they are comments.

<!-- gitnexus:start -->

# GitNexus — Code Intelligence

This project is indexed by GitNexus as **brptui** (346 symbols, 651 relationships, 30 execution flows). Use the GitNexus MCP tools to understand code, assess impact, and navigate safely.

> Index stale? Run `node .gitnexus/run.cjs analyze` from the project root — it auto-selects an available runner. No `.gitnexus/run.cjs` yet? `npx gitnexus analyze` (npm 11 crash → `npm i -g gitnexus`; #1939).

## Always Do

- **MUST run impact analysis before editing any symbol.** Before modifying a function, class, or method, run `impact({target: "symbolName", direction: "upstream"})` and report the blast radius (direct callers, affected processes, risk level) to the user.
- **MUST run `detect_changes()` before committing** to verify your changes only affect expected symbols and execution flows. For regression review, compare against the default branch: `detect_changes({scope: "compare", base_ref: "main"})`.
- **MUST warn the user** if impact analysis returns HIGH or CRITICAL risk before proceeding with edits.
- When exploring unfamiliar code, use `query({search_query: "concept"})` to find execution flows instead of grepping. It returns process-grouped results ranked by relevance.
- When you need full context on a specific symbol — callers, callees, which execution flows it participates in — use `context({name: "symbolName"})`.
- For security review, `explain({target: "fileOrSymbol"})` lists taint findings (source→sink flows; needs `analyze --pdg`).

## Never Do

- NEVER edit a function, class, or method without first running `impact` on it.
- NEVER ignore HIGH or CRITICAL risk warnings from impact analysis.
- NEVER rename symbols with find-and-replace — use `rename` which understands the call graph.
- NEVER commit changes without running `detect_changes()` to check affected scope.

## Resources

| Resource                                | Use for                                  |
| --------------------------------------- | ---------------------------------------- |
| `gitnexus://repo/brptui/context`        | Codebase overview, check index freshness |
| `gitnexus://repo/brptui/clusters`       | All functional areas                     |
| `gitnexus://repo/brptui/processes`      | All execution flows                      |
| `gitnexus://repo/brptui/process/{name}` | Step-by-step execution trace             |

## CLI

| Task                                         | Read this skill file                                        |
| -------------------------------------------- | ----------------------------------------------------------- |
| Understand architecture / "How does X work?" | `.claude/skills/gitnexus/gitnexus-exploring/SKILL.md`       |
| Blast radius / "What breaks if I change X?"  | `.claude/skills/gitnexus/gitnexus-impact-analysis/SKILL.md` |
| Trace bugs / "Why is X failing?"             | `.claude/skills/gitnexus/gitnexus-debugging/SKILL.md`       |
| Rename / extract / split / refactor          | `.claude/skills/gitnexus/gitnexus-refactoring/SKILL.md`     |
| Tools, resources, schema reference           | `.claude/skills/gitnexus/gitnexus-guide/SKILL.md`           |
| Index, status, clean, wiki CLI commands      | `.claude/skills/gitnexus/gitnexus-cli/SKILL.md`             |

<!-- gitnexus:end -->
