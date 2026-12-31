# Runtime — Context, Rules, and History

Read this file before you edit `src-tauri/src/main.rs`, `src-tauri/src/config.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, or `src-tauri/Cargo.toml`.

## Cards in this cluster

See [\_index.md](_index.md): `app-shell`, `config`, `shared-state`, `ipc-commands`.

## Rules

- Mark every disk or database Tauri command as `#[tauri::command(async)]`. Reason: a plain command runs on the UI thread and freezes the window.
- Register `tauri-plugin-single-instance` first in `main()`. Reason: a second launch must focus the first window and never start a second watcher.
- Keep `main` window at `720 × 560`, `transparent: true`, `shadow: false`. Reason: a full-screen transparent overlay wastes GPU memory, and `shadow: true` draws a white border on Windows.
- Keep `settings` window hiding on close (`prevent_close` → `hide()`). Reason: reopening Settings stays instant.
- Require `ensure_indexed` inside `open_path` and `check_drag_path`. Reason: untrusted text must never open or drag files outside the index.
- Accept only row `id` in `launch_app`. Never accept a raw path from JavaScript.
- Allow only `http://` and `https://` in `open_url`.
- Keep `open_config` as the only command that bypasses index membership. Reason: users must be able to open `config.json` even if the index fails.
- Keep `HideOnBlur` and `DragActive` lock-free (`AtomicBool`). Reason: `Focused(false)` runs on the main thread.
- Keep `LastShown` at 150 ms. Reason: some Windows builds send a false blur event right after `window.show()`.
- Keep all Config v2 fields inside `crawler`, `animations`, or `general`. Route updates through `config::apply_patch` and atomic save (`config.json.tmp` → `rename`).
- Review `capabilities/default.json` every time you add or change a plugin.
- Never hardcode `%APPDATA%\WayFinder\`. Use Tauri's `app_data_dir()` (`%APPDATA%\com.wayfinder.app\`).
- Run `cargo check -q --message-format=short 2>&1 | Select-Object -First 40` once after Rust edits. Do not run `cargo build` or `tauri build` unless asked.

## Key decisions (`C:\dev\Project Instructions\decisions.md`)

- **#1** Tauri v2 + vanilla JS.
- **#10** *(superseded by #43)* Separate settings program plan.
- **#16, #17** Own DB connection for crawler; async commands for disk/DB.
- **#21** Never open files through `cmd` or a shell string.
- **#24** Hide on blur with 150 ms guard, not a full-screen overlay.
- **#31–#33** Unified `show_launcher`, `tauri-plugin-log`, single-instance first.
- **#34, #35** *(updated/superseded by #42, #43)* Autostart 30 s wait; old read-only modal.
- **#39** `tauri-plugin-drag` + `check_drag_path` + `DragActive`.
- **#42–#44** Config v2 nested schema, in-app Settings window, slash commands.

## Past commits touching `runtime/`

| Commit | Date | Files | Change |
|---|---|---|---|
| `861a487` | 2026-11-10 | `main.rs`, `config.rs`, `tauri.conf.json`, `Cargo.toml`, `default.json` | Initial Tauri shell, hotkey, config v1, opener. |
| `9e1f674` | 2026-11-10 | `main.rs`, `config.rs`, `Cargo.toml` | Phase 5.5: tray, `quit_app`, single-instance, log, autostart, `show_launcher`. |
| `2b524d0` | 2026-11-11 | `main.rs`, `config.rs` | Phase 5.6: `SyncState`, `sync_status`, startup sync gate, `convert_file` rework. |
| `ef0a315` | 2026-11-11 | `main.rs` | Phase 5.7: added `search_apps` and `launch_app`. |
| `9736808` | 2026-11-12 | `main.rs`, `config.rs`, `Cargo.toml`, `default.json` | Phase 5.7c + 5.8: `check_drag_path`, `set_drag_active`, `DragActive`, `HideOnBlur` updates. |
| Staged | Uncommitted | `main.rs`, `config.rs`, `tauri.conf.json`, `default.json`, `capabilities.json` | Config v2, `settings` window, `set_config`, `reset_config`, `open_settings_window`, `get_index_stats`, `reindex_crawler`, `rebuild_index`, `pick_folder`, `ActiveIndexPolicy`, `ReindexingGuard`. |

## Known bugs in this cluster

- `reset_config` (`main.rs:578`) wipes all sections when `section` is `"about"`.
- `prune_filtered_extensions` (`main.rs:880`) omits `COLLATE NOCASE` for `include_extensions`.
- `validate_bounds` (`config.rs:225`) does not reject `max_depth: Some(0)`, bad `fallback_interval_secs`, or bad `animations.easing`.
- `apply_and_save_config` (`main.rs:455`) skips hotkey retry if the saved string is unchanged.
- `security.csp` is `null` in `tauri.conf.json`.
- `index_status` (`main.rs:269`) is unused ghost code.
