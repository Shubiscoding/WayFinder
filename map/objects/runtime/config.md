---
type: object
cluster: runtime
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: src-tauri/src/config.rs
description: Config v2 nested schema, v1 migration, apply_patch, validation
---

# Config

User configuration (`config.json` in `%APPDATA%\com.wayfinder.app\`), owned by `src-tauri/src/config.rs` under schema **version 2**.

## Why this shape

- Three nested sections (`crawler`, `animations`, `general`) isolate live UI/hotkey changes from disk-scanning policy changes.
- `#[serde(default)]` plus `migrate_v1_to_v2` preserve user values across partial files and legacy flat v1 configs.
- Atomic writes (`config.json.tmp` → `rename`) and `.bak` backups on invalid JSON/schema prevent a broken edit from crashing startup.

## Shape

- `CURRENT_VERSION = 2` (`config.rs:21`). Stale header comment at `config.rs:4` says `%APPDATA%\WayFinder\config.json` (real folder comes from `tauri.conf.json` identifier `com.wayfinder.app`).
- `crawler` (`CrawlerConfig`): `roots: []`, `exclude_dirs: ["node_modules", ".git", "target"]`, `include_extensions: []`, `exclude_extensions: ["dll", "sys", "tmp", "log"]`, `include_hidden: false`, `follow_symlinks: false`, `max_depth: None`, `watcher_enabled: true`, `skip_dot_dirs: true`, `fallback_interval_secs: 900`.
- `animations` (`AnimationsConfig`): `enabled: true`, `duration_ms: 150`, `stagger_ms: 20`, `easing: "ease-out"`, `min_loading_screen_ms: 400`.
- `general` (`GeneralConfig`): `hotkey: "Alt+Space"`, `autostart: false`, `hide_on_blur: true`, `max_results: 8`.
- Validation (`apply_patch`, `validate_roots_with_existing`, `validate_bounds`): checks new roots exist/are dirs (preserves offline existing roots), drops nested child roots only when `max_depth` is `None`, lowercases/dedupes extensions, rejects schema version changes.
- **Known bugs / gaps:**
  - `validate_bounds` does not reject `max_depth: Some(0)` (skips everything under roots), does not validate `fallback_interval_secs` (clamped silently to `>= 10` in `reconcile.rs:356`), and does not validate `animations.easing`.
  - `animations.min_loading_screen_ms` is stored/validated/editable but never read anywhere.
  - `general.max_results` defaults to `8` (`1–50`), but Rust search hardcodes `5` (`search.rs:19`, `apps.rs:23`).

Citations: `src-tauri/src/config.rs:4`, `src-tauri/src/config.rs:21`, `src-tauri/src/config.rs:46`, `src-tauri/src/config.rs:52`, `src-tauri/src/config.rs:75`, `src-tauri/src/config.rs:102`, `src-tauri/src/config.rs:105`, `src-tauri/src/config.rs:136`, `src-tauri/src/config.rs:225`, `src-tauri/src/config.rs:254`, `src-tauri/src/config.rs:322`, `src-tauri/src/config.rs:335`, `src-tauri/src/config.rs:480`

## Connected to

- **owns:** `config.json` on disk
- **owned-by:** [App Shell](app-shell.md) (loaded in `setup()`, held in `AppConfig`)
- **joins:** [Shared State](shared-state.md) (`AppConfig`, `HideOnBlur`, `IndexPolicy`), [Filters](../index-engine/filters.md), [Settings Window](../ui/settings-window.md), [Launcher Window](../ui/launcher-window.md)
- **looks-like-but-is-not:** `tauri.conf.json` (build-time app/window manifest, not user config)

## If you change this

- **Hits:** `migrate_v1_to_v2`, `apply_patch`, `validate_bounds`, [Filters](../index-engine/filters.md), [Settings Window](../ui/settings-window.md) form bindings, `C:\dev\Project Instructions\architecture.md` & `AGENTS.md`.
- **Does not hit:** [Database](../index-engine/database.md) SQLite schema version (`index.db` is rebuilt separately via `SCHEMA_VERSION`).

## Surfaces

| Surface | Role |
|---|---|
| [App Shell](app-shell.md) | Loads on startup; writes via `apply_and_save_config` |
| [Settings Window](../ui/settings-window.md) | Reads via `get_config`; patches/resets via `set_config` / `reset_config` |
| [Launcher Window](../ui/launcher-window.md) | Reads `animations` & `general.max_results` on load and `config-changed` |
| User / text editor | Direct edits to `%APPDATA%\com.wayfinder.app\config.json` (via `open_config`) |

## See

- Source: [config.rs](../../../src-tauri/src/config.rs)
