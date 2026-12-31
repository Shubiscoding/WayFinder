---
type: object
cluster: index-engine
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: src-tauri/src/search_engine/crawler.rs
description: Shared crawl/reconcile/watcher Filters and symlink rules
---

# Filters

Shared indexing filter struct (`crawler::Filters` in `src-tauri/src/search_engine/crawler.rs`) built from `Config` and reused across crawl, incremental `index_tree`, startup reconcile, fallback sync, and watcher.

## Why this shape

- One `Filters` struct prevents crawl, reconcile, and watcher from disagreeing on what belongs in `index.db` (e.g., skipping `.cargo` during crawl only to have the watcher insert it later).
- Cheap checks run before disk stats: depth → dir names / dot-dirs → file extensions → Windows hidden attribute (`symlink_metadata` top-down from root).
- Reparse points are **not** blanket-skipped because OneDrive placeholder files carry `FILE_ATTRIBUTE_REPARSE_POINT`.

## Shape

- `Filters` fields (`crawler.rs:28`): `exclude_dirs`, `include_extensions`, `exclude_extensions`, `include_hidden`, `follow_symlinks`, `max_depth`, `skip_dot_dirs`.
- Walk-time check: `should_skip_entry` / `should_skip_entry_with_base_depth` (`crawler.rs:135`, `140`).
- Path-time check: `should_skip_path` (`crawler.rs:182`) + `is_under_excluded_ancestor` (in-memory only for watcher hot path).
- Hidden check: `is_hidden_in_roots` (`crawler.rs:282`) checks top-down via `symlink_metadata`.
- Crawl entry points: `index_tree` (`crawler.rs:304`) and `run_crawl` (`crawler.rs:352`).
- **Known parity bug:** when `follow_symlinks = true`, `crawler.rs:313, 378` and `reconcile.rs:73` follow links via `WalkDir::follow_links(true)`, whereas `watcher.rs:252` and `reconcile.rs:436, 502` always call `std::fs::symlink_metadata` (where `meta.is_dir()` is `false` for symlinks/junctions), misclassifying or pruning symlinked directories.
- **Note:** `crawler.rs:7` header comment still says `follow_links(false)` unconditionally.

Citations: `src-tauri/src/search_engine/crawler.rs:7`, `src-tauri/src/search_engine/crawler.rs:28`, `src-tauri/src/search_engine/crawler.rs:135`, `src-tauri/src/search_engine/crawler.rs:140`, `src-tauri/src/search_engine/crawler.rs:182`, `src-tauri/src/search_engine/crawler.rs:282`, `src-tauri/src/search_engine/crawler.rs:304`, `src-tauri/src/search_engine/crawler.rs:313`, `src-tauri/src/search_engine/crawler.rs:352`, `src-tauri/src/search_engine/crawler.rs:378`, `src-tauri/src/search_engine/reconcile.rs:73`, `src-tauri/src/search_engine/reconcile.rs:436`, `src-tauri/src/search_engine/watcher.rs:252`

## Connected to

- **owns:** inclusion/exclusion semantics for `files`
- **owned-by:** [Shared State](../runtime/shared-state.md) (`IndexPolicy` holds the active `Filters` snapshot)
- **joins:** [Config](../runtime/config.md), [Paths](paths.md), [Database](database.md)
- **looks-like-but-is-not:** `apps.rs` junk shortcut filter (`is_junk_shortcut`, separate Start Menu rule)

## If you change this

- **Hits:** `run_crawl`, `index_tree`, `reconcile.rs` (`run_startup_reconcile`, `sync_folder`), `watcher.rs` (`classify_event`, `handle_path_change`), and `main.rs` `prune_filtered_extensions`.
- **Does not hit:** `search.rs` ranking tiers or `converter/registry.rs` supported extensions.

## Surfaces

| Surface | Role |
|---|---|
| `crawler.rs` | `run_crawl`, `index_tree` |
| `reconcile.rs` | `run_startup_reconcile`, `run_cheap_fallback`, `sync_folder` |
| `watcher.rs` | `classify_event`, `handle_path_change` |
| `main.rs` | Builds `Filters::from_config` inside `IndexPolicy`; calls `prune_filtered_extensions` |

## See

- Source: [crawler.rs](../../../src-tauri/src/search_engine/crawler.rs)
