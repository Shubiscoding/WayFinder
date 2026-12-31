---
type: object
cluster: ui
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: frontend/script.js
description: Main launcher window (6 modes, slash cmds, drag-out, ghost modal)
---

# Launcher Window

The primary always-on-top search window (`frontend/index.html`, `frontend/script.js`, `frontend/style.css`), bundled as Vite entry `main`.

## Why this shape

- Vanilla HTML/CSS/JS with locally bundled pixel fonts (`Silkscreen`, `VT323`) keeps idle RAM low and works offline.
- 80 ms debounce + monotonic `searchTicket` prevent spamming Rust and drop out-of-order results.
- `html { background: rgba(0,0,0,0.01) }` prevents WebView2 click-through; `.launcher` animates with `scaleX` (not `clip-path`) so the chip dropdown menu is never clipped.

## Shape

- `COMMANDS` table (`script.js:12`): `fil`, `fol`, `app`, `con`, `bow`, `sys`.
- Slash commands (`script.js:824`): `/settings` → `open_settings_window`, `/quit` → `quit_app`.
- Overlays: `error-box` (`showError`, `script.js:115`) and `loading-box` (stacked `showLoading` gated on `sync_status` / `sync-progress` / `sync-complete`).
- Drag-out (`script.js:388`): `#fil`/`#fol` rows arm on left `mousedown`, start Copy-only `startDrag` after 5 px move via `check_drag_path` + `set_drag_active`.
- Events listened: `launcher-shown` (`script.js:1210`), `sync-progress` (`script.js:1213`), `sync-complete` (`script.js:1226`), `config-changed` (`script.js:1257`).
- **Ghost leftover:** `#settings-box` modal (`index.html`), `openSettings()` (`script.js:298`), and `open-settings` listener (`script.js:1211`) are never triggered by Rust.
- **Known bugs:**
  - `maxResults` (`script.js:106`, `862`) defaults to `8` and reads `config.general.max_results`, but Rust caps results at `5` (`search.rs:19`, `apps.rs:23`).
  - `sync-complete` error message (`script.js:1239`) tells users `Settings (Ctrl+,)`, which is not implemented.
  - `initSync()` (`script.js:1192`) can push a second `'sync'` loading entry if `sync-progress` fires first (cleared when `sync-complete` calls `hideLoading()`).
  - `searchSys` (`script.js:686`) and slash commands (`script.js:824`) invoke `open_settings_window`/`quit_app` without `.catch(showError)`.

Citations: `frontend/script.js:12`, `frontend/script.js:106`, `frontend/script.js:115`, `frontend/script.js:298`, `frontend/script.js:388`, `frontend/script.js:538`, `frontend/script.js:563`, `frontend/script.js:686`, `frontend/script.js:824`, `frontend/script.js:862`, `frontend/script.js:1192`, `frontend/script.js:1210`, `frontend/script.js:1211`, `frontend/script.js:1239`, `frontend/script.js:1257`

## Connected to

- **owns:** launcher DOM, mode state, `con:` picker state, drag state
- **owned-by:** [App Shell](../runtime/app-shell.md) (`main` window in `tauri.conf.json`)
- **joins:** [IPC Commands](../runtime/ipc-commands.md), [Config](../runtime/config.md) (`animations`, `general.max_results`), [Converter Registry](../index-engine/converter-registry.md)
- **looks-like-but-is-not:** `#settings-box` (ghost read-only modal inside `index.html`) vs [Settings Window](settings-window.md) (live `settings.html` window)

## If you change this

- **Hits:** `frontend/style.css` CSS variables (duplicated in `settings.css`), `COMMANDS` table, keyboard handlers in `onKeydown`, and `vite.config.mjs` entry if renamed.
- **Does not hit:** `settings.js` state or SQLite schema.

## Surfaces

| Surface | Role |
|---|---|
| User (keyboard / mouse) | Prefix search, slash commands, drag-out copy, Esc/blur dismiss |
| [IPC Commands](../runtime/ipc-commands.md) | Invokes search, launch, convert, drag, hide, quit, config, sync commands |

## See

- Source: [script.js](../../../frontend/script.js)
- Markup: [index.html](../../../frontend/index.html)
- Styles: [style.css](../../../frontend/style.css)
