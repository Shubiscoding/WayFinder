---
type: object
cluster: index-engine
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: src-tauri/src/search_engine/paths.rs
description: Canonical Windows path normalizer and case-insensitive helpers
---

# Paths

Single path normalizer and case-insensitive comparison module (`src-tauri/src/search_engine/paths.rs`) used by every writer into SQLite and every root/prefix check.

## Why this shape

- On Windows, mixed drive-letter casing (`c:` vs `C:`), forward/back slashes, verbatim `\\?\` prefixes, and trailing separators would otherwise split one disk item into duplicate rows or miss root membership checks.
- Centralizing normalization here (enforced by `FileEntry::new`) keeps `crawler`, `reconcile`, `watcher`, `apps`, and `config` agreeing on path identity without touching disk.

## Shape

- `normalize_path(path)` (`paths.rs:14`): converts `/` → `\`, strips `\\?\` and `\\?\UNC\`, collapses repeated `\`, uppercases ASCII drive letters, strips trailing `\` except on root/drive-root/UNC prefix.
- `path_key(path)` (`paths.rs:68`): lowercase `normalize_path` key for in-memory maps/sets.
- `is_under_ci(path, dir)` (`paths.rs:74`): boundary-safe descendant/equality check (`C:\Users\Alice2` does **not** match `C:\Users\Alice`).
- `is_same_path_ci(a, b)` (`paths.rs:91`): non-empty canonical lowercase equality.

Citations: `src-tauri/src/search_engine/paths.rs:14`, `src-tauri/src/search_engine/paths.rs:68`, `src-tauri/src/search_engine/paths.rs:74`, `src-tauri/src/search_engine/paths.rs:91`

## Connected to

- **owns:** canonical path format rules
- **owned-by:** `search_engine` module
- **joins:** [Database](database.md) (`FileEntry::new`, `delete_by_path*`, `is_indexed`, `children_of`), [Filters](filters.md), [Config](../runtime/config.md) (`validate_roots_with_existing`), `watcher.rs`, `reconcile.rs`, `apps.rs`
- **looks-like-but-is-not:** `std::fs::canonicalize` (hits disk and returns `\\?\` verbatim prefixes; `paths.rs` is pure string normalization)

## If you change this

- **Hits:** SQLite `UNIQUE COLLATE NOCASE` dedupe keys, root containment checks in `config.rs`/`crawler.rs`/`reconcile.rs`/`watcher.rs`, and `FileEntry::new`.
- **Does not hit:** `converter/` bare target file-name validation (`converter/mod.rs`).

## Surfaces

| Surface | Role |
|---|---|
| `database.rs`, `crawler.rs`, `reconcile.rs`, `watcher.rs`, `apps.rs` | Normalizes paths before writes and comparisons |
| `config.rs` | Deduplicates and nests `crawler.roots` |

## See

- Source: [paths.rs](../../../src-tauri/src/search_engine/paths.rs)
