---
type: object
cluster: runtime
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: src-tauri/src/main.rs
description: 25 Tauri IPC commands, 4 live events, and ghost hooks
---

# IPC Commands

The Tauri IPC contract registered in `tauri::generate_handler!` (`src-tauri/src/main.rs:1616–1641`) plus backend-to-frontend events.

## Why this shape

- Commands that touch disk or SQLite use `#[tauri::command(async)]` so they run off the UI thread and never freeze the launcher window.
- Security boundary: `open_path` and `check_drag_path` require `ensure_indexed`; `launch_app` accepts only DB row `id`; `open_url` allows only `http://` and `https://`.
- Exception: `open_config` bypasses index membership specifically so `%APPDATA%\com.wayfinder.app\config.json` can always be opened.

## Shape

**25 registered commands:**
- **Search / launch:** `search_files` (async, `main.rs:193`), `search_folders` (async, `main.rs:206`), `search_apps` (async, `main.rs:219`), `launch_app` (async, `main.rs:234`), `search_convertible` (async, `main.rs:405`).
- **Conversion:** `conversion_targets` (sync, `main.rs:419`), `convert_file` (async, `main.rs:430`).
- **Window / OS / drag:** `hide_window` (sync, `main.rs:291`), `open_path` (async, `main.rs:346`), `check_drag_path` (async, `main.rs:362`), `set_drag_active` (sync, `main.rs:375`), `open_url` (sync, `main.rs:394`), `quit_app` (sync, `main.rs:439`), `open_settings_window` (sync, `main.rs:640`), `pick_folder` (async, hidden `powershell -Sta`, `main.rs:585`).
- **Config / stats / sync:** `get_config` (async, `main.rs:445`), `set_config` (async, `main.rs:536`), `reset_config` (async, `main.rs:558`), `open_config` (async, `main.rs:626`), `get_index_stats` (async, `main.rs:673`), `reindex_crawler` (async, `main.rs:901`), `rebuild_index` (async, `main.rs:1046`), `sync_status` (async, `main.rs:173`), `take_startup_warning` (sync, `main.rs:284`).
- **Ghost / unused:** `index_status` (async, `main.rs:269`) — never invoked by frontend.

**Events (Rust → JS):**
- Live: `launcher-shown`, `sync-progress`, `sync-complete`, `config-changed` (plus `index-progress` emitted by `reindex_crawler`/`rebuild_index`, with no listener in `frontend/`).
- **Ghost listener:** `open-settings` (`script.js:1211`) is never emitted by Rust.

**Known bugs in command handlers:**
- `reset_config` (`main.rs:578`): wildcard `_ => updated = Config::default()` resets **all** sections when `Settings` sends `section: "about"`.
- `prune_filtered_extensions` (`main.rs:880`, called by `reindex_crawler`): omits `COLLATE NOCASE` for `include_extensions`, deleting uppercase-extension files (e.g. `PNG`, `JPG`).
- `apply_and_save_config` (`main.rs:455`): only attempts hotkey registration when `old_cfg.general.hotkey != updated.general.hotkey` (saving the same string after a startup hotkey failure does not retry).

Citations: `src-tauri/src/main.rs:173`, `src-tauri/src/main.rs:269`, `src-tauri/src/main.rs:455`, `src-tauri/src/main.rs:558`, `src-tauri/src/main.rs:578`, `src-tauri/src/main.rs:880`, `src-tauri/src/main.rs:901`, `src-tauri/src/main.rs:1046`, `src-tauri/src/main.rs:1616`, `src-tauri/src/main.rs:1637`

## Connected to

- **owns:** none (facade layer)
- **owned-by:** [App Shell](app-shell.md)
- **joins:** [Shared State](shared-state.md), [Config](config.md), [Database](../index-engine/database.md), [Converter Registry](../index-engine/converter-registry.md), [Launcher Window](../ui/launcher-window.md), [Settings Window](../ui/settings-window.md)
- **looks-like-but-is-not:** `index_status` (ghost polling endpoint) vs `sync_status` (live event-era snapshot)

## If you change this

- **Hits:** command callers in `frontend/script.js` and `frontend/settings.js`, `capabilities/default.json` (if adding plugin calls), `C:\dev\Project Instructions\architecture.md`.
- **Does not hit:** SQLite table columns or `paths.rs` normalization rules.

## Surfaces

| Surface | Role |
|---|---|
| [Launcher Window](../ui/launcher-window.md) | Invokes search/open/drag/convert/hide/quit/config/sync commands |
| [Settings Window](../ui/settings-window.md) | Invokes config/folder-picker/stats/reindex/rebuild commands |

## See

- Source: [main.rs](../../../src-tauri/src/main.rs)
