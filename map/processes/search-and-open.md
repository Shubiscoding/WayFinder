---
type: process
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
description: Debounced search (#fil/#fol/#app/#con), safe open/launch, and Copy-only drag-out
consumes: ["../objects/ui/launcher-window.md", "../objects/runtime/ipc-commands.md", "../objects/index-engine/database.md"]
produces: ["../objects/ui/launcher-window.md", "../objects/index-engine/database.md"]
---

# search-and-open

Turns user typing into ranked search hits and either opens/launches the selected item safely or copies it out via native OS drag.

## Input → Movement → Output

Typing in `input` debounces for 80 ms, assigns a `searchTicket`, and invokes the mode's async Tauri command (`search_files`, `search_folders`, `search_apps`, or `search_convertible`). Rust locks `Db`, runs tiered prefix → contains → fuzzy SQL queries, scores and ranks matches, and returns up to 5 hits. Pressing Enter opens the file/folder via `open_path` (or launches an app by `id` via `launch_app`, incrementing `usage_count`); dragging ≥ 5 px on a `#fil`/`#fol` row starts a Copy-only OS drag via `check_drag_path` + `startDrag`.

## Why this shape

Debouncing and `searchTicket` stop out-of-order results from flashing on fast typing. Routing opens through `ensure_indexed` + `opener` plugin (`ShellExecuteW`) prevents command injection from special characters like `&` in file names, and `DragActive` keeps `hide_on_blur` from cancelling an active OLE drag loop.

## Steps

1. User types in `#fil`/`#fol`/`#app`/`#con`; `scheduleUpdate()` waits 80 ms and drops stale responses via `searchTicket` (`frontend/script.js:812`, `849`).
2. Slash commands (`/settings`, `/quit`) short-circuit before Rust search (`frontend/script.js:824`).
3. Rust `search_files`/`search_folders` (`src-tauri/src/search_engine/search.rs:37`, `42`) or `search_apps` (`src-tauri/src/search_engine/apps.rs:287`) run prefix → contains → fuzzy (`SkimMatcherV2`), score via `score_match` (`search.rs:401`), add recency/usage bonus, and `.take(5)`.
4. **Open file/folder:** `open_path` checks `ensure_indexed` and invokes `app.opener().open_path(...)`, then launcher dismisses (`src-tauri/src/main.rs:346`).
5. **Launch app:** `launch_app(id)` calls `apps::prepare_launch`, launches via `opener`, runs `apps::record_app_usage`, and hides `main` (`src-tauri/src/main.rs:234`, `src-tauri/src/search_engine/apps.rs:429`, `448`).
6. **Drag-out (`#fil`/`#fol` only):** `beginDragOut` calls `check_drag_path`, sets `set_drag_active(true)`, runs `@crabnebula/tauri-plugin-drag` `startDrag` (`mode: 'copy'`), and resets `DragActive` (`frontend/script.js:388`, `src-tauri/src/main.rs:362`, `375`).

## If you change this

- **Hits:** [Launcher Window](../objects/ui/launcher-window.md), [IPC Commands](../objects/runtime/ipc-commands.md), [Database](../objects/index-engine/database.md) (index columns and `apps.usage_count`).
- **Does not hit:** [Settings Window](../objects/ui/settings-window.md) (except `general.max_results` mismatch below) or [Converter Registry](../objects/index-engine/converter-registry.md).

## Known mismatch

- Rust hardcodes `MAX_RESULTS = 5` (`search.rs:19`) and `MAX_APP_RESULTS = 5` (`apps.rs:23`), so `config.general.max_results` values above `5` have no effect.

## Surfaces

| Surface | Role |
|---|---|
| [Launcher Window](../objects/ui/launcher-window.md) | Debounce, render, open, drag-out |
| OS shell (`opener`, `drag`) | Launches targets without `cmd`; executes Copy-only drag |

## See

- Objects: [Launcher Window](../objects/ui/launcher-window.md), [IPC Commands](../objects/runtime/ipc-commands.md), [Database](../objects/index-engine/database.md)
- Source: [search.rs](../../src-tauri/src/search_engine/search.rs), [apps.rs](../../src-tauri/src/search_engine/apps.rs), [script.js](../../frontend/script.js)
