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
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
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

/// Single unified launcher activation path.
/// Records last_shown timestamp, unhides window, requests OS focus, and notifies frontend.
pub fn show_launcher(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<LastShown>() {
        let _ = state.0.lock().map(|mut t| *t = Instant::now());
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
        let _ = app.emit("launcher-shown", ());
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
pub struct SyncProgressEvent {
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

#[derive(serde::Serialize)]
struct IndexStatus {
    has_rows: bool,
    complete: bool,
}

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

/// Search for files matching `query`. Returns up to 5 ranked results.
#[tauri::command(async)]
fn search_files(
    query: String,
    db: State<'_, Db>,
) -> Result<Vec<search::SearchHit>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    search::search_files(&conn, &query)
}

/// Search for folders matching `query`. Returns up to 5 ranked results.
#[tauri::command(async)]
fn search_folders(
    query: String,
    db: State<'_, Db>,
) -> Result<Vec<search::SearchHit>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    search::search_folders(&conn, &query)
}

/// Search for installed desktop applications matching `query`. Returns up to 5 ranked results.
#[tauri::command(async)]
fn search_apps(
    query: String,
    db: State<'_, Db>,
) -> Result<Vec<search_engine::apps::AppHit>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    search_engine::apps::search_apps(&conn, &query)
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
    if let Ok(conn) = db.0.lock() {
        let _ = search_engine::apps::record_app_usage(&conn, id);
    }

    // Hide the launcher window after a successful launch
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }

    Ok(())
}

#[tauri::command(async)]
fn index_status(db: State<'_, Db>, done: State<'_, CrawlDone>) -> Result<IndexStatus, String> {
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    let has_rows: i64 = conn
        .query_row("SELECT EXISTS(SELECT 1 FROM files)", [], |r| r.get(0))
        .map_err(|e| format!("Could not check the file index: {e}"))?;
    Ok(IndexStatus {
        has_rows: has_rows != 0,
        complete: done.0.load(Ordering::Acquire),
    })
}

#[tauri::command]
fn take_startup_warning(w: State<'_, StartupWarning>) -> Option<String> {
    w.0.lock().ok().and_then(|mut g| g.take())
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
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_focus();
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
) -> Result<Vec<search::SearchHit>, String> {
    let conn = db
        .0
        .lock()
        .map_err(|e| format!("The file index is busy, try again: {e}"))?;
    let allowed = converter::registry::supported_source_extensions();
    search::search_convertible(&conn, &query, allowed)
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
    updated: Config,
) -> Result<Config, String> {
    let old_cfg = cfg_lock.clone();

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
                let _ = app.global_shortcut().unregister(new_shortcut);
                return Err(save_err);
            }

            if old_was_registered
                && let Some(old_sc) = old_shortcut_opt
            {
                let _ = app.global_shortcut().unregister(old_sc);
            }
            log::info!("[main] Registered updated hotkey '{new_str}'");
        }
    } else {
        config::save(data_dir, &updated)?;
    }

    if old_cfg.general.autostart != updated.general.autostart {
        let autostart_mgr = app.autolaunch();
        if updated.general.autostart {
            if let Err(e) = autostart_mgr.enable() {
                log::warn!("[main] Failed to enable autostart: {e}");
            } else {
                log::info!("[main] Autostart enabled via settings.");
            }
        } else if let Err(e) = autostart_mgr.disable() {
            log::warn!("[main] Failed to disable autostart: {e}");
        } else {
            log::info!("[main] Autostart disabled via settings.");
        }
    }

    *cfg_lock = updated.clone();
    if let Some(hob) = app.try_state::<HideOnBlur>() {
        hob.0.store(updated.general.hide_on_blur, Ordering::Release);
    }
    let _ = app.emit("config-changed", &updated);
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

/// Open a native folder picker dialog and return the chosen path.
#[tauri::command(async)]
fn pick_folder() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let script = r#"
            Add-Type -AssemblyName System.Windows.Forms
            $f = New-Object System.Windows.Forms.FolderBrowserDialog
            $f.Description = 'Select folder to index'
            $f.ShowNewFolderButton = $true
            if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
                Write-Output $f.SelectedPath
            }
        "#;
        let output = Command::new("powershell")
            .args(["-Sta", "-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to open folder picker: {e}"))?;
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if path.is_empty() {
                Ok(None)
            } else {
                Ok(Some(path))
            }
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
        }
    }
    #[cfg(not(windows))]
    {
        Ok(None)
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
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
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
        let _ = app_h.emit(
            "sync-progress",
            SyncProgressEvent {
                phase,
                processed,
                total,
                elapsed_ms,
                wait_remaining_s: None,
            },
        );
        if emit_index_progress {
            let _ = app_h.emit(
                "index-progress",
                serde_json::json!({
                    "scanned": processed,
                    "total": total,
                }),
            );
        }
    }
}

fn prune_filtered_extensions(db_path: &std::path::Path, filters: &crawler::Filters) {
    if filters.exclude_extensions.is_empty() && filters.include_extensions.is_empty() {
        return;
    }
    let Ok(mut conn) = database::open(db_path) else {
        return;
    };
    let Ok(tx) = conn.transaction() else {
        return;
    };
    for ext in &filters.exclude_extensions {
        let _ = tx.execute(
            "DELETE FROM files WHERE extension = ?1 COLLATE NOCASE AND is_dir = 0;",
            [ext],
        );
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
        let _ = tx.execute(&sql, params.as_slice());
    }
    let _ = tx.commit();
}

/// Run crawler reindex according to current configuration:
/// 1. Stops watcher and periodic fallback to release locks and avoid stale-root pruning.
/// 2. Reconciles configured roots against database under the new filters (without committing
///    extension deletions beforehand, so failure leaves the existing index untouched).
/// 3. Prunes newly excluded extensions and updates active policy on success.
/// 4. Syncs desktop apps and restarts watcher and periodic fallback.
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
) -> Result<(), String> {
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
                if let Ok(mut st) = sync_arc.lock() {
                    st.phase = SyncPhase::Ready;
                }
                done_arc.store(true, Ordering::Release);
                let _ = app_h.emit("sync-complete", SyncCompleteEvent {
                    elapsed_ms: 0,
                    error: Some(err),
                });
                return;
            }
        };

        // 2. Run reconcile on roots
        let sync_start = Instant::now();
        let total_rows: u64 = database::open(&ctx.db_path)
            .and_then(|conn| conn.query_row("SELECT COUNT(*) FROM files", [], |r| r.get::<_, i64>(0)))
            .unwrap_or(0)
            .max(0) as u64;

        if let Ok(mut st) = sync_arc.lock() {
            st.phase = SyncPhase::Reconciling;
            st.started_at = Some(sync_start);
            st.wait_remaining_s = None;
            st.processed = 0;
            st.total = Some(total_rows);
        }

        let _ = app_h.emit(
            "sync-progress",
            SyncProgressEvent {
                phase: SyncPhase::Reconciling,
                processed: 0,
                total: Some(total_rows),
                elapsed_ms: 0,
                wait_remaining_s: None,
            },
        );
        let _ = app_h.emit("index-progress", serde_json::json!({
            "scanned": 0,
            "total": total_rows,
        }));

        let mut progress_cb = make_sync_progress_cb(
            app_h.clone(),
            Arc::clone(&sync_arc),
            sync_start,
            SyncPhase::Reconciling,
            true,
        );
        let rec_res = reconcile::run_startup_reconcile(
            &ctx.db_path,
            &ctx.new_policy.roots,
            &ctx.new_policy.filters,
            |processed, total| progress_cb(processed, Some(total)),
        );

        let apps_sync_res = search_engine::apps::sync_apps_at(&ctx.db_path);

        let total_elapsed_ms = sync_start.elapsed().as_millis() as u64;
        let sync_error = match (&rec_res, &apps_sync_res) {
            (Ok(()), Ok(_)) => None,
            (Err(e), _) => Some(e.clone()),
            (Ok(()), Err(e)) => Some(e.clone()),
        };

        if rec_res.is_ok() {
            // Prune any remaining extension-filtered entries (e.g. if all entries in a root became excluded).
            prune_filtered_extensions(&ctx.db_path, &ctx.new_policy.filters);
            if let Ok(mut pol) = active_policy_arc.lock() {
                *pol = ctx.new_policy.clone();
            }
        }
        let policy_to_run = active_policy_arc
            .lock()
            .ok()
            .map(|p| p.clone())
            .unwrap_or(ctx.new_policy);

        // 3. Restart watcher & periodic fallback BEFORE signaling Ready / releasing guard
        start_monitors(
            &ctx.db_path,
            &ctx.ignore_dirs,
            &policy_to_run,
            &watcher_arc,
            &fallback_arc,
            &guard_for_monitors,
        );

        if let Ok(mut st) = sync_arc.lock() {
            st.phase = SyncPhase::Ready;
        }
        done_arc.store(true, Ordering::Release);

        let _ = app_h.emit(
            "sync-complete",
            SyncCompleteEvent {
                elapsed_ms: total_elapsed_ms,
                error: sync_error,
            },
        );
    });

    Ok(())
}

/// Completely wipe the search index and crawl all roots from scratch.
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
) -> Result<(), String> {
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

        // 1. Pause watcher & fallback loop and release SQLite locks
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
                if let Ok(mut st) = sync_arc.lock() {
                    st.phase = SyncPhase::Ready;
                }
                done_arc.store(true, Ordering::Release);
                let _ = app_h.emit("sync-complete", SyncCompleteEvent {
                    elapsed_ms: 0,
                    error: Some(err),
                });
                return;
            }
        };

        // 2. Verify all configured roots are online/accessible BEFORE wiping existing index.
        let roots_check: Result<(), String> = if ctx.new_policy.roots.is_empty() {
            Err("No index roots could be resolved; index rebuild aborted.".to_string())
        } else if let Some(missing) = ctx.new_policy.roots.iter().find(|r| !r.is_dir()) {
            Err(format!(
                "Cannot rebuild index while root \"{}\" is offline or unavailable.",
                missing.display()
            ))
        } else {
            Ok(())
        };

        let wipe_res = roots_check.and_then(|()| {
            database::open(&ctx.db_path)
                .map_err(|e| format!("Could not open database to clear index: {e}"))
                .and_then(|conn| {
                    conn.execute("DELETE FROM files;", [])
                        .map(|_| ())
                        .map_err(|e| format!("Could not clear existing index: {e}"))
                })
        });

        if let Err(err_msg) = wipe_res {
            log::error!("[rebuild] {err_msg}");
            let prior_policy = active_policy_arc
                .lock()
                .ok()
                .map(|p| p.clone())
                .unwrap_or(ctx.new_policy);
            start_monitors(
                &ctx.db_path,
                &ctx.ignore_dirs,
                &prior_policy,
                &watcher_arc,
                &fallback_arc,
                &guard_for_monitors,
            );
            if let Ok(mut st) = sync_arc.lock() {
                st.phase = SyncPhase::Ready;
            }
            done_arc.store(true, Ordering::Release);
            let _ = app_h.emit(
                "sync-complete",
                SyncCompleteEvent {
                    elapsed_ms: 0,
                    error: Some(err_msg),
                },
            );
            return;
        }

        // Index has been cleared for the new roots/filters; update active policy immediately.
        if let Ok(mut pol) = active_policy_arc.lock() {
            *pol = ctx.new_policy.clone();
        }

        let sync_start = Instant::now();
        if let Ok(mut st) = sync_arc.lock() {
            st.phase = SyncPhase::Crawling;
            st.started_at = Some(sync_start);
            st.wait_remaining_s = None;
            st.processed = 0;
            st.total = None;
        }

        let _ = app_h.emit(
            "sync-progress",
            SyncProgressEvent {
                phase: SyncPhase::Crawling,
                processed: 0,
                total: None,
                elapsed_ms: 0,
                wait_remaining_s: None,
            },
        );
        let _ = app_h.emit("index-progress", serde_json::json!({
            "scanned": 0,
            "total": None::<u64>,
        }));

        let mut progress_cb = make_sync_progress_cb(
            app_h.clone(),
            Arc::clone(&sync_arc),
            sync_start,
            SyncPhase::Crawling,
            true,
        );
        let crawl_res = crawler::run_crawl(
            &ctx.db_path,
            &ctx.new_policy.roots,
            &ctx.new_policy.filters,
            |processed| progress_cb(processed, None),
        );

        let apps_sync_res = search_engine::apps::sync_apps_at(&ctx.db_path);

        let total_elapsed_ms = sync_start.elapsed().as_millis() as u64;
        let sync_error = match (&crawl_res, &apps_sync_res) {
            (Ok(()), Ok(_)) => None,
            (Err(e), _) => Some(e.clone()),
            (Ok(()), Err(e)) => Some(e.clone()),
        };

        // 3. Restart watcher & periodic fallback on new policy BEFORE signaling Ready / releasing guard
        start_monitors(
            &ctx.db_path,
            &ctx.ignore_dirs,
            &ctx.new_policy,
            &watcher_arc,
            &fallback_arc,
            &guard_for_monitors,
        );

        if let Ok(mut st) = sync_arc.lock() {
            st.phase = SyncPhase::Ready;
        }
        done_arc.store(true, Ordering::Release);

        let _ = app_h.emit(
            "sync-complete",
            SyncCompleteEvent {
                elapsed_ms: total_elapsed_ms,
                error: sync_error,
            },
        );
    });

    Ok(())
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
                            let _ = window.hide();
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
            if let Err(e) = app.global_shortcut().register(cfg.general.hotkey.as_str()) {
                let msg = format!(
                    "Could not register the hotkey \"{}\": {e}. Another program may be using it.",
                    cfg.general.hotkey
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
                            let _ = open_settings_window(app.clone());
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
            app.manage(watcher_state.clone());
            app.manage(fallback_state.clone());
            app.manage(active_policy.clone());
            app.manage(reindexing_guard.clone());

            if let Some(settings_win) = app.get_webview_window("settings") {
                let win_h = settings_win.clone();
                settings_win.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = win_h.hide();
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
            reindexing_guard_bg.store(true, Ordering::SeqCst);

            std::thread::spawn(move || {
                let guard_for_monitors = Arc::clone(&reindexing_guard_bg);
                let _scope = ReindexScopeGuard(reindexing_guard_bg);
                let startup_instant = Instant::now();

                // 1. When launched via OS autostart, wait 30 seconds before sync to avoid login disk thrash.
                if is_autostart_launch {
                    log::info!("[main] Launched via autostart; delaying sync by 30 seconds.");
                    for remaining in (1..=30).rev() {
                        {
                            if let Ok(mut st) = sync_bg.lock() {
                                st.phase = SyncPhase::Waiting;
                                st.wait_remaining_s = Some(remaining);
                            }
                        }
                        let _ = app_h.emit(
                            "sync-progress",
                            SyncProgressEvent {
                                phase: SyncPhase::Waiting,
                                processed: 0,
                                total: None,
                                elapsed_ms: startup_instant.elapsed().as_millis() as u64,
                                wait_remaining_s: Some(remaining),
                            },
                        );
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                }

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

                let _ = app_h.emit(
                    "sync-progress",
                    SyncProgressEvent {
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

                let _ = app_h.emit(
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
            index_status,
            sync_status,
            take_startup_warning,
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
