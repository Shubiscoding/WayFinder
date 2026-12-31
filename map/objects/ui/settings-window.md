---
type: object
cluster: ui
universe: live
status: verified
verified: 2026-12-31 (Updates @ 00522d8 + 16 staged)
entity: frontend/settings.js
description: Dedicated 4-tab Settings window (draft/save/reset, preview, reindex)
---

# Settings Window

The dedicated editable Config v2 window (`frontend/settings.html`, `frontend/settings.js`, `frontend/settings.css`), bundled as Vite entry `settings`.

## Why this shape

- Runs in a separate `WebviewWindow` (`settings`, hidden on close) so the main launcher stays small and frameless while Settings gets full-size controls, a live motion preview, and an index-status view.
- Maintains separate `savedConfig`, `draftConfig`, and `appliedCrawlerConfig` snapshots so dirty state and "Reindex required" notices stay distinct from live preview edits.

## Shape

- Hash-routed tabs: `#animations`, `#crawler`, `#general`, `#about`.
- Bottom bar: `Reset section`, `Reset all` (with confirm modal), `Save changes` (calls `set_config` under `withSaveLock`, reconciles concurrent edits via `reconcileDraftAfterSave`).
- `crawler` actions: `pick_folder` for roots, extension presets/chips, `Apply and Reindex` (`btnApplyReindex`, `settings.js:449` → `set_config` + `reindex_crawler`).
- `about` actions: `loadAboutStats` (`settings.js:525` → `get_index_stats`), `Open File` (`open_config`), `Rebuild Index` (`btnRebuildIndex`, `settings.js:547` → confirm → `rebuild_index`).
- Event listened: `config-changed` (`settings.js:696`; updates draft only when `!isDirty && !isSaving`). Does **not** listen to `sync-progress` or `sync-complete`.
- **Known bugs:**
  - `btnResetSection` (`settings.js:648`) stays active on `#about` and sends `reset_config({ section: "about" })`, which wipes **all** config sections in `main.rs:578` with no confirmation.
  - `initSettings()` (`settings.js:680`) mutates `draftConfig.animations.enabled = false` under `prefers-reduced-motion: reduce`, immediately marking Settings dirty and saving `enabled: false` if the user saves anything else.
  - `btnApplyReindex` (`settings.js:464`) and `btnRebuildIndex` (`settings.js:555`) optimistically update `appliedCrawlerConfig` immediately after spawning async Rust threads, before errors or completion are known; `loadAboutStats()` (`settings.js:559`) runs before `rebuild_index` completes.
  - `hotkeyRestartBadge` (`settings.js:170`, `489`) displays `Restart recommended` even though `apply_and_save_config` live-re-registers hotkeys immediately.
  - Minor convention note: `settings.js:293, 333` use `innerHTML` with static strings only.

Citations: `frontend/settings.js:170`, `frontend/settings.js:293`, `frontend/settings.js:333`, `frontend/settings.js:449`, `frontend/settings.js:464`, `frontend/settings.js:489`, `frontend/settings.js:525`, `frontend/settings.js:547`, `frontend/settings.js:555`, `frontend/settings.js:559`, `frontend/settings.js:648`, `frontend/settings.js:680`, `frontend/settings.js:696`

## Connected to

- **owns:** draft config state, live preview state, confirm modal
- **owned-by:** [App Shell](../runtime/app-shell.md) (`settings` window in `tauri.conf.json`)
- **joins:** [Config](../runtime/config.md), [IPC Commands](../runtime/ipc-commands.md), [Shared State](../runtime/shared-state.md) (`ActiveIndexPolicy`)
- **looks-like-but-is-not:** `#settings-box` (ghost modal in `index.html`) or a separate Settings binary (older plan in `decisions.md #10`)

## If you change this

- **Hits:** `frontend/settings.html` IDs/hooks cataloged in `DESIGN_AUDIT.md`, `frontend/settings.css` (duplicated `:root` variables), `config.rs` field names in `set_config` patch payloads.
- **Does not hit:** `search.rs` ranking or `converter/` registry.

## Surfaces

| Surface | Role |
|---|---|
| User | Edits `animations`, `crawler`, `general`; views stats; triggers reindex/rebuild |
| [IPC Commands](../runtime/ipc-commands.md) | Invokes `get_config`, `set_config`, `reset_config`, `pick_folder`, `open_config`, `get_index_stats`, `reindex_crawler`, `rebuild_index` |

## See

- Source: [settings.js](../../../frontend/settings.js)
- Markup: [settings.html](../../../frontend/settings.html)
- Styles: [settings.css](../../../frontend/settings.css)
