# Index Engine — Context, Rules, and History

Read this file before you edit `src-tauri/src/search_engine/*` or `src-tauri/src/converter/*`.

## Cards in this cluster

See [\_index.md](_index.md): `database`, `paths`, `filters`, `converter-registry`.

## Rules

- Open `index.db` in WAL mode through `database::open()`. Give each background worker its own connection. Reason: one shared connection locks searches during writes.
- Do not write SQLite migrations. Bump `SCHEMA_VERSION` in `database.rs` and let `create_table()` drop and rebuild tables. Reason: `index.db` is a cache of the disk.
- Funnel every `files` write through `FileEntry::new` so `paths::normalize_path` runs at one point. Reason: mixed casing, slashes, and `\\?\` prefixes create duplicate rows on Windows.
- Use lazy `BatchTx` (commits every 500 writes, retries once, rolls back on error). Reason: empty batches must not take write locks.
- Use one shared `crawler::Filters` across crawl, reconcile, and watcher. Reason: mismatched rules cause crawl and watcher to fight over rows.
- Check the Windows hidden attribute top-down with `symlink_metadata`.
- Do **not** blanket-skip `FILE_ATTRIBUTE_REPARSE_POINT`. Reason: OneDrive placeholder files carry that attribute and must stay indexed.
- Use bound SQL parameters (`?1`). Escape `%`, `_`, and `\` in every `LIKE` query.
- Skip permission errors and continue. Never crash a crawl or reconcile. Keep missing-root, errored-folder, and zero-visit circuit-breaker guards in reconcile.
- In `apps.rs`, use word-based junk filtering and delete stale apps only when the scan is complete and non-empty. Reason: preserve `usage_count`.
- Keep every converter as one entry in `CONVERTERS` (`converter/registry.rs`). Keep `image` crate default features OFF. Reason: default features pull in AVIF and make builds huge.
- In `convert_file`, require the exact picked full path and a bare target name (no `\`, `/`, `:`). Refuse overwrites and delete partial output on error.
- Run `cargo check -q --message-format=short 2>&1 | Select-Object -First 40` once after Rust edits. Do not run `cargo build` or `tauri build` unless asked.

## Key decisions (`C:\dev\Project Instructions\decisions.md`)

- **#4, #29** *(updated by #41)* Three-tier freshness (`notify`, startup reconcile, configurable fallback).
- **#5** Index scope and OneDrive reparse-point rule.
- **#6, #18, #30** Tiered ranking (`name_lower` prefix → contains → `SkimMatcherV2` fuzzy + recency).
- **#7–#9, #27, #28, #36** Converter registry, pure-Rust `image` first, audio/doc-to-pdf deferred to LGPL sidecars, file-only picker flow.
- **#16, #19** Separate DB connection in WAL mode; drop and rebuild on schema bump.
- **#38** Separate `apps` table with Start Menu `.lnk` scan.
- **#40** Verified Windows NTFS junction behavior under `follow_links(false)`.
- **#41** *(updated by #42)* `skip_dot_dirs`, `exclude_extensions` (4 defaults in current code), schema v5, `fallback_interval_secs = 900`, single-pass reconcile, safer `apps:` sync.

## Past commits touching `index-engine/`

| Commit | Date | Files | Change |
|---|---|---|---|
| `861a487` | 2026-11-10 | `crawler.rs`, `database.rs`, `reconcile.rs`, `search.rs`, `watcher.rs`, `converter/*` | Initial SQLite engine, watcher, reconcile, fuzzy search, image converter. |
| `9e1f674` | 2026-11-10 | `crawler.rs`, `database.rs`, `reconcile.rs`, `watcher.rs` | Phase 5.5 logging and watcher/reconcile updates. |
| `2b524d0` | 2026-11-11 | `converter/*`, `crawler.rs`, `database.rs`, `reconcile.rs`, `search.rs` | Phase 5.6 progress callbacks and `con:` rework (units removed, exact paths). |
| `ef0a315` | 2026-11-11 | `apps.rs`, `database.rs`, `mod.rs`, `search.rs`, `watcher.rs` | Phase 5.7: added `apps.rs` (`apps` table) and Start Menu watcher. |
| `9736808` | 2026-11-12 | `paths.rs`, `apps.rs`, `crawler.rs`, `database.rs`, `reconcile.rs`, `watcher.rs` | Phase 5.7c: unified path normalizer, schema v5, lazy `BatchTx`, `Filters`, single-pass reconcile, safer `apps:` sync. |
| Staged | Uncommitted | `crawler.rs`, `reconcile.rs`, `watcher.rs` | Config v2 `Filters` fields (`include_extensions`, `include_hidden`, `follow_symlinks`, `max_depth`, `watcher_enabled`). |

## Known bugs in this cluster

- `follow_symlinks: true` breaks parity: `crawler`/`run_startup_reconcile` follow links, but `watcher`/`run_cheap_fallback`/`sync_folder` always call `symlink_metadata`.
- `files.extension` uses `BINARY` collation (case-sensitive).
- `search.rs:388` duplicates `database::escape_like`.
- `registry.rs:64` duplicates the extension list in `supported_source_extensions()`.
- 6 of 7 images in `src-tauri/images/` are unused leftovers (only `Lemon.jfif` is used in a unit test).
