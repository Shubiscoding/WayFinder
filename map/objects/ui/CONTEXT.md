# UI — Context, Rules, and History

Read this file before you edit `frontend/index.html`, `frontend/script.js`, `frontend/style.css`, `frontend/settings.html`, `frontend/settings.js`, `frontend/settings.css`, or `vite.config.mjs`.

## Cards in this cluster

See [\_index.md](_index.md): `launcher-window`, `settings-window`.

## Rules

- Keep the frontend as vanilla HTML, CSS, and JavaScript. Do not add a UI framework or build tool.
- Load pixel fonts (`Silkscreen`, `VT323`) from `frontend/fonts/` only. Reason: the app must work offline.
- Build DOM nodes with `el()` and `textContent`. Do not insert untrusted text with `innerHTML`. Reason: file names are untrusted.
- Never call `window.open` for web links. Call `open_url` through Tauri. Reason: `window.open` does nothing inside the webview.
- Keep colors as CSS variables in `:root`. Do not hardcode colors elsewhere. Reason: themes depend on variables.
- Keep `html { background: rgba(0,0,0,0.01) }` on `index.html`. Reason: fully transparent WebView2 pixels pass clicks to windows behind the app.
- Animate `.launcher` with `scaleX`, never `clip-path`. Reason: `clip-path` clips the `.menu` dropdown.
- Hide scrollbars everywhere (`scrollbar-width: none` and `::-webkit-scrollbar { display: none }`).
- Debounce search typing by 80 ms and drop old responses with `searchTicket`.
- Keep keyboard controls consistent: `↑`/`↓` move, `Enter` runs, `Tab` switches mode (or jumps fields in `con:`), `Alt+↓` opens chip menu, `Esc` clears then hides.
- Show failures in `showError()` (modal error box) or Settings feedback text. Put small non-error notices in the footer status line.
- Respect `prefers-reduced-motion`. Do **not** mutate saved user config draft state when reduced motion matches.
- Add new prefix commands as one entry in `COMMANDS` (`script.js`). Keep global slash commands (`/settings`, `/quit`) separate.
- Preserve element IDs and classes listed in `DESIGN_AUDIT.md` when restyling Settings or Launcher.

## Key decisions (`C:\dev\Project Instructions\decisions.md`)

- **#1–#3** Tauri + vanilla JS, 3-letter prefixes, `#bow` stays in JS via `open_url`.
- **#20, #22** *(partially superseded by #42)* 80 ms debounce + ticket guard; 5 suggestions and no scrollbars.
- **#25, #26** Near-invisible `html` background; `scaleX` instead of `clip-path`.
- **#35** *(superseded by #43)* Old read-only `#settings-box` modal.
- **#36, #39** `con:` two-field suggestion picker; drag-out copy on `#fil`/`#fol` rows only.
- **#43, #44** Dedicated 4-tab `settings` window; slash commands `/settings` and `/quit`.

## Past commits touching `ui/`

| Commit | Date | Files | Change |
|---|---|---|---|
| `861a487` | 2026-11-10 | `index.html`, `script.js`, `style.css`, `fonts/*`, `vite.config.mjs` | Initial launcher UI, pixel fonts, error box, commands. |
| `9e1f674` | 2026-11-10 | `index.html`, `script.js`, `style.css` | Phase 5.5: `#sys` mode and read-only `#settings-box` modal. |
| `2b524d0` | 2026-11-11 | `index.html`, `script.js`, `style.css` | Phase 5.6: loading screen overlay, sync progress bar/ETA, `con:` picker UI. |
| `ef0a315` | 2026-11-11 | `script.js` | Phase 5.7: added `#app` mode (`searchApps`, `launchApp`). |
| `9736808` | 2026-11-12 | `script.js`, `style.css` | Phase 5.8: drag-out copy (`startDrag`, 5 px threshold, `DragActive`). |
| Staged | Uncommitted | `script.js`, `style.css`, `settings.{html,js,css}`, `vite.config.mjs` | Dedicated Settings window, multi-entry Vite build, Config v2 animations, slash commands. |

## Known bugs in this cluster

- `maxResults` defaults to `8` (`script.js:106`), but Rust caps search results at `5`.
- `script.js:1239` references `Settings (Ctrl+,)`, which is not implemented.
- `settings.js:680` mutates `draftConfig.animations.enabled = false` under `prefers-reduced-motion`, marking Settings dirty on open.
- `settings.js:648` lets `Reset section` run on `#about`, which wipes all config sections in Rust.
- `settings.js:464`, `555` clear the reindex bar before background threads finish; `loadAboutStats()` runs too early.
- `hotkeyRestartBadge` (`settings.js:170`) shows `Restart recommended`, though hotkeys re-register live.
- `#settings-box` modal, `openSettings()`, and `open-settings` listener are orphaned ghost code.
- `initSync()` (`script.js:1192`) can push a duplicate `'sync'` loading entry if `sync-progress` arrives first.
- `settings.js:293, 333` use `innerHTML` with static strings only (safe, but inconsistent with the `el()` rule).
