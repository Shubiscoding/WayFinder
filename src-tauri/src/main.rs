// main.rs — Tauri entry point for WayFinder.
//
// Responsibilities:
//  • Load user config (config.json in the app-data dir).
//  • Register plugins (opener, global-shortcut) and the hotkey from config.
//  • Open (or create) the SQLite database in the app-data directory.
//  • On first run, spawn the file-system crawler on a background thread.
//  • Expose Tauri commands that the frontend calls with `invoke`.
//
// Threading rule: any command that touches the disk or the database uses
// #[tauri::command(async)] so it runs OFF the main (UI) thread. A plain
// command runs on the main thread and freezes the window while it works.

mod config;
mod converter;
mod search_engine;

use config::Config;
use search_engine::{crawler, database, reconcile, search, watcher};

use rusqlite::Connection;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;

// ---------------------------------------------------------------------------
// Shared state
// ---------------------------------------------------------------------------

/// Guard used by hide-on-blur: ignores blur events fired within 150 ms of show.
struct LastShown(Arc<Mutex<Instant>>);

/// True while a native drag-out operation is active so hide-on-blur does not
/// hide the launcher window (which would cancel the OS drag).
struct DragActive(Arc<AtomicBool>);

/// Signals the 30-second `--autostart` login delay to exit immediately when a
/// manual reindex or rebuild is triggered.
#[derive(Clone)]
pub struct StartupWaitCancel(pub Arc<(Mutex<bool>, Condvar)>);

fn cancel_startup_wait(cancel: &StartupWaitCancel) {
    let (lock, cvar) = &*cancel.0;
    if let Ok(mut cancelled) = lock.lock() {
        *cancelled = true;
        cvar.notify_all();
    }
}

fn emit_logged<S: serde::Serialize + Clone>(app: &tauri::AppHandle, event: &str, payload: S) {
    if let Err(e) = app.emit(event, payload) {
        log::warn!("[main] Failed to emit event '{event}': {e}");
    }
}

fn current_max_results(config: &State<'_, AppConfig>) -> usize {
    config
        .0
        .lock()
        .map(|cfg| cfg.general.max_results)
        .unwrap_or(8)
}

/// Single unified launcher activation path.
/// Records last_shown timestamp, unhides window, requests OS focus, and notifies frontend.
pub fn show_launcher(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<LastShown>() {
        match state.0.lock() {
            Ok(mut t) => *t = Instant::now(),
            Err(e) => log::warn!("[main] Could not update LastShown timestamp: {e}"),
        }
    }
    if let Some(window) = app.get_webview_window("main") {
        if let Err(e) = window.show() {
            log::warn!("[main] Could not show launcher window: {e}");
        }
        if let Err(e) = window.set_focus() {
            log::warn!("[main] Could not focus launcher window: {e}");
        }
        emit_logged(app, "launcher-shown", ());
    }
}

// ---------------------------------------------------------------------------
// Shared state
// ---------------------------------------------------------------------------

/// The connection used by searches. The crawler has its own connection.
struct Db(Mutex<Connection>);

/// Loaded config, available to commands that need it later.
pub struct AppConfig(pub Arc<Mutex<Config>>);

/// Set to true when the first crawl (or startup reconcile) has finished.
struct CrawlDone(Arc<AtomicBool>);

/// Holds the running WatcherHandle (if watcher is enabled and running).
#[derive(Clone)]
pub struct WatcherState(pub Arc<Mutex<Option<watcher::WatcherHandle>>>);

/// Holds the running periodic fallback handle so it can be restarted when crawler settings change.
#[derive(Clone)]
pub struct FallbackState(pub Arc<Mutex<Option<reconcile::FallbackHandle>>>);

/// Active index policy currently reflected in the database / monitors.
#[derive(Clone)]
pub struct IndexPolicy {
    pub roots: Vec<std::path::PathBuf>,
    pub filters: crawler::Filters,
    pub fallback_interval_secs: u64,
    pub watcher_enabled: bool,
}

impl IndexPolicy {
    fn from_config(cfg: &Config) -> Self {
        Self {
            roots: config::resolved_roots(cfg),
            filters: crawler::Filters::from_config(cfg),
            fallback_interval_secs: cfg.crawler.fallback_interval_secs,
            watcher_enabled: cfg.crawler.watcher_enabled,
        }
    }
}

#[derive(Clone)]
pub struct ActiveIndexPolicy(pub Arc<Mutex<IndexPolicy>>);

/// Atomic mirror of `general.hide_on_blur` read lock-free by the main-thread blur handler.
#[derive(Clone)]
pub struct HideOnBlur(pub Arc<AtomicBool>);

/// Prevents concurrent crawl / reconcile runs.
#[derive(Clone)]
pub struct ReindexingGuard(pub Arc<AtomicBool>);

struct ReindexScopeGuard(Arc<AtomicBool>);
impl Drop for ReindexScopeGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SyncPhase {
    Waiting,
    Crawling,
    Reconciling,
    Ready,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SyncStatus {
    pub phase: SyncPhase,
    pub processed: u64,
    pub total: Option<u64>,
    pub elapsed_ms: u64,
    pub wait_remaining_s: Option<u32>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct SyncCompleteEvent {
    pub elapsed_ms: u64,
    pub error: Option<String>,
}

pub struct SyncStateInner {
    pub phase: SyncPhase,
    pub processed: u64,
    pub total: Option<u64>,
    pub started_at: Option<Instant>,
    pub wait_remaining_s: Option<u32>,
}

#[derive(Clone)]
pub struct SyncState(pub Arc<Mutex<SyncStateInner>>);

/// A one-shot message the frontend shows in the error box at startup.
struct StartupWarning(Mutex<Option<String>>);

// ---------------------------------------------------------------------------
// Tauri commands (called from JS with `invoke`)
// ---------------------------------------------------------------------------

/// Returns a snapshot of the current startup sync progress / state (Phase 5.6).
#[tauri::command(async)]
fn sync_status(sync: State<'_, SyncState>) -> Result<SyncStatus, String> {
    let state = sync
        .0
        .lock()
        .map_err(|e| format!("Could not read sync state: {e}"))?;
    let elapsed_ms = state
        .started_at
        .map(|t| t.elapsed().as_millis() as u64)
        .unwrap_or(0);
    Ok(SyncStatus {
        phase: state.phase,
        processed: state.processed,
        total: state.total,
        elapsed_ms,
        wait_remaining_s: state.wait_remaining_s,
    })
}

/// Search for files matching `query`. Returns up to `general.max_results` ranked results.
#[tauri::command(async)]
fn search_files(
    query: String,
    db: State<'_, Db>,
    config: State<'_, AppConfig>,
) -> Result<Vec<search::SearchHit>, String> {
    let max_results = current_max_results(&config);
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    search::search_files(&conn, &query, max_results)
}

/// Search for folders matching `query`. Returns up to `general.max_results` ranked results.
#[tauri::command(async)]
fn search_folders(
    query: String,
    db: State<'_, Db>,
    config: State<'_, AppConfig>,
) -> Result<Vec<search::SearchHit>, String> {
    let max_results = current_max_results(&config);
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    search::search_folders(&conn, &query, max_results)
}

/// Search for installed desktop applications matching `query`. Returns up to `general.max_results` ranked results.
#[tauri::command(async)]
fn search_apps(
    query: String,
    db: State<'_, Db>,
    config: State<'_, AppConfig>,
) -> Result<Vec<search_engine::apps::AppHit>, String> {
    let max_results = current_max_results(&config);
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    search_engine::apps::search_apps(&conn, &query, max_results)
}

/// Launch an installed desktop application by its ID.
/// Looks up the path in the database, verifies existence, opens via ShellExecuteW,
/// records usage count for ranking, and hides the launcher window.
#[tauri::command(async)]
fn launch_app(
    id: i64,
    app: tauri::AppHandle,
    db: State<'_, Db>,
) -> Result<(), String> {
    let (name, path) = {
        let conn = db
            .0
            .lock()
            .map_err(|e| format!("The file index is busy, try again: {e}"))?;
        search_engine::apps::prepare_launch(&conn, id)?
    };

    app.opener()
        .open_path(path.clone(), None::<&str>)
        .map_err(|e| {
            format!(
                "Windows could not launch \"{name}\": {e}. Check that the shortcut target still exists."
            )
        })?;

    // Record usage count for future ranking
    match db.0.lock() {
        Ok(conn) => {
            if let Err(e) = search_engine::apps::record_app_usage(&conn, id) {
                log::warn!("[main] Could not record app usage for id {id}: {e}");
            }
        }
        Err(e) => log::warn!("[main] Could not lock DB to record app usage for id {id}: {e}"),
    }

    // Hide the launcher window after a successful launch
    if let Some(w) = app.get_webview_window("main")
        && let Err(e) = w.hide()
    {
        log::warn!("[main] Could not hide launcher window after launching app: {e}");
    }

    Ok(())
}

#[tauri::command]
fn take_startup_warning(w: State<'_, StartupWarning>) -> Option<String> {
    w.0.lock().ok().and_then(|mut g| g.take())
}

const LAUNCHER_WIDTH_LOGICAL: f64 = 640.0;
const LAUNCHER_MAX_HEIGHT_LOGICAL: f64 = 560.0;
const LAUNCHER_MIN_HEIGHT_LOGICAL: f64 = 40.0;
const LAUNCHER_TOP_OFFSET_LOGICAL: f64 = 101.0; // old padding-top: 18vh inside 560px

/// Clamp launcher window height to sane logical bounds.
fn clamp_launcher_height(height: f64) -> Result<f64, String> {
    if !height.is_finite() {
        return Err("Invalid launcher height".to_string());
    }
    Ok(height.clamp(LAUNCHER_MIN_HEIGHT_LOGICAL, LAUNCHER_MAX_HEIGHT_LOGICAL))
}

/// Resize the launcher OS window to match its visible panel height so clicks
/// outside the panel reach the window behind instead of being swallowed.
#[tauri::command]
fn resize_launcher(window: tauri::WebviewWindow, height: f64) -> Result<(), String> {
    if window.label() != "main" {
        return Ok(());
    }
    let clamped = clamp_launcher_height(height)?;
    window
        .set_size(tauri::LogicalSize::new(LAUNCHER_WIDTH_LOGICAL, clamped))
        .map_err(|e| format!("Could not resize launcher window: {e}"))
}

/// Hide the launcher window (Escape or click outside). The global hotkey
/// shows it again.
#[tauri::command]
fn hide_window(window: tauri::WebviewWindow) -> Result<(), String> {
    window
        .hide()
        .map_err(|e| format!("Could not hide the launcher window: {e}"))
}

const DRAG_ICON_BYTES: &[u8] = include_bytes!("../icons/32x32.png");

#[derive(serde::Serialize)]
struct DragCheck {
    path: String,
    icon: &'static [u8],
}

/// Ensure `path` is present in `conn` before opening or dragging it.
fn ensure_indexed_conn(conn: &Connection, path: &str, action: &str) -> Result<(), String> {
    if !search_engine::database::is_indexed(conn, path) {
        return Err(format!(
            "\"{path}\" is not in the file index, so WayFinder will not {action} it."
        ));
    }
    Ok(())
}

/// Ensure `path` is present in the SQLite index before opening or dragging it.
fn ensure_indexed(db: &State<'_, Db>, path: &str, action: &str) -> Result<(), String> {
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    ensure_indexed_conn(&conn, path, action)
}

/// Verify that `path` still exists on disk before starting a drag.
fn verify_drag_path_on_disk(path: &str) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "WayFinder could not drag \"{path}\" because the item no longer exists on disk. Search again to refresh your results."
        )),
        Err(e) => {
            log::warn!("[drag] Could not access \"{path}\": {e}");
            Err(format!(
                "WayFinder could not access \"{path}\" to start a drag. Check that you have permission to read it and that the drive is available."
            ))
        }
    }
}

/// Open a file or folder with its default app (same as double-clicking it).
///
/// SECURITY: only opens paths verified to exist in the SQLite index, preventing
/// injected strings from opening arbitrary files, and hands the path to Windows
/// ShellExecuteW without shell text parsing.
#[tauri::command(async)]
fn open_path(app: tauri::AppHandle, db: State<'_, Db>, path: String) -> Result<(), String> {
    ensure_indexed(&db, &path, "open")?;

    app.opener()
        .open_path(path.clone(), None::<&str>)
        .map_err(|e| {
            format!(
                "Windows could not open \"{path}\": {e}. \
                 Check that it still exists and that you can open it."
            )
        })
}

/// Verify that `path` is indexed and still exists on disk before starting an
/// OS drag-out copy operation, and supply the embedded preview icon bytes.
#[tauri::command(async)]
fn check_drag_path(db: State<'_, Db>, path: String) -> Result<DragCheck, String> {
    ensure_indexed(&db, &path, "drag")?;
    verify_drag_path_on_disk(&path)?;
    Ok(DragCheck {
        path,
        icon: DRAG_ICON_BYTES,
    })
}

/// Track whether a native OS drag operation is active so `hide_on_blur` does not
/// hide the launcher mid-drag. When ending a cancelled drag (`refocus = true`),
/// refreshes the blur grace timer and restores focus so the launcher stays open.
#[tauri::command]
fn set_drag_active(
    active: bool,
    refocus: Option<bool>,
    drag_active: State<'_, DragActive>,
    last_shown: State<'_, LastShown>,
    app: tauri::AppHandle,
) {
    drag_active.0.store(active, Ordering::Release);
    if !active && refocus.unwrap_or(false) {
        if let Ok(mut t) = last_shown.0.lock() {
            *t = Instant::now();
        }
        if let Some(window) = app.get_webview_window("main")
            && let Err(e) = window.set_focus()
        {
            log::warn!("[main] Could not refocus launcher window after drag: {e}");
        }
    }
}

#[tauri::command]
fn open_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web addresses (http/https) can be opened.".to_string());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("Could not open your web browser: {e}"))
}

/// Search for files matching `query` whose extensions can be converted.
#[tauri::command(async)]
fn search_convertible(
    query: String,
    db: State<'_, Db>,
    config: State<'_, AppConfig>,
) -> Result<Vec<search::SearchHit>, String> {
    let max_results = current_max_results(&config);
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    let allowed = converter::registry::supported_source_extensions();
    search::search_convertible(&conn, &query, &allowed, max_results)
}

/// Supported target extensions for a given source extension.
#[tauri::command]
fn conversion_targets(ext: String) -> Vec<String> {
    converter::registry::conversion_targets(&ext)
        .into_iter()
        .map(|s| s.to_string())
        .collect()
}

/// Convert a file from one format to another using the converter registry (Phase 4 / con: rework).
///
/// Runs off the UI thread without holding the database lock.
#[tauri::command(async)]
fn convert_file(
    source_path: String,
    target_name: String,
) -> Result<converter::ConversionResult, String> {
    converter::convert_file(&source_path, &target_name)
}

/// Terminate the application process cleanly, closing all windows and child processes.
#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

/// Return the current configuration.
#[tauri::command(async)]
fn get_config(config: State<'_, AppConfig>) -> Result<Config, String> {
    let cfg = config
        .0
        .lock()
        .map_err(|e| format!("Could not read configuration: {e}"))?;
    Ok(cfg.clone())
}

/// Validate hotkey replacement, atomically persist `updated` to disk BEFORE updating shared state,
/// synchronize OS autostart, and emit `config-changed`.
fn apply_and_save_config(
    app: &tauri::AppHandle,
    data_dir: &std::path::Path,
    cfg_lock: &mut Config,
    mut updated: Config,
) -> Result<Config, String> {
    let old_cfg = cfg_lock.clone();
    let mut autostart_warning: Option<String> = None;

    if old_cfg.general.autostart != updated.general.autostart {
        let autostart_mgr = app.autolaunch();
        let os_res = if updated.general.autostart {
            autostart_mgr.enable()
        } else {
            autostart_mgr.disable()
        };
        if let Err(e) = os_res {
            let action = if updated.general.autostart { "enable" } else { "disable" };
            let msg = format!(
                "Other settings were saved, but Windows could not {action} launch at startup: {e}. \
                 The startup setting was kept at its previous value."
            );
            log::warn!("[main] {msg}");
            updated.general.autostart = old_cfg.general.autostart;
            autostart_warning = Some(msg);
        } else if updated.general.autostart {
            log::info!("[main] Autostart enabled via settings.");
        } else {
            log::info!("[main] Autostart disabled via settings.");
        }
    }

    if old_cfg.general.hotkey != updated.general.hotkey {
        let new_str = updated.general.hotkey.trim();
        if new_str.is_empty() {
            return Err("Global hotkey cannot be empty.".to_string());
        }
        let new_shortcut: Shortcut = new_str
            .parse()
            .map_err(|e| format!("Invalid hotkey \"{new_str}\": {e}"))?;
        let old_shortcut_opt = old_cfg.general.hotkey.trim().parse::<Shortcut>().ok();
        let same_binding = old_shortcut_opt.as_ref() == Some(&new_shortcut);

        if same_binding {
            if !app.global_shortcut().is_registered(new_shortcut) {
                app.global_shortcut().register(new_shortcut).map_err(|e| {
                    format!(
                        "Could not register hotkey \"{new_str}\": {e}. Another program may be using it."
                    )
                })?;
            }
            config::save(data_dir, &updated)?;
        } else {
            let old_was_registered = old_shortcut_opt
                .as_ref()
                .is_some_and(|s| app.global_shortcut().is_registered(*s));

            app.global_shortcut().register(new_shortcut).map_err(|e| {
                format!(
                    "Could not register hotkey \"{new_str}\": {e}. Your previous hotkey \"{}\" remains active.",
                    old_cfg.general.hotkey
                )
            })?;

            if let Err(save_err) = config::save(data_dir, &updated) {
                if let Err(unreg_err) = app.global_shortcut().unregister(new_shortcut) {
                    log::warn!("[main] Could not roll back hotkey '{new_str}': {unreg_err}");
                }
                return Err(save_err);
            }

            if old_was_registered
                && let Some(old_sc) = old_shortcut_opt
                && let Err(unreg_err) = app.global_shortcut().unregister(old_sc)
            {
                log::warn!("[main] Could not unregister previous hotkey: {unreg_err}");
            }
            log::info!("[main] Registered updated hotkey '{new_str}'");
        }
    } else {
        config::save(data_dir, &updated)?;
    }

    *cfg_lock = updated.clone();
    if let Some(hob) = app.try_state::<HideOnBlur>() {
        hob.0.store(updated.general.hide_on_blur, Ordering::Release);
    }
    emit_logged(app, "config-changed", &updated);
    if let Some(warn_msg) = autostart_warning {
        emit_logged(app, "config-warning", warn_msg);
    }
    Ok(updated)
}

/// Apply a patch to the configuration, validate, save atomically, update state, and emit `config-changed`.
#[tauri::command(async)]
fn set_config(
    patch: serde_json::Value,
    app: tauri::AppHandle,
    config: State<'_, AppConfig>,
) -> Result<Config, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not get app data folder: {e}"))?;

    let mut cfg_lock = config
        .0
        .lock()
        .map_err(|e| format!("Could not lock configuration: {e}"))?;

    let updated = config::apply_patch(&cfg_lock, patch)?;
    apply_and_save_config(&app, &data_dir, &mut cfg_lock, updated)
}

/// Reset a configuration section ("crawler", "animations", "general", or all) to defaults,
/// save atomically, update state, and emit `config-changed`.
#[tauri::command(async)]
fn reset_config(
    section: Option<String>,
    app: tauri::AppHandle,
    config: State<'_, AppConfig>,
) -> Result<Config, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not get app data folder: {e}"))?;

    let mut cfg_lock = config
        .0
        .lock()
        .map_err(|e| format!("Could not lock configuration: {e}"))?;

    let mut updated = cfg_lock.clone();
    match section.as_deref() {
        Some("crawler") => updated.crawler = config::CrawlerConfig::default(),
        Some("animations") => updated.animations = config::AnimationsConfig::default(),
        Some("general") => updated.general = config::GeneralConfig::default(),
        None => updated = Config::default(),
        Some(other) => {
            return Err(format!(
                "Cannot reset unknown section \"{other}\". Valid sections are crawler, animations, and general."
            ));
        }
    }
    apply_and_save_config(&app, &data_dir, &mut cfg_lock, updated)
}

/// Open a native folder picker dialog via `tauri-plugin-dialog` and return the chosen path.
#[tauri::command(async)]
fn pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let selected = app
        .dialog()
        .file()
        .set_title("Select folder to index")
        .blocking_pick_folder();
    match selected {
        Some(file_path) => Ok(Some(file_path.to_string())),
        None => Ok(None),
    }
}

/// Open config.json in the user's default text editor.
///
/// Bypasses the search-engine index constraint enforced by `open_path`.
#[tauri::command(async)]
fn open_config(app: tauri::AppHandle) -> Result<(), String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not get app data folder: {e}"))?;
    let path = data_dir.join("config.json");
    let path_str = path.to_string_lossy().to_string();
    app.opener()
        .open_path(path_str.clone(), None::<&str>)
        .map_err(|e| format!("Could not open config file: {e}"))
}

/// Open or focus the dedicated Settings window.
#[tauri::command]
fn open_settings_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("settings") {
        if let Err(e) = win.unminimize() {
            log::warn!("[main] Could not unminimize settings window: {e}");
        }
        if let Err(e) = win.show() {
            log::warn!("[main] Could not show settings window: {e}");
        }
        if let Err(e) = win.set_focus() {
            log::warn!("[main] Could not focus settings window: {e}");
        }
    } else {
        tauri::WebviewWindowBuilder::new(
            &app,
            "settings",
            tauri::WebviewUrl::App("settings.html".into()),
        )
        .title("WayFinder Settings")
        .inner_size(800.0, 600.0)
        .min_inner_size(640.0, 480.0)
        .center()
        .decorations(true)
        .resizable(true)
        .transparent(false)
        .shadow(true)
        .build()
        .map_err(|e| format!("Could not open settings window: {e}"))?;
    }
    Ok(())
}

#[derive(serde::Serialize)]
struct IndexStats {
    entry_count: u64,
    last_sync_time: Option<String>,
    db_size_bytes: u64,
    config_path: String,
}

/// Retrieve database entry counts, file size on disk, and config file path for the About page.
#[tauri::command(async)]
fn get_index_stats(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    sync: State<'_, SyncState>,
) -> Result<IndexStats, String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not get app data folder: {e}"))?;
    let config_path = data_dir.join("config.json").to_string_lossy().to_string();
    let db_path = data_dir.join("index.db");

    let db_size_bytes = std::fs::metadata(&db_path)
        .map(|m| m.len())
        .unwrap_or(0);

    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy: {e}"))?;

    let entry_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM files", [], |r| r.get(0))
        .map_err(|e| format!("Could not count files: {e}"))?;

    let last_sync_time = {
        let st = sync.0.lock().ok();
        st.map(|s| {
            if s.phase == SyncPhase::Ready {
                "Up to date".to_string()
            } else {
                format!("{:?}", s.phase)
            }
        })
    };

    Ok(IndexStats {
        entry_count: entry_count.max(0) as u64,
        last_sync_time,
        db_size_bytes,
        config_path,
    })
}

fn collect_ignore_dirs(app: &tauri::AppHandle, data_dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut ignore_dirs = vec![data_dir.to_path_buf()];
    for extra_dir in [app.path().app_local_data_dir(), app.path().app_log_dir()] {
        if let Ok(dir) = extra_dir
            && !ignore_dirs.iter().any(|existing| existing == &dir)
        {
            ignore_dirs.push(dir);
        }
    }
    ignore_dirs
}

fn stop_monitors(
    watcher_arc: &Arc<Mutex<Option<watcher::WatcherHandle>>>,
    fallback_arc: &Arc<Mutex<Option<reconcile::FallbackHandle>>>,
) {
    if let Ok(mut lock) = watcher_arc.lock()
        && let Some(mut handle) = lock.take()
    {
        handle.stop();
    }
    if let Ok(mut lock) = fallback_arc.lock()
        && let Some(mut handle) = lock.take()
    {
        handle.stop();
    }
}

fn start_monitors(
    db_path: &std::path::Path,
    ignore_dirs: &[std::path::PathBuf],
    policy: &IndexPolicy,
    watcher_arc: &Arc<Mutex<Option<watcher::WatcherHandle>>>,
    fallback_arc: &Arc<Mutex<Option<reconcile::FallbackHandle>>>,
    reindexing_guard: &Arc<AtomicBool>,
) {
    if policy.watcher_enabled {
        let handle = watcher::start_watcher(
            db_path.to_path_buf(),
            policy.roots.clone(),
            ignore_dirs.to_vec(),
            policy.filters.clone(),
        );
        if let Ok(mut lock) = watcher_arc.lock() {
            *lock = Some(handle);
        }
    }
    let fb_handle = reconcile::start_fallback_loop(
        db_path.to_path_buf(),
        policy.roots.clone(),
        policy.filters.clone(),
        policy.fallback_interval_secs,
        Arc::clone(reindexing_guard),
    );
    if let Ok(mut lock) = fallback_arc.lock() {
        *lock = Some(fb_handle);
    }
}

fn restart_monitors_with_active_policy(
    app_h: &tauri::AppHandle,
    active_policy_arc: &Arc<Mutex<IndexPolicy>>,
    watcher_arc: &Arc<Mutex<Option<watcher::WatcherHandle>>>,
    fallback_arc: &Arc<Mutex<Option<reconcile::FallbackHandle>>>,
    reindexing_guard: &Arc<AtomicBool>,
) {
    let Ok(data_dir) = app_h.path().app_data_dir() else {
        log::error!("[monitors] Could not resolve app data dir to restart monitors.");
        return;
    };
    let Ok(policy) = active_policy_arc.lock().map(|p| p.clone()) else {
        log::error!("[monitors] Could not lock active policy to restart monitors.");
        return;
    };
    let db_path = data_dir.join("index.db");
    let ignore_dirs = collect_ignore_dirs(app_h, &data_dir);
    start_monitors(
        &db_path,
        &ignore_dirs,
        &policy,
        watcher_arc,
        fallback_arc,
        reindexing_guard,
    );
}

struct WorkerSyncContext {
    db_path: std::path::PathBuf,
    new_policy: IndexPolicy,
    ignore_dirs: Vec<std::path::PathBuf>,
}

fn load_worker_context(
    app_h: &tauri::AppHandle,
    config_arc: &Arc<Mutex<Config>>,
) -> Result<WorkerSyncContext, String> {
    let cfg = config_arc
        .lock()
        .map(|c| c.clone())
        .map_err(|e| format!("Could not read configuration: {e}"))?;
    let data_dir = app_h
        .path()
        .app_data_dir()
        .map_err(|e| format!("Could not get app data folder: {e}"))?;
    let db_path = data_dir.join("index.db");
    let new_policy = IndexPolicy::from_config(&cfg);
    let ignore_dirs = collect_ignore_dirs(app_h, &data_dir);
    Ok(WorkerSyncContext {
        db_path,
        new_policy,
        ignore_dirs,
    })
}

fn make_sync_progress_cb(
    app_h: tauri::AppHandle,
    sync_arc: Arc<Mutex<SyncStateInner>>,
    sync_start: Instant,
    phase: SyncPhase,
    emit_index_progress: bool,
) -> impl FnMut(u64, Option<u64>) {
    let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_millis(300)));
    move |processed, total| {
        let now = Instant::now();
        let should_emit = match last_emit.lock() {
            Ok(mut le) => {
                if now.duration_since(*le) >= Duration::from_millis(250) {
                    *le = now;
                    true
                } else {
                    false
                }
            }
            Err(_) => false,
        };
        if !should_emit {
            return;
        }
        let elapsed_ms = sync_start.elapsed().as_millis() as u64;
        if let Ok(mut st) = sync_arc.lock() {
            st.processed = processed;
            st.total = total;
        }
        emit_logged(
            &app_h,
            "sync-progress",
            SyncStatus {
                phase,
                processed,
                total,
                elapsed_ms,
                wait_remaining_s: None,
            },
        );
        if emit_index_progress {
            emit_logged(
                &app_h,
                "index-progress",
                serde_json::json!({
                    "scanned": processed,
                    "total": total,
                }),
            );
        }
    }
}

fn prune_filtered_extensions(
    db_path: &std::path::Path,
    filters: &crawler::Filters,
) -> Result<(), String> {
    if filters.exclude_extensions.is_empty() && filters.include_extensions.is_empty() {
        return Ok(());
    }
    let mut conn = database::open(db_path).map_err(|e| {
        let msg = format!("Could not open database to prune filtered extensions: {e}");
        log::error!("[prune] {msg}");
        msg
    })?;
    let tx = conn.transaction().map_err(|e| {
        let msg = format!("Could not start transaction to prune filtered extensions: {e}");
        log::error!("[prune] {msg}");
        msg
    })?;
    for ext in &filters.exclude_extensions {
        if let Err(e) = tx.execute(
            "DELETE FROM files WHERE extension = ?1 COLLATE NOCASE AND is_dir = 0;",
            [ext],
        ) {
            let msg = format!("Could not prune excluded extension '.{ext}': {e}");
            log::error!("[prune] {msg}");
            return Err(msg);
        }
    }
    if !filters.include_extensions.is_empty() {
        let placeholders = filters
            .include_extensions
            .iter()
            .enumerate()
            .map(|(i, _)| format!("?{}", i + 1))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "DELETE FROM files WHERE is_dir = 0 AND (extension IS NULL OR extension NOT IN ({}));",
            placeholders
        );
        let params: Vec<&dyn rusqlite::ToSql> = filters
            .include_extensions
            .iter()
            .map(|s| s as &dyn rusqlite::ToSql)
            .collect();
        if let Err(e) = tx.execute(&sql, params.as_slice()) {
            let msg = format!("Could not prune files outside include_extensions: {e}");
            log::error!("[prune] {msg}");
            return Err(msg);
        }
    }
    tx.commit().map_err(|e| {
        let msg = format!("Could not commit extension pruning transaction: {e}");
        log::error!("[prune] {msg}");
        msg
    })
}

#[derive(Clone, Copy)]
enum SyncJobKind {
    Reindex,
    Rebuild,
}

fn finish_sync_job(
    app_h: &tauri::AppHandle,
    sync_arc: &Arc<Mutex<SyncStateInner>>,
    done_arc: &Arc<AtomicBool>,
    elapsed_ms: u64,
    error: Option<String>,
) {
    if let Ok(mut st) = sync_arc.lock() {
        st.phase = SyncPhase::Ready;
    }
    done_arc.store(true, Ordering::Release);
    emit_logged(app_h, "sync-complete", SyncCompleteEvent { elapsed_ms, error });
}

fn emit_sync_start(
    app_h: &tauri::AppHandle,
    sync_arc: &Arc<Mutex<SyncStateInner>>,
    phase: SyncPhase,
    total: Option<u64>,
    sync_start: Instant,
) {
    if let Ok(mut st) = sync_arc.lock() {
        st.phase = phase;
        st.started_at = Some(sync_start);
        st.wait_remaining_s = None;
        st.processed = 0;
        st.total = total;
    }
    emit_logged(
        app_h,
        "sync-progress",
        SyncStatus {
            phase,
            processed: 0,
            total,
            elapsed_ms: 0,
            wait_remaining_s: None,
        },
    );
    emit_logged(
        app_h,
        "index-progress",
        serde_json::json!({
            "scanned": 0,
            "total": total,
        }),
    );
}

#[allow(clippy::too_many_arguments)]
fn spawn_sync_job(
    kind: SyncJobKind,
    app: tauri::AppHandle,
    config: State<'_, AppConfig>,
    watcher_state: State<'_, WatcherState>,
    fallback_state: State<'_, FallbackState>,
    active_policy: State<'_, ActiveIndexPolicy>,
    reindexing_guard: State<'_, ReindexingGuard>,
    sync_state: State<'_, SyncState>,
    crawl_done: State<'_, CrawlDone>,
    wait_cancel: State<'_, StartupWaitCancel>,
) -> Result<(), String> {
    // Cancel any pending 30-second `--autostart` login delay so manual requests run immediately.
    cancel_startup_wait(&wait_cancel);

    if reindexing_guard
        .0
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("A sync or reindex is already in progress. Please wait for it to complete.".to_string());
    }

    let app_h = app.clone();
    let config_arc = Arc::clone(&config.0);
    let watcher_arc = Arc::clone(&watcher_state.0);
    let fallback_arc = Arc::clone(&fallback_state.0);
    let active_policy_arc = Arc::clone(&active_policy.0);
    let guard_arc = Arc::clone(&reindexing_guard.0);
    let sync_arc = Arc::clone(&sync_state.0);
    let done_arc = Arc::clone(&crawl_done.0);

    std::thread::spawn(move || {
        let guard_for_monitors = Arc::clone(&guard_arc);
        let _scope = ReindexScopeGuard(guard_arc);

        // 1. Pause watcher & fallback loop so no background worker touches SQLite or prunes new roots.
        stop_monitors(&watcher_arc, &fallback_arc);

        let ctx = match load_worker_context(&app_h, &config_arc) {
            Ok(c) => c,
            Err(err) => {
                restart_monitors_with_active_policy(
                    &app_h,
                    &active_policy_arc,
                    &watcher_arc,
                    &fallback_arc,
                    &guard_for_monitors,
                );
                finish_sync_job(&app_h, &sync_arc, &done_arc, 0, Some(err));
                return;
            }
        };

        let sync_start = Instant::now();
        let job_res: Result<(), String> = match kind {
            SyncJobKind::Reindex => {
                let total_rows: u64 = database::open(&ctx.db_path)
                    .and_then(|conn| {
                        conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get::<_, i64>(0))
                    })
                    .unwrap_or(0)
                    .max(0) as u64;
                emit_sync_start(
                    &app_h,
                    &sync_arc,
                    SyncPhase::Reconciling,
                    Some(total_rows),
                    sync_start,
                );
                let mut progress_cb = make_sync_progress_cb(
                    app_h.clone(),
                    Arc::clone(&sync_arc),
                    sync_start,
                    SyncPhase::Reconciling,
                    true,
                );
                reconcile::run_startup_reconcile(
                    &ctx.db_path,
                    &ctx.new_policy.roots,
                    &ctx.new_policy.filters,
                    |processed, total| progress_cb(processed, Some(total)),
                )
                .and_then(|()| prune_filtered_extensions(&ctx.db_path, &ctx.new_policy.filters))
            }
            SyncJobKind::Rebuild => {
                // Verify every configured root exists AND is readable before crawling.
                if ctx.new_policy.roots.is_empty() {
                    Err("No index roots could be resolved; index rebuild aborted.".to_string())
                } else if let Some(err) = ctx.new_policy.roots.iter().find_map(|r| {
                    if !r.is_dir() {
                        Some(format!(
                            "Cannot rebuild index while root \"{}\" is offline or unavailable.",
                            r.display()
                        ))
                    } else if let Err(e) = std::fs::read_dir(r) {
                        Some(format!(
                            "Cannot rebuild index because root \"{}\" is unreadable: {e}",
                            r.display()
                        ))
                    } else {
                        None
                    }
                }) {
                    Err(err)
                } else {
                    emit_sync_start(&app_h, &sync_arc, SyncPhase::Crawling, None, sync_start);
                    let mut progress_cb = make_sync_progress_cb(
                        app_h.clone(),
                        Arc::clone(&sync_arc),
                        sync_start,
                        SyncPhase::Crawling,
                        true,
                    );
                    crawler::run_crawl_to_staging(
                        &ctx.db_path,
                        &ctx.new_policy.roots,
                        &ctx.new_policy.filters,
                        |processed| progress_cb(processed, None),
                    )
                    .and_then(|()| {
                        let conn = database::open(&ctx.db_path)
                            .map_err(|e| format!("Could not open database to swap rebuilt index: {e}"))?;
                        if let Err(e) = database::swap_staging_table(&conn) {
                            database::drop_staging_table(&conn);
                            return Err(format!("Could not swap rebuilt index into place: {e}"));
                        }
                        Ok(())
                    })
                }
            }
        };

        if job_res.is_ok()
            && let Ok(mut pol) = active_policy_arc.lock()
        {
            *pol = ctx.new_policy.clone();
        }
        let policy_to_run = active_policy_arc
            .lock()
            .ok()
            .map(|p| p.clone())
            .unwrap_or(ctx.new_policy);

        let apps_sync_res = search_engine::apps::sync_apps_at(&ctx.db_path);
        let total_elapsed_ms = sync_start.elapsed().as_millis() as u64;
        let sync_error = match (&job_res, &apps_sync_res) {
            (Ok(()), Ok(_)) => None,
            (Err(e), _) => Some(e.clone()),
            (Ok(()), Err(e)) => Some(e.clone()),
        };

        // 3. Restart watcher & periodic fallback BEFORE signaling Ready / releasing guard.
        start_monitors(
            &ctx.db_path,
            &ctx.ignore_dirs,
            &policy_to_run,
            &watcher_arc,
            &fallback_arc,
            &guard_for_monitors,
        );

        finish_sync_job(&app_h, &sync_arc, &done_arc, total_elapsed_ms, sync_error);
    });

    Ok(())
}

/// Run crawler reindex according to current configuration.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
fn reindex_crawler(
    app: tauri::AppHandle,
    config: State<'_, AppConfig>,
    watcher_state: State<'_, WatcherState>,
    fallback_state: State<'_, FallbackState>,
    active_policy: State<'_, ActiveIndexPolicy>,
    reindexing_guard: State<'_, ReindexingGuard>,
    sync_state: State<'_, SyncState>,
    crawl_done: State<'_, CrawlDone>,
    wait_cancel: State<'_, StartupWaitCancel>,
) -> Result<(), String> {
    spawn_sync_job(
        SyncJobKind::Reindex,
        app,
        config,
        watcher_state,
        fallback_state,
        active_policy,
        reindexing_guard,
        sync_state,
        crawl_done,
        wait_cancel,
    )
}

/// Crawl all roots into a staging table and swap atomically on success.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
fn rebuild_index(
    app: tauri::AppHandle,
    config: State<'_, AppConfig>,
    watcher_state: State<'_, WatcherState>,
    fallback_state: State<'_, FallbackState>,
    active_policy: State<'_, ActiveIndexPolicy>,
    reindexing_guard: State<'_, ReindexingGuard>,
    sync_state: State<'_, SyncState>,
    crawl_done: State<'_, CrawlDone>,
    wait_cancel: State<'_, StartupWaitCancel>,
) -> Result<(), String> {
    spawn_sync_job(
        SyncJobKind::Rebuild,
        app,
        config,
        watcher_state,
        fallback_state,
        active_policy,
        reindexing_guard,
        sync_state,
        crawl_done,
        wait_cancel,
    )
}

// ---------------------------------------------------------------------------
// App setup
// ---------------------------------------------------------------------------

fn main() {
    // Guard used by the hide-on-blur feature: ignore blur events that arrive
    // within 150 ms of the window being shown (the OS sometimes fires blur
    // immediately after show, which would cause an instant re-hide).
    // Initialised 1 s in the past so the very first blur is never suppressed.
    let last_shown: Arc<Mutex<Instant>> = Arc::new(Mutex::new(
        Instant::now() - std::time::Duration::from_secs(1),
    ));
    let last_shown_blur = Arc::clone(&last_shown);
    let drag_active = Arc::new(AtomicBool::new(false));
    let drag_active_blur = Arc::clone(&drag_active);

    tauri::Builder::default()
        // Single instance plugin must be registered FIRST (Phase 5.5.3).
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_launcher(app);
        }))
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("notify", log::LevelFilter::Warn)
                .level_for("notify_debouncer_mini", log::LevelFilter::Warn)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(LastShown(last_shown))
        .manage(DragActive(drag_active))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, _shortcut, event| {
                    // Only react on key-down, not key-up.
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    if let Some(window) = app.get_webview_window("main") {
                        let visible = window.is_visible().unwrap_or(false);
                        let focused = window.is_focused().unwrap_or(true);
                        if visible && focused {
                            if let Err(e) = window.hide() {
                                log::warn!("[main] Could not hide launcher window on hotkey: {e}");
                            }
                        } else {
                            show_launcher(app);
                        }
                    }
                })
                .build(),
        )
        .setup(move |app| {
            // App data folder (created if missing). Holds config + index.
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;

            // Config always loads (falls back to defaults), never crashes.
            let (cfg, cfg_warning) = config::load(&data_dir);
            let mut warning = cfg_warning;

            // Register the global hotkey from the config. If another program
            // owns it, log a plain message and keep running.
            use tauri_plugin_global_shortcut::GlobalShortcutExt;
            let trimmed_hotkey = cfg.general.hotkey.trim();
            if let Err(e) = app.global_shortcut().register(trimmed_hotkey) {
                let msg = format!(
                    "Could not register the hotkey \"{}\": {e}. Another program may be using it.",
                    trimmed_hotkey
                );
                log::warn!("[main] {msg}");
                warning.get_or_insert(msg);
            }
            app.manage(StartupWarning(Mutex::new(warning)));

            // ── System Tray Icon (Phase 5.5.2 & 5.5.5) ─────────────────────
            let show_i = MenuItem::with_id(app, "show", "Show WayFinder", true, None::<&str>)?;
            let settings_i = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit WayFinder", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&show_i, &settings_i, &quit_i])?;

            if let Some(icon) = app.default_window_icon() {
                let _tray = TrayIconBuilder::new()
                    .icon(icon.clone())
                    .menu(&tray_menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "show" => {
                            show_launcher(app);
                        }
                        "settings" => {
                            if let Err(e) = open_settings_window(app.clone()) {
                                log::warn!("[main] Could not open settings window from tray: {e}");
                            }
                        }
                        "quit" => {
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            show_launcher(app);
                        }
                    })
                    .build(app)?;
            } else {
                log::warn!("[main] No window icon found; system tray icon was not created.");
            }

            // ── Autostart OS sync (Phase 5.5.4) ────────────────────────────
            let autostart_mgr = app.autolaunch();
            let is_enabled = autostart_mgr.is_enabled().unwrap_or(false);
            if cfg.general.autostart && !is_enabled {
                if let Err(e) = autostart_mgr.enable() {
                    log::error!("[main] Could not enable autostart in OS: {e}");
                } else {
                    log::info!("[main] Autostart enabled in OS.");
                }
            } else if !cfg.general.autostart && is_enabled {
                if let Err(e) = autostart_mgr.disable() {
                    log::error!("[main] Could not disable autostart in OS: {e}");
                } else {
                    log::info!("[main] Autostart disabled in OS.");
                }
            }
            let is_autostart_launch = std::env::args().any(|arg| arg == "--autostart");

            let startup_policy = IndexPolicy::from_config(&cfg);
            let hide_on_blur_flag = Arc::new(AtomicBool::new(cfg.general.hide_on_blur));
            let app_cfg = Arc::new(Mutex::new(cfg));
            app.manage(AppConfig(Arc::clone(&app_cfg)));
            app.manage(HideOnBlur(Arc::clone(&hide_on_blur_flag)));

            let watcher_state = WatcherState(Arc::new(Mutex::new(None)));
            let fallback_state = FallbackState(Arc::new(Mutex::new(None)));
            let active_policy = ActiveIndexPolicy(Arc::new(Mutex::new(startup_policy.clone())));
            let reindexing_guard = ReindexingGuard(Arc::new(AtomicBool::new(false)));
            let wait_cancel = StartupWaitCancel(Arc::new((Mutex::new(false), Condvar::new())));
            app.manage(watcher_state.clone());
            app.manage(fallback_state.clone());
            app.manage(active_policy.clone());
            app.manage(reindexing_guard.clone());
            app.manage(wait_cancel.clone());

            if let Some(settings_win) = app.get_webview_window("settings") {
                let win_h = settings_win.clone();
                settings_win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        if let Err(e) = win_h.hide() {
                            log::warn!("[main] Could not hide settings window on close: {e}");
                        }
                    }
                });
            }

            // Open (or create) the index database for searches.
            let db_path = data_dir.join("index.db");
            let conn = database::open(&db_path).map_err(|e| {
                format!(
                    "Could not open the file index at {}: {}",
                    db_path.display(),
                    e
                )
            })?;
            database::create_table(&conn)
                .map_err(|e| format!("Could not set up the database schema: {e}"))?;

            // An empty table means we need the first crawl.
            let needs_crawl: bool = conn
                .query_row("SELECT EXISTS(SELECT 1 FROM files)", [], |r| {
                    r.get::<_, i64>(0)
                })
                .map(|has_rows| has_rows == 0)
                .unwrap_or(true);

            app.manage(Db(Mutex::new(conn)));

            // ── Hide-on-blur ────────────────────────────────────────────────
            // When the launcher window loses focus we hide it, so clicking
            // anywhere outside (another app, the desktop) closes it. The
            // 150 ms guard prevents an instant re-hide on show (some versions
            // of Windows fire Focused(false) immediately after show()).
            let app_h = app.handle().clone();
            let ls = Arc::clone(&last_shown_blur);
            if let Some(win) = app.get_webview_window("main") {
                // Anchor the top of the OS window where `padding-top: 18vh` used to
                // place .launcher inside the centered 720×560 window so dynamic
                // resizing grows downward without moving the search bar.
                if let (Ok(scale), Ok(pos)) = (win.scale_factor(), win.outer_position()) {
                    let y_offset = (LAUNCHER_TOP_OFFSET_LOGICAL * scale).round() as i32;
                    let mut new_y = pos.y + y_offset;
                    let monitor = win
                        .current_monitor()
                        .ok()
                        .flatten()
                        .or_else(|| win.primary_monitor().ok().flatten());
                    if let Some(monitor) = monitor {
                        let work = monitor.work_area();
                        let max_y = work.position.y
                            + work.size.height as i32
                            - (LAUNCHER_MAX_HEIGHT_LOGICAL * scale).round() as i32;
                        new_y = new_y.clamp(work.position.y, max_y.max(work.position.y));
                    }
                    if let Err(e) = win.set_position(tauri::PhysicalPosition::new(pos.x, new_y)) {
                        log::warn!("[main] Could not position launcher window: {e}");
                    }
                }

                win.on_window_event(move |event| {
                    if let tauri::WindowEvent::Focused(false) = event {
                        if !hide_on_blur_flag.load(Ordering::Acquire) {
                            return;
                        }
                        if drag_active_blur.load(Ordering::Acquire) {
                            // Keep the launcher visible while an OS drag-out
                            // loop is active; hiding the window cancels it.
                            return;
                        }
                        let elapsed = ls
                            .lock()
                            .map(|t| t.elapsed())
                            .unwrap_or(std::time::Duration::from_secs(1));
                        if elapsed < std::time::Duration::from_millis(150) {
                            // Spurious blur right after show — ignore it.
                            return;
                        }
                        if let Some(w) = app_h.get_webview_window("main") {
                            let _ = w.hide().map_err(|e| {
                                log::error!(
                                    "[main] Could not hide window on focus loss: {e}"
                                );
                            });
                        }
                    }
                });
            }

            // ── Background startup sync, watcher, and fallback (Phase 5.6) ──
            let initial_phase = if is_autostart_launch {
                SyncPhase::Waiting
            } else if needs_crawl {
                SyncPhase::Crawling
            } else {
                SyncPhase::Reconciling
            };

            let sync_state = SyncState(Arc::new(Mutex::new(SyncStateInner {
                phase: initial_phase,
                processed: 0,
                total: None,
                started_at: Some(Instant::now()),
                wait_remaining_s: if is_autostart_launch { Some(30) } else { None },
            })));
            app.manage(sync_state.clone());

            let crawl_done = Arc::new(AtomicBool::new(!needs_crawl));
            app.manage(CrawlDone(Arc::clone(&crawl_done)));

            let db_path_bg = db_path.clone();
            let ignore_dirs_bg = collect_ignore_dirs(app.handle(), &data_dir);
            let done_bg = Arc::clone(&crawl_done);
            let sync_bg = Arc::clone(&sync_state.0);
            let app_h = app.handle().clone();
            let watcher_state_bg = watcher_state.clone();
            let fallback_state_bg = fallback_state.clone();
            let startup_policy_bg = startup_policy;
            let reindexing_guard_bg = Arc::clone(&reindexing_guard.0);
            let wait_cancel_bg = Arc::clone(&wait_cancel.0);

            std::thread::spawn(move || {
                let startup_instant = Instant::now();

                // 1. When launched via OS autostart, wait 30 seconds before sync to avoid login disk thrash.
                //    Do NOT hold `reindexing_guard` during this wait so manual reindex/rebuild can cancel
                //    the wait and run immediately.
                if is_autostart_launch {
                    log::info!("[main] Launched via autostart; delaying sync by 30 seconds.");
                    let (lock, cvar) = &*wait_cancel_bg;
                    for remaining in (1..=30).rev() {
                        if let Ok(mut st) = sync_bg.lock() {
                            st.phase = SyncPhase::Waiting;
                            st.wait_remaining_s = Some(remaining);
                        }
                        emit_logged(
                            &app_h,
                            "sync-progress",
                            SyncStatus {
                                phase: SyncPhase::Waiting,
                                processed: 0,
                                total: None,
                                elapsed_ms: startup_instant.elapsed().as_millis() as u64,
                                wait_remaining_s: Some(remaining),
                            },
                        );
                        let guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        if *guard {
                            log::info!("[main] Startup wait cancelled by manual sync request.");
                            return;
                        }
                        let (guard, _) = match cvar.wait_timeout(guard, Duration::from_secs(1)) {
                            Ok(res) => res,
                            Err(_) => return,
                        };
                        if *guard {
                            log::info!("[main] Startup wait cancelled by manual sync request.");
                            return;
                        }
                    }
                }

                // Acquire the guard only for actual sync/crawl work.
                if reindexing_guard_bg
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_err()
                {
                    log::info!("[main] Manual sync already running; skipping startup sync.");
                    return;
                }
                let guard_for_monitors = Arc::clone(&reindexing_guard_bg);
                let _scope = ReindexScopeGuard(reindexing_guard_bg);

                // 2. Run ONE startup sync: crawl if empty, otherwise reconcile.
                let sync_start = Instant::now();
                let phase = if needs_crawl {
                    SyncPhase::Crawling
                } else {
                    SyncPhase::Reconciling
                };

                {
                    if let Ok(mut st) = sync_bg.lock() {
                        st.phase = phase;
                        st.started_at = Some(sync_start);
                        st.wait_remaining_s = None;
                        st.processed = 0;
                        st.total = None;
                    }
                }

                emit_logged(
                    &app_h,
                    "sync-progress",
                    SyncStatus {
                        phase,
                        processed: 0,
                        total: None,
                        elapsed_ms: 0,
                        wait_remaining_s: None,
                    },
                );

                let sync_result: Result<(), String> = if needs_crawl {
                    let mut progress_cb = make_sync_progress_cb(
                        app_h.clone(),
                        Arc::clone(&sync_bg),
                        sync_start,
                        SyncPhase::Crawling,
                        false,
                    );
                    crawler::run_crawl(
                        &db_path_bg,
                        &startup_policy_bg.roots,
                        &startup_policy_bg.filters,
                        |processed| progress_cb(processed, None),
                    )
                } else {
                    let mut progress_cb = make_sync_progress_cb(
                        app_h.clone(),
                        Arc::clone(&sync_bg),
                        sync_start,
                        SyncPhase::Reconciling,
                        false,
                    );
                    reconcile::run_startup_reconcile(
                        &db_path_bg,
                        &startup_policy_bg.roots,
                        &startup_policy_bg.filters,
                        |processed, total| progress_cb(processed, Some(total)),
                    )
                };

                // Also sync installed Windows Start Menu apps (fast < 20ms, no extra progress phase).
                let apps_sync_res = search_engine::apps::sync_apps_at(&db_path_bg);
                if let Err(ref e) = apps_sync_res {
                    log::error!("[sync] App discovery failed: {e}");
                }

                let total_elapsed_ms = sync_start.elapsed().as_millis() as u64;
                let sync_error = match (sync_result, apps_sync_res) {
                    (Ok(()), Ok(_)) => {
                        log::info!(
                            "[sync] Startup sync finished successfully in {total_elapsed_ms} ms."
                        );
                        None
                    }
                    (Err(e), _) => {
                        log::error!("[sync] Startup sync failed: {e}");
                        Some(e)
                    }
                    (Ok(()), Err(e)) => Some(e),
                };

                // 3. Run catch-up fallback check, then start watcher & periodic fallback loop.
                reconcile::run_fallback_check(
                    &db_path_bg,
                    &startup_policy_bg.roots,
                    &startup_policy_bg.filters,
                );
                start_monitors(
                    &db_path_bg,
                    &ignore_dirs_bg,
                    &startup_policy_bg,
                    &watcher_state_bg.0,
                    &fallback_state_bg.0,
                    &guard_for_monitors,
                );

                // Mark sync complete and release startup guard only AFTER watcher & fallback handoff finishes.
                if let Ok(mut st) = sync_bg.lock() {
                    st.phase = SyncPhase::Ready;
                }
                done_bg.store(true, Ordering::Release);

                emit_logged(
                    &app_h,
                    "sync-complete",
                    SyncCompleteEvent {
                        elapsed_ms: total_elapsed_ms,
                        error: sync_error,
                    },
                );
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search_files,
            search_folders,
            search_apps,
            launch_app,
            search_convertible,
            conversion_targets,
            sync_status,
            take_startup_warning,
            resize_launcher,
            hide_window,
            open_path,
            check_drag_path,
            set_drag_active,
            open_url,
            convert_file,
            quit_app,
            get_config,
            set_config,
            reset_config,
            open_config,
            open_settings_window,
            get_index_stats,
            rebuild_index,
            reindex_crawler,
            pick_folder,
        ])
        .run(tauri::generate_context!())
        .expect("WayFinder failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_clamp_launcher_height_bounds_and_invalid_values() {
        assert_eq!(clamp_launcher_height(10.0).unwrap(), LAUNCHER_MIN_HEIGHT_LOGICAL);
        assert_eq!(clamp_launcher_height(64.0).unwrap(), 64.0);
        assert_eq!(clamp_launcher_height(900.0).unwrap(), LAUNCHER_MAX_HEIGHT_LOGICAL);
        assert!(clamp_launcher_height(f64::NAN).is_err());
        assert!(clamp_launcher_height(f64::INFINITY).is_err());
        assert!(clamp_launcher_height(f64::NEG_INFINITY).is_err());
    }

    #[test]
    fn test_drag_check_requires_indexed_existing_item_and_valid_png_icon() {
        assert!(DRAG_ICON_BYTES.starts_with(b"\x89PNG\r\n\x1a\n"));

        let temp_dir = std::env::temp_dir().join(format!("wf_test_drag_{}", std::process::id()));
        let _ = fs::create_dir_all(&temp_dir);
        let file_path = temp_dir.join("sample.txt");
        let dir_path = temp_dir.join("sub_folder");
        fs::write(&file_path, "hello").unwrap();
        fs::create_dir_all(&dir_path).unwrap();

        let db_path = temp_dir.join("drag_index.db");
        let conn = database::open(&db_path).unwrap();
        database::create_table(&conn).unwrap();

        let file_str = file_path.to_string_lossy().to_string();
        let dir_str = dir_path.to_string_lossy().to_string();

        // Unindexed path must be rejected
        let unindexed_err = ensure_indexed_conn(&conn, &file_str, "drag").unwrap_err();
        assert!(unindexed_err.contains("not in the file index"));

        // Insert file and folder into index
        database::insert_entry(
            &conn,
            &database::FileEntry::new(
                "sample.txt".to_string(),
                &file_str,
                Some("txt".to_string()),
                false,
                None,
                None,
            ),
        )
        .unwrap();
        database::insert_entry(
            &conn,
            &database::FileEntry::new(
                "sub_folder".to_string(),
                &dir_str,
                None,
                true,
                None,
                None,
            ),
        )
        .unwrap();

        // Indexed existing file & folder pass
        ensure_indexed_conn(&conn, &file_str, "drag").unwrap();
        verify_drag_path_on_disk(&file_str).unwrap();
        ensure_indexed_conn(&conn, &dir_str, "drag").unwrap();
        verify_drag_path_on_disk(&dir_str).unwrap();

        // Deleted file returns a plain-English error
        fs::remove_file(&file_path).unwrap();
        let missing_err = verify_drag_path_on_disk(&file_str).unwrap_err();
        assert!(missing_err.contains("no longer exists on disk"));

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
