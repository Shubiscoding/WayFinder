---
type: object
cluster: runtime
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: src-tauri/src/main.rs
description: Tauri builder, plugins, hotkey, tray, windows, capabilities
---

# App Shell

The Tauri v2 host (`src-tauri/src/main.rs`, `tauri.conf.json`, `capabilities/default.json`) that boots WayFinder, registers plugins, manages windows and tray, and starts background sync.

## Why this shape

- Single-instance plugin runs **first** so a second launch hands focus to the running process instead of spawning a duplicate watcher or contending on SQLite.
- `main` window is fixed `720 × 560` with `transparent: true`, `shadow: false`, and `hide_on_blur` rather than a full-screen overlay, keeping idle GPU/RAM low on Windows.
- `settings` window intercepts `CloseRequested` (`prevent_close` → `hide()`) so reopening Settings is instant without reloading WebView2 state.

## Shape

- Entry point: `fn main()` registers `single-instance`, `log`, `autostart` (`--autostart`), `opener`, `drag`, `global-shortcut`.
- Unified show path: `pub fn show_launcher(app)` updates `LastShown`, calls `show()`/`set_focus()`, and emits `launcher-shown`.
- System tray: left-click or `show` → `show_launcher`; `settings` → `open_settings_window`; `quit` → `app.exit(0)`.
- Windows (`tauri.conf.json:14–44`): `main` (frameless, transparent, hidden) and `settings` (`settings.html`, decorated, resizable, hidden).
- Security: `capabilities/default.json` grants `core`, `window`, `opener`, `drag`, and `global-shortcut` to both `["main", "settings"]`; `security.csp` is `null`.
- Startup sequence (`main.rs:1585–1609`): optional 30 s `--autostart` wait → `run_crawl` or `run_startup_reconcile` → `apps::sync_apps_at` → `run_fallback_check` → `start_monitors` → `SyncPhase::Ready` + `sync-complete`.
- Caveat: `run_fallback_check` currently runs **before** `start_monitors` (leaving a small gap before the watcher starts), contradicting its comment in `reconcile.rs`.

Citations: `src-tauri/src/main.rs:45`, `src-tauri/src/main.rs:1229`, `src-tauri/src/main.rs:1257`, `src-tauri/src/main.rs:1275`, `src-tauri/src/main.rs:1296`, `src-tauri/src/main.rs:1319`, `src-tauri/src/main.rs:1376`, `src-tauri/src/main.rs:1414`, `src-tauri/src/main.rs:1585`, `src-tauri/tauri.conf.json:14`

## Connected to

- **owns:** [Config](config.md), [Shared State](shared-state.md), [IPC Commands](ipc-commands.md)
- **owned-by:** OS process (`way_finder` binary)
- **joins:** [Database](../index-engine/database.md), [Launcher Window](../ui/launcher-window.md), [Settings Window](../ui/settings-window.md)
- **looks-like-but-is-not:** `vite.config.mjs` (dev server / multi-entry frontend bundler only, not runtime shell)

## If you change this

- **Hits:** plugin init order, window labels/permissions in `capabilities/default.json`, `show_launcher` focus guard, tray actions, [IPC Commands](ipc-commands.md) registration.
- **Does not hit:** ranking logic (`search.rs`/`apps.rs`) or converter formats (`converter/registry.rs`).

## Surfaces

| Surface | Role |
|---|---|
| OS / user | Global hotkey (`Alt+Space` default), tray icon, `--autostart` login launch, second-instance launch |
| [Launcher Window](../ui/launcher-window.md) | Receives `launcher-shown`, `sync-progress`, `sync-complete`, `config-changed` |
| [Settings Window](../ui/settings-window.md) | Opened by tray or `open_settings_window`; hidden on close |

## See

- Source: [main.rs](../../../src-tauri/src/main.rs)
- Config: [tauri.conf.json](../../../src-tauri/tauri.conf.json)
- Permissions: [default.json](../../../src-tauri/capabilities/default.json)
