---
type: process
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
description: Settings save/reset, hotkey re-register, config-changed broadcast, reindex & rebuild
consumes: ["../objects/ui/settings-window.md", "../objects/runtime/config.md", "../objects/runtime/shared-state.md"]
produces: ["../objects/runtime/config.md", "../objects/index-engine/database.md", "../objects/runtime/shared-state.md"]
---

# save-and-reindex

Persists Config v2 edits from the Settings window, updates live runtime settings immediately, and optionally pauses monitors to reconcile or rebuild `index.db`.

## Input → Movement → Output

The user edits `draftConfig` in the Settings window and clicks `Save changes`, `Reset section`, `Reset all`, `Apply and Reindex`, or `Rebuild Index`. Rust validates via `config::apply_patch`, live-re-registers a changed hotkey, writes `config.json` atomically before updating `AppConfig` and `HideOnBlur`, syncs OS autostart, and emits `config-changed`. For `Apply and Reindex` or `Rebuild Index`, Rust acquires `ReindexingGuard`, spawns a thread that stops monitors, runs reconcile (+ extension prune) or root check + `DELETE FROM files` + crawl, syncs apps, updates `ActiveIndexPolicy`, restarts monitors, and emits `sync-complete`.

## Why this shape

Writing `config.json` **before** updating `AppConfig` and rolling back hotkey registration on save error keeps memory and disk consistent. Stopping `WatcherState` and `FallbackState` during reindex/rebuild prevents stale-root pruning and SQLite lock contention, and checking all roots are online before `DELETE FROM files` prevents wiping the index for an unplugged drive.

## Steps

1. `settings.js` calls `set_config({ patch })` (`settings.js:453`, `632`) or `reset_config({ section })` (`settings.js:614`) under `withSaveLock`.
2. `config::apply_patch` merges JSON, rejects schema version changes, validates roots/extensions/bounds (`src-tauri/src/config.rs:254`).
3. `apply_and_save_config` validates & swaps global hotkey, saves `config.json` atomically (`tmp` → `rename`), syncs autostart, updates `AppConfig` + `HideOnBlur`, and emits `config-changed` (`src-tauri/src/main.rs:455`).
4. Both `script.js:1257` and `settings.js:696` receive `config-changed` (`settings.js` applies only when `!isDirty && !isSaving`).
5. **Reindex (`reindex_crawler`):** acquires `ReindexingGuard`, spawns thread → `stop_monitors` → `run_startup_reconcile` → `apps::sync_apps_at` → `prune_filtered_extensions` → update `ActiveIndexPolicy` → `start_monitors` → `sync-complete` (`src-tauri/src/main.rs:729`, `745`, `855`, `901`, `1032`).
6. **Rebuild (`rebuild_index`):** same guard/thread pattern, checks every root `is_dir()`, runs `DELETE FROM files`, updates `ActiveIndexPolicy`, runs `crawler::run_crawl` + `apps::sync_apps_at` → `start_monitors` → `sync-complete` (`src-tauri/src/main.rs:1046`, `1124`, `1137`, `1214`).

## If you change this

- **Hits:** [Config](../objects/runtime/config.md), [Shared State](../objects/runtime/shared-state.md), [IPC Commands](../objects/runtime/ipc-commands.md), [Settings Window](../objects/ui/settings-window.md), [Launcher Window](../objects/ui/launcher-window.md).
- **Does not hit:** [Converter Registry](../objects/index-engine/converter-registry.md).

## Known bugs in this flow

- `reset_config({ section: "about" })` hits `_ => Config::default()` (`main.rs:578`) and wipes all settings without confirmation.
- `prune_filtered_extensions` (`main.rs:880`) omits `COLLATE NOCASE` for `include_extensions`, deleting uppercase-extension files.
- `btnApplyReindex` (`settings.js:464`) and `btnRebuildIndex` (`settings.js:555`) clear the reindex bar optimistically before the background thread finishes or reports errors; `settings.js` does not listen to `sync-complete`.
- Saving crawler settings with `Save changes` alone does not restart monitors or update `ActiveIndexPolicy` until `reindex_crawler` / `rebuild_index` or restart.

## Surfaces

| Surface | Role |
|---|---|
| [Settings Window](../objects/ui/settings-window.md) | Triggers save, reset, reindex, rebuild |
| [Launcher Window](../objects/ui/launcher-window.md) | Applies live `animations`/`max_results` on `config-changed` |
| OS (`global-shortcut`, `autostart`) | Re-registers hotkey and login entry |

## See

- Objects: [Config](../objects/runtime/config.md), [Settings Window](../objects/ui/settings-window.md), [Shared State](../objects/runtime/shared-state.md), [Database](../objects/index-engine/database.md)
- Source: [main.rs](../../src-tauri/src/main.rs), [config.rs](../../src-tauri/src/config.rs), [settings.js](../../frontend/settings.js)
