# WayFinder System Map

Walkable catalog of WayFinder (`C:\dev\WayFinder`): its nouns, movements, and change impact.
Source code in `../` is the source of truth; this map cites it and never duplicates it.

> Status: **Complete (Slices 1–5 verified on 2026-12-31, `Updates @ 00522d8 + 16 staged`)**.

## Where to go

| Task | Open |
|---|---|
| How to walk this map, universes, outside docs | [CONTEXT.md](CONTEXT.md) |
| Node types, frontmatter, naming rules | [_meta/schema.md](_meta/schema.md) |
| Object cluster index (nouns) | [objects/CONTEXT.md](objects/CONTEXT.md) |
| Shell, config, shared state, IPC commands | [objects/runtime/_index.md](objects/runtime/_index.md) |
| SQLite DB, path normalizer, filters, converter | [objects/index-engine/_index.md](objects/index-engine/_index.md) |
| Launcher window & Settings window | [objects/ui/_index.md](objects/ui/_index.md) |
| Runtime movements (verbs) | [processes/_index.md](processes/_index.md) |
| Change impact & outside consumers ("changing X hits...") | [effects/CONTEXT.md](effects/CONTEXT.md) |
| Regenerate indexes / verify links | `_tools/index.py`, `_tools/links.py` |

## Name collisions

| Product / doc word | Actual code / file name | Note |
|---|---|---|
| Settings window | `settings` WebviewWindow (`../frontend/settings.html`, `open_settings_window`) | Live editable 4-tab window. |
| Settings modal | `#settings-box` (`../frontend/index.html`), `openSettings()`, `open-settings` listener | **Ghost** leftover from v1 read-only modal. |
| Command prefix (`fil:`, `fol:`, `app:`, `con:`, `bow:`, `sys:`) | Chip label (`#fil`, `#fol`, ...) in `COMMANDS` (`../frontend/script.js`) | Settings nav tags also use `#` (`#anim`, `#craw`, `#gen`, `#info`). |
| Web search | `bow:` (`searchWeb`, DuckDuckGo) | Opens default browser via `open_url`. |
| App data folder | `%APPDATA%\com.wayfinder.app\` (`../src-tauri/tauri.conf.json`) | Stale comment in `config.rs:4` says `%APPDATA%\WayFinder\`. |
| `Reindex` vs `Rebuild` | `reindex_crawler` vs `rebuild_index` (`../src-tauri/src/main.rs`) | Reindex reconciles in place; Rebuild wipes `files` and re-crawls. |
| Crawler `roots` | `config.crawler.roots` (Config v2) | Legacy v1 flat field was `index_roots`. |
