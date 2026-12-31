---
type: object
cluster: index-engine
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: src-tauri/src/search_engine/database.rs
description: SQLite index.db schema v5 (files, apps), BatchTx, RateLimitedLog
---

# Database

The local SQLite cache (`%APPDATA%\com.wayfinder.app\index.db`) managed by `src-tauri/src/search_engine/database.rs` at schema version `5`.

## Why this shape

- The index is treated as a rebuildable cache: when `PRAGMA user_version < SCHEMA_VERSION`, tables are dropped and rebuilt instead of migrated.
- WAL mode + 15 s `busy_timeout` allow concurrent search reads while background threads commit writes.
- `BatchTx` opens `BEGIN IMMEDIATE` lazily and commits every 500 writes (retry once, then rollback), avoiding long write locks and empty-batch contention.
- Separate `apps` table keeps Start Menu shortcuts out of `#fil` and preserves `usage_count` via `name_lower UNIQUE`.

## Shape

- `SCHEMA_VERSION = 5` (`database.rs:12`).
- `files` table (`database.rs:71–85`): `id`, `name`, `name_lower`, `path UNIQUE COLLATE NOCASE`, `parent COLLATE NOCASE`, `extension`, `is_dir`, `created_at`, `modified_at`; indexes `idx_files_kind_name (is_dir, name_lower)` and `idx_files_parent (parent)`.
- `apps` table (`database.rs:87–95`): `id`, `name`, `name_lower UNIQUE`, `path UNIQUE COLLATE NOCASE`, `usage_count`; index `idx_apps_usage (usage_count DESC)`.
- `FileEntry::new` (`database.rs:26`) funnels every `files` insert/upsert through `paths::normalize_path`.
- Helpers: `open`, `create_table`, `insert_entry`, `upsert_entry`, `delete_missing` (chunks of 500), `delete_by_path`, `delete_by_path_prefix`, `escape_like`, `is_indexed`, `children_of`, `delete_entry_and_children`, `BatchTx` (`BATCH = 500`), `RateLimitedLog`.
- **Minor quirks:** `extension` uses default `BINARY` collation (contributes to `prune_filtered_extensions` bug in [IPC Commands](../runtime/ipc-commands.md)). `search.rs:388` duplicates `escape_like` instead of reusing `database::escape_like`.

Citations: `src-tauri/src/search_engine/database.rs:12`, `src-tauri/src/search_engine/database.rs:16`, `src-tauri/src/search_engine/database.rs:53`, `src-tauri/src/search_engine/database.rs:63`, `src-tauri/src/search_engine/database.rs:87`, `src-tauri/src/search_engine/database.rs:285`, `src-tauri/src/search_engine/database.rs:352`, `src-tauri/src/search_engine/database.rs:358`, `src-tauri/src/search_engine/search.rs:388`

## Connected to

- **owns:** `index.db`, `index.db-wal`, `index.db-shm`
- **owned-by:** [Shared State](../runtime/shared-state.md) (`Db` holds the read connection; workers open their own)
- **joins:** [Paths](paths.md), [Filters](filters.md)
- **looks-like-but-is-not:** `config.json` (`version: 2`, user settings) vs `index.db` (`SCHEMA_VERSION: 5`, rebuildable cache)

## If you change this

- **Hits:** every SQL caller (`crawler.rs`, `reconcile.rs`, `watcher.rs`, `search.rs`, `apps.rs`, `main.rs` `get_index_stats`/`prune_filtered_extensions`/`rebuild_index`), triggers full re-crawl on next startup if `SCHEMA_VERSION` bumps (resets `apps.usage_count`).
- **Does not hit:** [Config](../runtime/config.md) version or [Converter Registry](converter-registry.md).

## Surfaces

| Surface | Role |
|---|---|
| `search.rs`, `apps.rs` (`Db` lock) | Reads index (and `launch_app` updates `apps.usage_count`) |
| `crawler.rs`, `reconcile.rs`, `watcher.rs`, `apps.rs` | Own connections; write via `BatchTx` / transactions |
| `main.rs` (`get_index_stats`, `rebuild_index`, `prune_filtered_extensions`) | Reads counts/size; wipes or prunes `files` |

## See

- Source: [database.rs](../../../src-tauri/src/search_engine/database.rs)
