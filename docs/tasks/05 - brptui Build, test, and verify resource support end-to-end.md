---
status: done
priority: high
scheduled: 2026-07-15
projects:
  - brptui
dateCreated: 2026-07-15T12:34:43.002+08:00
dateModified: 2026-07-15T13:57:34.633+08:00
tags:
  - task
completedDate: 2026-07-15
---

## Design

After implementing tasks 1-4, verify the full feature works.

### Build
- Run `cargo check` to verify compilation
- Run `cargo build` for a full build
- Fix any compilation errors or warnings

### Test against a running Bevy app
- Launch a Bevy app with `RemotePlugin` + `RemoteHttpPlugin`
- Run `cargo run` in brptui
- Verify connection establishes (entities show up)
- Press Tab to switch to Resources tab
- Verify resource list populates and updates
- Select a resource — verify its value appears in the inspector
- Press `x` to remove a resource — verify it disappears from the list
- Verify search/filter works on both Entities and Resources tabs
- Verify switching back to Entities tab works and navigation still functions
- Verify Delete on entities/components still works
- Verify quit still works cleanly
