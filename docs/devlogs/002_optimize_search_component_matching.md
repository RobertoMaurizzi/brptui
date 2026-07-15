# 002 — Optimize Search with Filtered Component Matching

Replace brute-force `option: All` entity query with a targeted `has` approach
plus dynamic component type filtering for search.

## Problem

The initial implementation of component-name search (#001) changed the entity
query from fetching 3 specific components to `option: All`, which retrieves
every reflectable component value for every entity on each polling cycle. For a
tilemap-based game with several thousand entities, this meant megabytes of
JSON every 100ms — unacceptable for both CPU and network.

## Solution

### Approach 1 (rejected): `filter.with` + dynamic query

Use `world.list_components` (no params) to get all registered component types,
filter them against the user's search query, and add matching types to
`filter.with` in the query. Only entities with matching components would be
returned.

**Rejected because:** an entity whose *name* (not component) matches the
search query would not appear in results, since `filter.with` excludes
entities that don't have the matched component types.

### Approach 2 (rejected): Two parallel queries

Run two queries when searching — one unfiltered (for name/ID matching) and one
with `filter.with` (for component matching), then union the results.

**Rejected because:** adds latency and complexity for marginal benefit.

### Approach 3 (adopted): `has` + cached component type list

1. Cache all registered component type paths via a one-time
   `world.list_components` (no params) call
2. Use an `Arc<Mutex<Option<String>>>` shared between the main thread (which
   writes the search query on each keystroke) and the entity query thread
   (which reads it each cycle)
3. On each cycle, filter the cached type paths against the current search
   query to get matching types (typically 1–10)
4. Populate the query's `has` field with only those matching types — the
   response returns lightweight boolean presence, not full values
5. Extract `EntityMeta.component_names` from the `has` map (components
   present on the entity matching the search)
6. Keep `option` as the 3 hierarchy components (Name, ChildOf, Children) —
   the same lightweight payload as before search was added

### Result

- **No search active**: query is identical to pre-#001 — 3 components, no
  overhead
- **Search active with query "Tra"**: query adds `has: ["bevy_transform::...Transform", ...]`
  (1-5 matching component types), each entity's response carries a few
  boolean flags — tiny payload
- Entity name and ID matching still work as before (all entities returned)
- Component type cache is fetched once, per-connection

## Key design decisions

- `Arc<Mutex<Option<String>>>` over a second `mpsc` channel: simpler to
  integrate with the existing search handler functions; just read the latest
  value each cycle without worrying about buffering.
- `push_search_filter(model)` helper: called from every search handler
  (char, backspace, escape, toggle) to keep the mutex in sync.

## Related

- Devlog: [[001_add_resources_panel]]
- Source: `src/brp.rs:257` (`handle_entity_querying`), `src/main.rs:880`
  (`push_search_filter`)
