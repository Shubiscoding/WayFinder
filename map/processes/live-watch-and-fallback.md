---
type: process
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
description: Real-time notify-debouncer-mini watcher and periodic Condvar fallback loop
consumes: ["../objects/runtime/shared-state.md", "../objects/index-engine/filters.md", "../objects/index-engine/paths.md"]
produces: ["../objects/index-engine/database.md"]
---

# live-watch-and-fallback

Keeps `index.db` fresh after startup using a debounced filesystem watcher and a periodic folder-mtime fallback loop.

## Input → Movement → Output

Filesystem events from `roots` and Start Menu `Programs` folders arrive through `notify-debouncer-mini` (500 ms debounce), while a `Condvar` loop wakes every `fallback_interval_secs` (default 900 s, min 10 s). The watcher classifies paths cheaply in memory, drops app-self/excluded events, and writes surviving file changes in a lazy `BatchTx` before syncing `apps` if needed; the fallback loop re-scans only folders whose `modified_at` changed. Updated rows land in `index.db` using each worker's own connection.

## Why this shape

Dropping WayFinder's own app-data/local/log folders and excluded/dot ancestors **before** touching disk or SQLite avoids WebView2/WAL feedback loops. Dropping `BatchTx` before calling `apps::sync_apps` prevents self-deadlock on SQLite writes, and `Condvar::wait_timeout` lets `stop_monitors` shut the fallback thread down immediately.

## Steps

1. `start_monitors` spawns `watcher::start_watcher` (when `policy.watcher_enabled`) and `reconcile::start_fallback_loop` (`src-tauri/src/main.rs:745`, `src-tauri/src/search_engine/watcher.rs:124`, `src-tauri/src/search_engine/reconcile.rs:349`).
2. `run_watcher` opens its own DB connection, registers `roots` and non-overlapping `start_menu_dirs` with `new_debouncer(500 ms)` (`src-tauri/src/search_engine/watcher.rs:143`, `164`).
3. `process_event_paths` classifies every event via `classify_event` (ignore dirs → app dirs → outside/root → excluded ancestor) and opens `BatchTx` only when DB work exists (`src-tauri/src/search_engine/watcher.rs:30`, `62`).
4. `handle_path_change` stats via `symlink_metadata`, deletes missing/newly-filtered entries, calls `crawler::index_tree` for brand-new dirs, or upserts known items (`src-tauri/src/search_engine/watcher.rs:237`).
5. After `BatchTx` drops, `apps::sync_apps` runs if any Start Menu event occurred (`src-tauri/src/search_engine/watcher.rs:208`).
6. In parallel, `start_fallback_loop` skips while `ReindexingGuard` is true, then runs `run_cheap_fallback` → `sync_folder` for folders whose mtime changed (`src-tauri/src/search_engine/reconcile.rs:396`, `474`).

## If you change this

- **Hits:** [Database](../objects/index-engine/database.md), [Filters](../objects/index-engine/filters.md), [Shared State](../objects/runtime/shared-state.md) (`WatcherState`, `FallbackState`).
- **Does not hit:** [Launcher Window](../objects/ui/launcher-window.md) (no event is emitted on incremental updates; next search sees fresh rows).

## Known bug

- Both `handle_path_change` (`watcher.rs:252`) and `run_cheap_fallback`/`sync_folder` (`reconcile.rs:436`, `502`) always call `symlink_metadata` even when `filters.follow_symlinks` is `true`, misclassifying symlinked directories indexed by `crawler`.

## Surfaces

| Surface | Role |
|---|---|
| OS filesystem (`notify`) | Emits recursive change events |
| `WatcherHandle` / `FallbackHandle` | Stopped and restarted by `reindex_crawler` / `rebuild_index` |

## See

- Objects: [Filters](../objects/index-engine/filters.md), [Database](../objects/index-engine/database.md), [Paths](../objects/index-engine/paths.md)
- Source: [watcher.rs](../../src-tauri/src/search_engine/watcher.rs), [reconcile.rs](../../src-tauri/src/search_engine/reconcile.rs)
