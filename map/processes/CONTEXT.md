# Processes — Context, Rules, and History

Read this file before you change any runtime flow across multiple modules.

## Process cards

See [\_index.md](_index.md): `startup-sync`, `live-watch-and-fallback`, `search-and-open`, `convert-file`, `save-and-reindex`.

## Rules

- Do not use polling loops to track startup sync or config changes. Use events (`sync-progress`, `sync-complete`, `config-changed`).
- Hold `ReindexingGuard` during startup sync, `reindex_crawler`, and `rebuild_index`. Reason: two syncs must never write at the same time.
- Stop `WatcherState` and `FallbackState` before `reindex_crawler` or `rebuild_index`. Restart them before releasing `ReindexingGuard`.
- Drop `BatchTx` before calling `apps::sync_apps` in the watcher. Reason: open write transactions deadlock the second write.
- Check that every configured root satisfies `is_dir()` before `rebuild_index` runs `DELETE FROM files`. Reason: an unplugged drive must not wipe the index.
- Save `config.json` atomically **before** updating `AppConfig`. Roll back hotkey registration if saving fails.
- Keep drag-out mode as Copy-only (`mode: 'copy'`). Keep `DragActive` true until the drag ends so blur does not cancel the OS drag.
- Leave every manual test item in `C:\dev\Project Instructions\workflows.md` unticked until a person runs and verifies it on the app.

## Key decisions (`C:\dev\Project Instructions\decisions.md`)

- **#16, #17** Separate DB connection in WAL mode; async commands off the UI thread.
- **#29–#31** Three-tier freshness, ranked search with recency, unified `show_launcher`.
- **#36–#39** Exact-path `con:` flow, sequential startup sync gate, `apps:` discovery, Copy-only drag-out.
- **#41, #43** Single-pass reconcile, 900 s fallback default, Config v2 save/reindex flow.

## Flow commit history

| Commit | Date | Flows changed |
|---|---|---|
| `861a487` | 2026-11-10 | Initial crawl, watch, search, open, convert. |
| `9e1f674` | 2026-11-10 | Phase 5.5 `show_launcher`, quit/tray, autostart 30 s wait. |
| `2b524d0` | 2026-11-11 | Phase 5.6 sequential `startup-sync` gate; `convert-file` exact-path rework. |
| `ef0a315` | 2026-11-11 | Phase 5.7 `search-and-open` app launch; Start Menu watch in `live-watch-and-fallback`. |
| `9736808` | 2026-11-12 | Phase 5.7c + 5.8 single-pass reconcile, lazy `BatchTx`, Copy-only drag-out. |
| Staged | Uncommitted | `save-and-reindex` (`set_config`, `reset_config`, `reindex_crawler`, `rebuild_index`, `config-changed`). |

## Active flow caveats

- In `startup-sync`, `run_fallback_check` runs **before** `start_monitors` (`main.rs:1585`, `1590`), leaving a small gap before the watcher starts.
- In `save-and-reindex`, `settings.js` does not listen to `sync-progress` or `sync-complete`. Saving crawler settings without clicking **Apply and Reindex** does not restart monitors.
