# Context — How to Walk This Map

This file gives global rules, history, and map conventions for WayFinder (`C:\dev\WayFinder`).

> **Intentional override (Invariant 8):** Normally, one fact has one home. This map copies scoped rules and commit history into each folder's `CONTEXT.md`. Reason: an agent can enter one folder, read one `CONTEXT.md`, and know all local rules and history. Master governance stays in `C:\dev\Project Instructions\`.

## Universes

| Universe | Meaning |
|---|---|
| **live** | Active code. Use and cite these items. |
| **leftover** | Still on disk, not on the main path (for example, 6 unused images in `../src-tauri/images/`). Change only when in scope. |
| **ghost** | Present on one side only (for example, `#settings-box`, `open-settings` listener, `index_status` command). Do not build on these. |

## Global rules

- **Keep code simple.** One person maintains this project. Pick the plain option over the clever option.
- **Check the branch first.** Work on `Updates` or `feature/<name>`. Never commit to `main`.
- **Do not commit, push, merge, or delete branches** unless the owner asks. Suggest a one-line commit message instead.
- **Do not add dependencies without asking.** Report size, last release date, and sub-dependency count first.
- **Do not add frameworks or build tools.** Keep the frontend as vanilla HTML, CSS, and JavaScript.
- **Do not use `unwrap()`, `expect()`, or `panic!`** in app code. Return `Result<T, String>`.
- **Write plain-English errors.** State three things: what failed, why it failed, and what the user can try.
- **Do not hardcode user paths or tool paths.** Resolve paths at runtime with `dirs` or environment variables.
- **Do not build shell commands from file names.** Use the `opener` plugin API.
- **Do not modify `src-tauri/target/` or `node_modules/`.** Both folders are generated.
- **Make small, focused edits.** After an edit, tell the owner what changed and where in 2 to 3 lines.

## Cargo rules

- Verify Rust changes with: `cargo check -q --message-format=short`
- Do not run `cargo build` or `tauri build` unless the owner asks.
- Show only the first 40 lines of output:
  `cargo check -q --message-format=short 2>&1 | Select-Object -First 40`
- Run the check once and wait for it to finish. Do not poll repeatedly.
- Fix errors first. Leave unrelated warnings alone.

## Past commits (`git log` on `Updates`)

| Commit | Date | Summary |
|---|---|---|
| `163a46e` | 2026-11-10 | Initial commit (`LICENSE`, `README.md`). |
| `861a487` | 2026-11-10 | Phase 1–5 complete with urgent fixes. Also added `Project Instructions/` inside the repo. |
| `9e1f674` | 2026-11-10 | Phase 5.5 (tray, single-instance, log, autostart). Removed `Project Instructions/` from the repo. |
| `39941ed` | 2026-11-10 | Updated `README.md`. |
| `9daa954` | 2026-11-10 | Updated `README.md`. |
| `a8854fe` | 2026-11-10 | Updated `README.md`. |
| `2b524d0` | 2026-11-11 | Phase 5.6: startup sync gate, loading screen, and `con:` rework. |
| `ef0a315` | 2026-11-11 | Phase 5.7: added `apps.rs` (`#app`) and Start Menu watcher. |
| `9736808` | 2026-11-12 | V2 update / Phase 5.7c + 5.8: `paths.rs`, `BatchTx`, `Filters`, schema v5, single-pass reconcile, `tauri-plugin-drag`. |
| `00522d8` | 2026-11-12 | Merge branch `Updates` into `Updates`. |
| Staged (16 files) | Uncommitted | Config v2 nested schema, `settings.{html,js,css}` window, slash commands, `DESIGN_AUDIT.md`, `DESIGN_NOTES.md`. |

## Map conventions and snapshot

- Use relative links inside `map/`. Verify them with `python -I _tools/links.py`.
- Generate `_index.md` files with `python -I _tools/index.py <folder>`. Never edit `_index.md` by hand.
- All 10 object cards, 5 process cards, and `effects/CONTEXT.md` are `status: verified` (2026-12-31, `Updates @ 00522d8 + 16 staged`).
- `../README.md` has unresolved git merge conflicts. Do not use `README.md` as source of truth.
- Outside companion docs: `C:\dev\Project Instructions\` (8 markdown files) and `C:\dev\urgentfix.md`.
