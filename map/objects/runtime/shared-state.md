---
type: object
cluster: runtime
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: src-tauri/src/main.rs
description: Shared Tauri managed state, locks, policies, and handles
---

# Shared State

Tauri managed state structs in `src-tauri/src/main.rs` that coordinate locking, active indexing policy, blur suppression, and background worker lifecycle.

## Why this shape

- `Db(Mutex<Connection>)` serves searches and stats; background crawl/reconcile/watcher/fallback each open their own SQLite connection so long writes never block search reads (WAL mode).
- `HideOnBlur` and `DragActive` are `AtomicBool` so the main-thread `Focused(false)` event handler reads them lock-free.
- `ReindexingGuard` prevents overlapping startup sync, `reindex_crawler`, and `rebuild_index` runs; `ActiveIndexPolicy` tracks the policy actually reflected in `index.db` and running monitors (separate from unapplied `AppConfig` edits).

## Shape

| Struct | Type | Purpose |
|---|---|---|
| `LastShown` | `Arc<Mutex<Instant>>` | 150 ms blur grace timer after `show_launcher` (`main.rs:37`) |
| `DragActive` | `Arc<AtomicBool>` | Suppresses `hide_on_blur` during native OS drag (`main.rs:41`) |
| `Db` | `Mutex<Connection>` | Search/stats read connection (`main.rs:61`) |
| `AppConfig` | `Arc<Mutex<Config>>` | Saved Config v2 snapshot (`main.rs:64`) |
| `CrawlDone` | `Arc<AtomicBool>` | Used only by ghost/unused `index_status` (`main.rs:67`) |
| `WatcherState` | `Arc<Mutex<Option<WatcherHandle>>>` | Live `notify` watcher handle (`main.rs:71`) |
| `FallbackState` | `Arc<Mutex<Option<FallbackHandle>>>` | Live periodic fallback handle (`main.rs:75`) |
| `ActiveIndexPolicy` | `Arc<Mutex<IndexPolicy>>` | Roots/filters/interval/watcher flag currently active (`main.rs:79`, `98`) |
| `HideOnBlur` | `Arc<AtomicBool>` | Lock-free mirror of `general.hide_on_blur` (`main.rs:102`) |
| `ReindexingGuard` | `Arc<AtomicBool>` | Single-writer guard across sync/reindex/rebuild (`main.rs:106`) |
| `SyncState` | `Arc<Mutex<SyncStateInner>>` | `SyncPhase` (`Waiting`, `Crawling`, `Reconciling`, `Ready`), counts, timer (`main.rs:116`, `156`) |
| `StartupWarning` | `Mutex<Option<String>>` | One-shot config/hotkey warning taken at startup (`main.rs:159`) |

## Connected to

- **owns:** `WatcherHandle` and `FallbackHandle` lifetimes; `Db` read connection
- **owned-by:** [App Shell](app-shell.md) (registered in `main()` and `setup()`)
- **joins:** [Config](config.md), [Database](../index-engine/database.md), [Filters](../index-engine/filters.md), [IPC Commands](ipc-commands.md)
- **looks-like-but-is-not:** `AppConfig` vs `ActiveIndexPolicy` (saving crawler edits updates `AppConfig`, NOT `ActiveIndexPolicy`, until `reindex_crawler` or `rebuild_index` runs)

## If you change this

- **Hits:** lock order in `reindex_crawler`/`rebuild_index`/`apply_and_save_config`, `Focused(false)` blur handler, `sync_status` payload.
- **Does not hit:** SQLite table layout (`database.rs`) or converter functions (`converter/`).

## Surfaces

| Surface | Role |
|---|---|
| [IPC Commands](ipc-commands.md) | Lock and read/update state via `State<'_, T>` |
| Background sync/watcher/fallback threads | Share `WatcherState`, `FallbackState`, `ActiveIndexPolicy`, `ReindexingGuard`, `SyncState` |
| Main-thread window event handler | Reads `LastShown`, `DragActive`, `HideOnBlur` |

## See

- Source: [main.rs](../../../src-tauri/src/main.rs)
