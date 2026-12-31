# Effects — Change-Impact Index

Open these cards **before** you edit the area named on the left. Keep details on the cards themselves.

## Before and after you edit

- Check the current git branch. Work on `Updates` or `feature/<name>`, never `main`.
- Do not modify `src-tauri/target/` or `node_modules/`.
- Do not commit, push, merge, or delete branches unless asked. Suggest a one-line commit message instead.
- After editing `map/`, run `python -I map/_tools/links.py` and verify `0 broken`.
- After editing code that changes contracts, defaults, bugs, or flows, update the matching card and `C:\dev\Project Instructions\`.
- Leave manual test items unticked until a person runs them on the app.

## Cargo rules

- Verify Rust changes with: `cargo check -q --message-format=short`
- Do not run `cargo build` or `tauri build` unless the owner asks.
- Show only the first 40 lines of output:
  `cargo check -q --message-format=short 2>&1 | Select-Object -First 40`
- Run the check once and wait for it to finish. Do not poll repeatedly.
- Fix errors first. Leave unrelated warnings alone.

## Inward impact ("I am changing X")

| If you are changing... | Open first | Obvious wrong turn (usually NOT hit) |
|---|---|---|
| Plugins, hotkey, tray, window flags, `capabilities/default.json`, CSP | [app-shell.md](../objects/runtime/app-shell.md), [shared-state.md](../objects/runtime/shared-state.md), [startup-sync.md](../processes/startup-sync.md) | `search.rs`, `converter-registry.md` |
| `Config` fields, defaults, v1→v2 migration, validation bounds | [config.md](../objects/runtime/config.md), [settings-window.md](../objects/ui/settings-window.md), [filters.md](../objects/index-engine/filters.md), [save-and-reindex.md](../processes/save-and-reindex.md) | `database.md` (`SCHEMA_VERSION` is separate) |
| Tauri IPC command signatures or emitted events | [ipc-commands.md](../objects/runtime/ipc-commands.md), [launcher-window.md](../objects/ui/launcher-window.md), [settings-window.md](../objects/ui/settings-window.md) | `paths.md`, `converter-registry.md` |
| `files` or `apps` SQLite columns, collations, `SCHEMA_VERSION`, `BatchTx` | [database.md](../objects/index-engine/database.md), [paths.md](../objects/index-engine/paths.md), [live-watch-and-fallback.md](../processes/live-watch-and-fallback.md), [search-and-open.md](../processes/search-and-open.md) | `config.md` version, `converter-registry.md` |
| Path normalization or root-containment rules | [paths.md](../objects/index-engine/paths.md), [filters.md](../objects/index-engine/filters.md), [config.md](../objects/runtime/config.md), [database.md](../objects/index-engine/database.md) | `converter-registry.md` bare target validation |
| Crawl/reconcile/watcher filtering, hidden checks, `follow_symlinks` | [filters.md](../objects/index-engine/filters.md), [live-watch-and-fallback.md](../processes/live-watch-and-fallback.md), [save-and-reindex.md](../processes/save-and-reindex.md) | `search.rs` ranking, `converter-registry.md` |
| Supported conversion formats or `image_conv.rs` | [converter-registry.md](../objects/index-engine/converter-registry.md), [convert-file.md](../processes/convert-file.md), [launcher-window.md](../objects/ui/launcher-window.md) | `config.md` extension filters, `database.md` |
| Launcher modes, slash commands, drag-out, overlays, `style.css` tokens | [launcher-window.md](../objects/ui/launcher-window.md), [search-and-open.md](../processes/search-and-open.md) | `settings-window.md` state (except duplicated `:root` CSS vars) |
| Settings tabs, dirty tracking, preview, reset/reindex buttons, `settings.css` | [settings-window.md](../objects/ui/settings-window.md), [save-and-reindex.md](../processes/save-and-reindex.md), [config.md](../objects/runtime/config.md) | `search.rs`, `converter-registry.md` |

## Outside consumers (pointing INTO `C:\dev\WayFinder`)

Nothing inside the WayFinder repo references these paths. Update them manually when matching areas change.

| Outside path | Why it lives outside git / what it depends on | Affected cards |
|---|---|---|
| `C:\dev\Project Instructions\` (8 markdown files) | Added in `861a487`, removed from git in `9e1f674`. Owns global rules, 44 decisions, roadmap, manual checklist, and `Updates` branch rule. | [app-shell.md](../objects/runtime/app-shell.md), [config.md](../objects/runtime/config.md), [ipc-commands.md](../objects/runtime/ipc-commands.md), [database.md](../objects/index-engine/database.md), [settings-window.md](../objects/ui/settings-window.md) |
| `C:\dev\urgentfix.md` | Referenced by `Project Instructions/roadmap.md` Phase 5.7c (U0–U6 hardening history). | [database.md](../objects/index-engine/database.md), [paths.md](../objects/index-engine/paths.md), [filters.md](../objects/index-engine/filters.md) |

> Confirm with the owner before assuming this list is complete (check for scheduled tasks, shortcuts, other repos, or CI configs outside `C:\dev`).
