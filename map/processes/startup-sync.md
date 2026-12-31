---
type: process
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
description: Boot setup, optional autostart wait, crawl/reconcile, apps sync, monitors, sync-complete
consumes: ["../objects/runtime/config.md", "../objects/index-engine/filters.md", "../objects/index-engine/paths.md"]
produces: ["../objects/index-engine/database.md", "../objects/runtime/shared-state.md"]
---

# startup-sync

Brings the SQLite index and Start Menu app list up to date sequentially on launch before unlocking the launcher and starting live monitors.

## Input → Movement → Output

Startup reads `config.json`, opens `index.db`, and checks whether `files` is empty (`needs_crawl`). One background thread holds `ReindexingGuard`, optionally waits 30 s (`--autostart`), runs `run_crawl` or `run_startup_reconcile`, syncs Start Menu shortcuts, runs one fallback check, and starts the watcher and fallback loop. Finally it sets `SyncPhase::Ready` and emits `sync-complete` so the launcher hides its loading screen.

## Why this shape

Running initial crawl/reconcile strictly before starting the watcher prevents concurrent SQLite write contention (`database is locked`). Gating the launcher UI prevents searching against a half-built index while still emitting throttled progress updates.

## Steps

1. `setup()` loads `config.json`, registers hotkey/tray/autostart, opens `index.db`, runs `database::create_table`, and checks `needs_crawl` (`src-tauri/src/main.rs:1296`).
2. `setup()` sets `SyncState` (`Waiting` / `Crawling` / `Reconciling`), holds `ReindexingGuard`, and spawns the startup thread (`src-tauri/src/main.rs:1444`, `1473`, `1475`).
3. If `--autostart` was passed, loop 30 s emitting `sync-progress` with `wait_remaining_s` (`src-tauri/src/main.rs:1491`).
4. Run `crawler::run_crawl` (empty DB) or `reconcile::run_startup_reconcile` (existing DB), emitting throttled (~250 ms) `sync-progress` (`src-tauri/src/search_engine/crawler.rs:352`, `src-tauri/src/search_engine/reconcile.rs:63`).
5. Run `apps::sync_apps_at(&db_path_bg)` (`src-tauri/src/search_engine/apps.rs:190`).
6. Run `reconcile::run_fallback_check` (`src-tauri/src/main.rs:1585`, `src-tauri/src/search_engine/reconcile.rs:323`).
7. Call `start_monitors` to launch watcher (if `crawler.watcher_enabled`) and fallback loop (`src-tauri/src/main.rs:745`, `1590`).
8. Set `SyncPhase::Ready`, store `CrawlDone = true`, drop `ReindexingGuard`, and emit `sync-complete` (`src-tauri/src/main.rs:1606`).

## If you change this

- **Hits:** [App Shell](../objects/runtime/app-shell.md), [Shared State](../objects/runtime/shared-state.md), [Launcher Window](../objects/ui/launcher-window.md) (`initSync`, `sync-progress`, `sync-complete`).
- **Does not hit:** [Converter Registry](../objects/index-engine/converter-registry.md) or [Settings Window](../objects/ui/settings-window.md) (Settings does not listen to `sync-*`).

## Caveats in current code

- Step 6 (`run_fallback_check`) runs **before** Step 7 (`start_monitors`), contradicting its comment in `reconcile.rs` and leaving a small gap before the watcher attaches.
- On `sync-complete` error, `script.js:1239` references unimplemented `Settings (Ctrl+,)`.

## Surfaces

| Surface | Role |
|---|---|
| Startup thread (`main.rs`) | Executes sequence under `ReindexingGuard` |
| [Launcher Window](../objects/ui/launcher-window.md) | Gates UI behind `loading-box` until `sync-complete` |

## See

- Objects: [App Shell](../objects/runtime/app-shell.md), [Shared State](../objects/runtime/shared-state.md), [Database](../objects/index-engine/database.md), [Filters](../objects/index-engine/filters.md)
- Source: [main.rs](../../src-tauri/src/main.rs), [reconcile.rs](../../src-tauri/src/search_engine/reconcile.rs)
