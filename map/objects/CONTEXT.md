# Objects — Noun Clusters

This folder holds the object cards for WayFinder. Read the cluster `CONTEXT.md` before you edit code in that cluster.

## Clusters

| Cluster | Question it answers | Context | Index |
|---|---|---|---|
| `runtime/` | How does the app start, load config, hold state, and expose IPC? | [runtime/CONTEXT.md](runtime/CONTEXT.md) | [runtime/_index.md](runtime/_index.md) |
| `index-engine/` | How does the app store, normalize, filter, and convert files? | [index-engine/CONTEXT.md](index-engine/CONTEXT.md) | [index-engine/_index.md](index-engine/_index.md) |
| `ui/` | How do the launcher and settings windows render and call Rust? | [ui/CONTEXT.md](ui/CONTEXT.md) | [ui/_index.md](ui/_index.md) |

## Shared rules for all code modules

- Start each source file with a short header comment that states its job.
- Write small functions with one clear job and a plain name.
- Comment the reason for non-obvious code, not what the line already shows.
- Do not ignore a `Result` with `_ =`. Log the error or return it.
- Do not refactor unrelated code in the same change.
- Run `cargo check -q --message-format=short 2>&1 | Select-Object -First 40` once after Rust edits. Do not run `cargo build` or `tauri build` unless asked.

## High-level commit history

| Commit | Date | Clusters changed | What changed |
|---|---|---|---|
| `861a487` | 2026-11-10 | All 3 | Initial Phase 1–5 codebase. |
| `9e1f674` | 2026-11-10 | All 3 | Phase 5.5: tray, single-instance, logging, autostart. |
| `2b524d0` | 2026-11-11 | All 3 | Phase 5.6: startup sync gate, loading screen, `con:` rework. |
| `ef0a315` | 2026-11-11 | All 3 | Phase 5.7: `apps.rs` (`#app`), Start Menu watcher. |
| `9736808` | 2026-11-12 | All 3 | Phase 5.7c + 5.8: `paths.rs`, schema v5, `Filters`, `BatchTx`, drag-out. |
| Staged | Uncommitted | All 3 | Config v2 nested schema, `settings` window, slash commands, reindex/rebuild IPC. |
