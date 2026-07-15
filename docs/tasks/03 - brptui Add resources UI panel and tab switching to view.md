---
status: done
priority: high
scheduled: 2026-07-15
projects:
  - brptui
dateCreated: 2026-07-15T12:34:33.548+08:00
dateModified: 2026-07-15T13:57:33.676+08:00
tags:
  - task
completedDate: 2026-07-15
---

## Design

Add a tab-based top-level switcher between "Entities" and "Resources" views. The current layout becomes the "Entities" tab content; the new layout is the "Resources" tab.

### New Focus flow

```
Entities -> Resources
  |            |
Components    (inspector auto-switches based on selection)
  |
Inspector
```

When on Resources tab:
- Left/Right only move between Resources list and Inspector (no Components middle panel)
- The resources panel shows resource type paths (short name via `disqualified::ShortName`)
- Selecting a resource triggers `SpawnResourceThread` to poll its value
- The inspector panel shows the resource value (reuses existing `Inspector` widget)

### Layout changes

The current 3-panel horizontal split in `view()` becomes conditional. When `focus` is `Resources`:
- Use a 2-panel split: Resource list (Fill 1) | Inspector (Fill 2)
- Show resource type paths using `PaginatedList`

When `focus` is `Entities`/`Components`/`Inspector`/`Search`:
- Use the existing 3-panel split (unchanged)

### Tab indicator

Add a simple tab bar in the header area (layout[0] or above search bar) showing:
- `[Entities]` or `Entities` depending on active tab
- `[Resources]` or `Resources` depending on active tab

Or alternatively, use the existing search bar area (layout[2]) for tab switching when not searching.

### New `handle_toggle_tab` function

When Tab key is pressed, cycle `focus` between the tab groups:
- If currently `Entities | Components | Inspector | Search` → switch to `Resources`
- If currently `Resources` → switch to `Entities`

When switching to Resources, if a resource is selected, spawn the resource value thread.

### Search integration

The search/filter bar already exists. When on Resources tab, searching filters resources by their type path (short name) matching the query.

### Keybind updates

Add: `when_connected("Tab", "switch tab")` — cycles between Entities and Resources views
Add: `when_focus("x", "remove", [Focus::Resources])` — remove selected resource
