// config.rs — User configuration for WayFinder.
//
// All user-editable settings live in ONE file in the app-data directory:
//   %APPDATA%\com.wayfinder.app\config.json
//
// The launcher works fully without the config file — missing or broken
// config falls back to built-in defaults and shows an error box. Never crash.
//
// The `version` field lets us upgrade old files in the future.

use crate::search_engine::paths;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Config version
// ---------------------------------------------------------------------------

/// Bump this whenever the format changes in a backwards-incompatible way.
/// Old files with a lower version are upgraded by `load()`.
pub const CURRENT_VERSION: u32 = 2;

// ---------------------------------------------------------------------------
// Config structs (Schema Version 2)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CrawlerConfig {
    pub roots: Vec<String>,
    pub exclude_dirs: Vec<String>,
    pub include_extensions: Vec<String>,
    pub exclude_extensions: Vec<String>,
    pub include_hidden: bool,
    pub follow_symlinks: bool,
    pub max_depth: Option<usize>,
    pub watcher_enabled: bool,
    pub skip_dot_dirs: bool,
    pub fallback_interval_secs: u64,
}

impl Default for CrawlerConfig {
    fn default() -> Self {
        Self {
            roots: vec![],
            exclude_dirs: vec![
                "node_modules".to_string(),
                ".git".to_string(),
                "target".to_string(),
            ],
            include_extensions: vec![],
            exclude_extensions: vec![
                "dll".to_string(),
                "sys".to_string(),
                "tmp".to_string(),
                "log".to_string(),
            ],
            include_hidden: false,
            follow_symlinks: false,
            max_depth: None,
            watcher_enabled: true,
            skip_dot_dirs: true,
            fallback_interval_secs: 900,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AnimationsConfig {
    pub enabled: bool,
    pub duration_ms: u32,
    pub stagger_ms: u32,
    pub easing: String,
    pub min_loading_screen_ms: u32,
}

impl Default for AnimationsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            duration_ms: 150,
            stagger_ms: 20,
            easing: "ease-out".to_string(),
            min_loading_screen_ms: 400,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GeneralConfig {
    pub hotkey: String,
    pub autostart: bool,
    pub hide_on_blur: bool,
    pub max_results: usize,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            hotkey: "Alt+Space".to_string(),
            autostart: false,
            hide_on_blur: true,
            max_results: 8,
        }
    }
}

/// All user options, structured by category (schema version 2).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub crawler: CrawlerConfig,
    pub animations: AnimationsConfig,
    pub general: GeneralConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            crawler: CrawlerConfig::default(),
            animations: AnimationsConfig::default(),
            general: GeneralConfig::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Validation & Sanitization
// ---------------------------------------------------------------------------

/// Extensions are sanitized to lowercase with no leading dot or whitespace, deduplicated.
pub fn sanitize_extensions(exts: &mut Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    let mut cleaned = Vec::new();
    for ext in exts.drain(..) {
        let clean = ext.trim().trim_start_matches('.').to_lowercase();
        if !clean.is_empty() && seen.insert(clean.clone()) {
            cleaned.push(clean);
        }
    }
    *exts = cleaned;
}

/// Roots must exist and be directories; deduplicate case-insensitively and, when `max_depth` is `None`,
/// drop roots strictly nested inside another root.
/// When `existing_roots` is `Some(...)`, filesystem existence/directory checks run only on roots not already
/// present in `existing_roots` (matched case-insensitively).
pub fn validate_roots_with_existing(
    roots: &mut Vec<String>,
    existing_roots: Option<&[String]>,
    max_depth: Option<usize>,
) -> Result<(), String> {
    let existing_keys: std::collections::HashSet<String> = existing_roots
        .unwrap_or(&[])
        .iter()
        .map(|r| paths::path_key(r))
        .filter(|k| !k.is_empty())
        .collect();

    let mut valid_paths = Vec::new();
    for r in roots.iter() {
        let trimmed = r.trim();
        if trimmed.is_empty() {
            continue;
        }
        let p = PathBuf::from(paths::normalize_path(trimmed));
        let key = paths::path_key(&p.to_string_lossy());
        let is_existing = existing_roots.is_some() && existing_keys.contains(&key);
        if !is_existing {
            if !p.exists() {
                return Err(format!("Root folder \"{}\" does not exist.", trimmed));
            }
            if !p.is_dir() {
                return Err(format!("Root path \"{}\" is not a directory.", trimmed));
            }
        }
        valid_paths.push(p);
    }

    // Deduplicate case-insensitively, keeping the first spelling.
    let mut seen_keys = std::collections::HashSet::new();
    let mut unique_paths = Vec::new();
    for p in valid_paths {
        let key = paths::path_key(&p.to_string_lossy());
        if !key.is_empty() && seen_keys.insert(key) {
            unique_paths.push(p);
        }
    }

    // Drop strictly nested child roots only when traversal depth is unlimited (`max_depth` is None).
    // When `max_depth` is bounded, an explicit child root can reach deeper entries than its ancestor.
    let filtered = if max_depth.is_none() {
        let mut out = Vec::new();
        for cand in &unique_paths {
            let is_nested = unique_paths
                .iter()
                .any(|other| !paths::is_same_path_ci(cand, other) && paths::is_under_ci(cand, other));
            if !is_nested {
                out.push(cand.clone());
            }
        }
        out
    } else {
        unique_paths
    };

    *roots = filtered
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    Ok(())
}

/// Roots must exist and be directories; deduplicate them and drop roots nested inside another root.
#[cfg(test)]
pub fn validate_roots(roots: &mut Vec<String>) -> Result<(), String> {
    validate_roots_with_existing(roots, None, None)
}

/// Validates numeric bounds and string formats without hitting the filesystem.
pub fn validate_bounds(cfg: &Config) -> Result<(), String> {
    if cfg.crawler.fallback_interval_secs < 10 {
        return Err("Fallback check interval must be at least 10 seconds.".to_string());
    }
    if cfg.animations.duration_ms > 2000 {
        return Err("Animation duration must be between 0 and 2000 ms.".to_string());
    }
    if cfg.animations.stagger_ms > 200 {
        return Err("Animation stagger delay must be between 0 and 200 ms.".to_string());
    }
    if cfg.animations.min_loading_screen_ms > 3000 {
        return Err("Minimum loading screen duration must be between 0 and 3000 ms.".to_string());
    }
    let easing = cfg.animations.easing.trim();
    let valid_easing = matches!(
        easing,
        "linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out"
    ) || (easing.starts_with("cubic-bezier(") && easing.ends_with(')'))
        || (easing.starts_with("steps(") && easing.ends_with(')'));
    if !valid_easing {
        return Err(
            "Animation easing must be linear, ease, ease-in, ease-out, ease-in-out, cubic-bezier(...), or steps(...)."
                .to_string(),
        );
    }
    if cfg.general.hotkey.trim().is_empty() {
        return Err("Global hotkey cannot be empty.".to_string());
    }
    if cfg.general.max_results < 1 || cfg.general.max_results > 10 {
        return Err("Max results must be between 1 and 10.".to_string());
    }
    Ok(())
}

/// Validates all configuration values, returning plain-English error messages for bad inputs.
#[cfg(test)]
pub fn validate_config(cfg: &mut Config) -> Result<(), String> {
    validate_roots_with_existing(&mut cfg.crawler.roots, None, cfg.crawler.max_depth)?;
    sanitize_extensions(&mut cfg.crawler.include_extensions);
    sanitize_extensions(&mut cfg.crawler.exclude_extensions);
    validate_bounds(cfg)?;
    Ok(())
}

/// Deep merge JSON values and apply to `base`, validating the result.
/// Existing roots already present in `base` are preserved even if temporarily offline;
/// newly added roots must exist and be directories. Schema `version` cannot be downgraded or altered.
pub fn apply_patch(base: &Config, patch: serde_json::Value) -> Result<Config, String> {
    if let Some(ver) = patch.get("version")
        && ver.as_u64() != Some(CURRENT_VERSION as u64)
    {
        return Err(format!(
            "Cannot modify config schema version (expected {CURRENT_VERSION})."
        ));
    }

    let mut base_val = serde_json::to_value(base)
        .map_err(|e| format!("Could not serialize base config: {e}"))?;
    json_merge(&mut base_val, patch);
    let mut patched: Config = serde_json::from_value(base_val)
        .map_err(|e| format!("Invalid config patch: {e}"))?;
    patched.version = CURRENT_VERSION;

    validate_roots_with_existing(
        &mut patched.crawler.roots,
        Some(&base.crawler.roots),
        patched.crawler.max_depth,
    )?;
    sanitize_extensions(&mut patched.crawler.include_extensions);
    sanitize_extensions(&mut patched.crawler.exclude_extensions);
    validate_bounds(&patched)?;
    Ok(patched)
}

fn json_merge(a: &mut serde_json::Value, b: serde_json::Value) {
    match (a, b) {
        (serde_json::Value::Object(a_map), serde_json::Value::Object(b_map)) => {
            for (k, v) in b_map {
                json_merge(a_map.entry(k).or_insert(serde_json::Value::Null), v);
            }
        }
        (a_val, b_val) => {
            *a_val = b_val;
        }
    }
}

// ---------------------------------------------------------------------------
// Load / save
// ---------------------------------------------------------------------------

#[derive(Default, Deserialize)]
#[serde(default)]
struct LegacyV1Config {
    index_roots: Option<Vec<String>>,
    exclude_dirs: Option<Vec<String>>,
    exclude_extensions: Option<Vec<String>>,
    skip_dot_dirs: Option<bool>,
    fallback_interval_secs: Option<u64>,
    hotkey: Option<String>,
    autostart: Option<bool>,
    hide_on_blur: Option<bool>,
}

const V1_KEYS: &[&str] = &[
    "index_roots",
    "exclude_dirs",
    "exclude_extensions",
    "skip_dot_dirs",
    "fallback_interval_secs",
    "hotkey",
    "autostart",
    "hide_on_blur",
];

fn backup_invalid_schema(dir: &Path, path: &Path, reason: &str) -> (Config, Option<String>) {
    let bak_path = dir.join("config.json.bak");
    if let Err(e) = std::fs::copy(path, &bak_path) {
        log::warn!(
            "[config] Could not back up invalid config from {} to {}: {e}",
            path.display(),
            bak_path.display()
        );
    }
    (
        Config::default(),
        Some(format!(
            "Could not parse config schema: {reason}. A backup was saved to {}. Using built-in defaults.",
            bak_path.display()
        )),
    )
}

impl From<LegacyV1Config> for Config {
    fn from(v1: LegacyV1Config) -> Self {
        let mut cfg = Config::default();
        if let Some(roots) = v1.index_roots {
            cfg.crawler.roots = roots;
        }
        if let Some(dirs) = v1.exclude_dirs {
            cfg.crawler.exclude_dirs = dirs;
        }
        if let Some(exts) = v1.exclude_extensions {
            cfg.crawler.exclude_extensions = exts;
        }
        if let Some(skip) = v1.skip_dot_dirs {
            cfg.crawler.skip_dot_dirs = skip;
        }
        if let Some(fb) = v1.fallback_interval_secs {
            cfg.crawler.fallback_interval_secs = fb;
        }
        if let Some(hk) = v1.hotkey {
            cfg.general.hotkey = hk;
        }
        if let Some(as_launch) = v1.autostart {
            cfg.general.autostart = as_launch;
        }
        if let Some(hob) = v1.hide_on_blur {
            cfg.general.hide_on_blur = hob;
        }
        cfg.version = CURRENT_VERSION;
        cfg
    }
}

/// Load config from `config.json` in `dir`.
/// If the file is invalid JSON or has an invalid schema, falls back to defaults and keeps a `.bak` backup copy.
/// Migrates v1 configurations to v2 automatically without losing values.
pub fn load(dir: &Path) -> (Config, Option<String>) {
    let path = dir.join("config.json");

    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let d = Config::default();
            let warn = save(dir, &d)
                .err()
                .map(|we| format!("Could not write the default config: {we}"));
            return (d, warn);
        }
        Err(e) => {
            return (
                Config::default(),
                Some(format!("Could not read {}: {e}. Using built-in defaults.", path.display())),
            );
        }
    };

    let val: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            let bak_path = dir.join("config.json.bak");
            if let Err(copy_err) = std::fs::copy(&path, &bak_path) {
                log::warn!(
                    "[config] Could not back up malformed JSON from {} to {}: {copy_err}",
                    path.display(),
                    bak_path.display()
                );
            }
            return (
                Config::default(),
                Some(format!(
                    "Your config.json ({}) is not valid JSON for WayFinder: {e}. \
                     A backup was saved to {}. Built-in defaults are in use until it is fixed.",
                    path.display(),
                    bak_path.display()
                )),
            );
        }
    };

    let Some(obj) = val.as_object() else {
        return backup_invalid_schema(dir, &path, "expected a JSON object at top level");
    };

    let explicit_version = match obj.get("version") {
        None => None,
        Some(v) => match v.as_u64() {
            Some(n) if n <= u32::MAX as u64 => Some(n as u32),
            _ => return backup_invalid_schema(dir, &path, "invalid 'version' field"),
        },
    };

    let has_v1_shape = V1_KEYS.iter().any(|k| obj.contains_key(*k));
    let has_v2_section = obj.contains_key("crawler")
        || obj.contains_key("animations")
        || obj.contains_key("general");

    let (mut cfg, was_migrated) = match explicit_version {
        Some(1) => {
            if has_v2_section {
                return backup_invalid_schema(dir, &path, "version 1 config contains v2 sections");
            }
            match serde_json::from_value::<LegacyV1Config>(val) {
                Ok(v1) => (Config::from(v1), true),
                Err(e) => return backup_invalid_schema(dir, &path, &e.to_string()),
            }
        }
        None if has_v1_shape && !has_v2_section => {
            match serde_json::from_value::<LegacyV1Config>(val) {
                Ok(v1) => (Config::from(v1), true),
                Err(e) => return backup_invalid_schema(dir, &path, &e.to_string()),
            }
        }
        None | Some(CURRENT_VERSION) => {
            match serde_json::from_value::<Config>(val) {
                Ok(c) => (c, false),
                Err(e) => return backup_invalid_schema(dir, &path, &e.to_string()),
            }
        }
        Some(v) => {
            return backup_invalid_schema(dir, &path, &format!("unsupported config version {v}"));
        }
    };

    if let Err(e) = validate_bounds(&cfg) {
        return backup_invalid_schema(dir, &path, &e);
    }

    sanitize_extensions(&mut cfg.crawler.include_extensions);
    sanitize_extensions(&mut cfg.crawler.exclude_extensions);

    let mut warn = None;
    if was_migrated {
        if let Err(e) = save(dir, &cfg) {
            warn = Some(format!("Could not save the upgraded config: {e}"));
        } else {
            log::info!("[config] Upgraded config.json to version 2.");
        }
    }

    (cfg, warn)
}

/// Atomically write `config.json` to `dir` by writing to `config.json.tmp` first, then renaming.
pub fn save(dir: &Path, cfg: &Config) -> Result<(), String> {
    let path = dir.join("config.json");
    let tmp_path = dir.join("config.json.tmp");
    let text = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Could not serialise config: {e}"))?;
    std::fs::write(&tmp_path, text)
        .map_err(|e| format!("Could not write temporary config to {}: {}", tmp_path.display(), e))?;
    std::fs::rename(&tmp_path, &path)
        .map_err(|e| format!("Could not rename {} to {}: {}", tmp_path.display(), path.display(), e))
}

// ---------------------------------------------------------------------------
// Runtime helpers
// ---------------------------------------------------------------------------

/// Return the resolved index roots. If the user left `roots` empty,
/// use the home directory. Never panics.
pub fn resolved_roots(cfg: &Config) -> Vec<PathBuf> {
    if !cfg.crawler.roots.is_empty() {
        return cfg
            .crawler
            .roots
            .iter()
            .map(PathBuf::from)
            .collect();
    }
    // Default: home directory.
    match dirs::home_dir() {
        Some(h) => vec![h],
        None => {
            log::warn!("[config] Could not resolve home directory; no roots to index.");
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_default_config_matches_schema_v2() {
        let cfg = Config::default();
        assert_eq!(cfg.version, 2);
        assert!(cfg.crawler.roots.is_empty());
        assert_eq!(
            cfg.crawler.exclude_dirs,
            vec!["node_modules", ".git", "target"]
        );
        assert!(cfg.crawler.include_extensions.is_empty());
        assert_eq!(
            cfg.crawler.exclude_extensions,
            vec!["dll", "sys", "tmp", "log"]
        );
        assert!(!cfg.crawler.include_hidden);
        assert!(!cfg.crawler.follow_symlinks);
        assert_eq!(cfg.crawler.max_depth, None);
        assert!(cfg.crawler.watcher_enabled);

        assert!(cfg.animations.enabled);
        assert_eq!(cfg.animations.duration_ms, 150);
        assert_eq!(cfg.animations.stagger_ms, 20);
        assert_eq!(cfg.animations.easing, "ease-out");
        assert_eq!(cfg.animations.min_loading_screen_ms, 400);

        assert_eq!(cfg.general.hotkey, "Alt+Space");
        assert!(!cfg.general.autostart);
        assert!(cfg.general.hide_on_blur);
        assert_eq!(cfg.general.max_results, 8);
    }

    #[test]
    fn test_partial_json_deserialization_uses_defaults() {
        let partial_json = r#"{
            "animations": {
                "duration_ms": 300
            }
        }"#;

        let cfg: Config = serde_json::from_str(partial_json).expect("deserialize partial json");
        assert_eq!(cfg.version, 2);
        assert_eq!(cfg.animations.duration_ms, 300);
        assert_eq!(cfg.animations.stagger_ms, 20);
        assert_eq!(cfg.animations.easing, "ease-out");
        assert_eq!(cfg.general.hotkey, "Alt+Space");
        assert_eq!(cfg.general.max_results, 8);
        assert_eq!(cfg.crawler.exclude_dirs, vec!["node_modules", ".git", "target"]);
    }

    #[test]
    fn test_v1_migration_preserves_user_settings() {
        let v1_json = r#"{
            "version": 1,
            "hotkey": "Ctrl+Shift+F",
            "index_roots": ["C:\\Projects"],
            "exclude_dirs": ["custom_node_modules", "build"],
            "exclude_extensions": ["exe", "bin"],
            "skip_dot_dirs": false,
            "fallback_interval_secs": 1200,
            "hide_on_blur": false,
            "autostart": true
        }"#;

        let v1: LegacyV1Config = serde_json::from_str(v1_json).unwrap();
        let migrated = Config::from(v1);

        assert_eq!(migrated.version, 2);
        assert_eq!(migrated.crawler.roots, vec!["C:\\Projects"]);
        assert_eq!(migrated.crawler.exclude_dirs, vec!["custom_node_modules", "build"]);
        assert_eq!(migrated.crawler.exclude_extensions, vec!["exe", "bin"]);
        assert!(!migrated.crawler.skip_dot_dirs);
        assert_eq!(migrated.crawler.fallback_interval_secs, 1200);
        assert_eq!(migrated.general.hotkey, "Ctrl+Shift+F");
        assert!(migrated.general.autostart);
        assert!(!migrated.general.hide_on_blur);
        // New fields have v2 defaults
        assert_eq!(migrated.animations.duration_ms, 150);
        assert_eq!(migrated.general.max_results, 8);
    }

    #[test]
    fn test_invalid_json_creates_backup_and_loads_defaults() {
        let temp_dir = std::env::temp_dir().join(format!("wf_test_cfg_invalid_{}", std::process::id()));
        let _ = fs::create_dir_all(&temp_dir);
        let cfg_path = temp_dir.join("config.json");
        let bak_path = temp_dir.join("config.json.bak");
        fs::write(&cfg_path, "{ broken invalid json").unwrap();

        let (cfg, warn) = load(&temp_dir);
        assert_eq!(cfg.version, 2);
        assert!(warn.is_some());
        assert!(warn.unwrap().contains("is not valid JSON"));
        assert!(bak_path.exists());
        assert_eq!(fs::read_to_string(&bak_path).unwrap(), "{ broken invalid json");

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_atomic_save_writes_file_and_cleans_tmp() {
        let temp_dir = std::env::temp_dir().join(format!("wf_test_cfg_save_{}", std::process::id()));
        let _ = fs::create_dir_all(&temp_dir);
        let cfg = Config::default();

        save(&temp_dir, &cfg).expect("save config");
        assert!(temp_dir.join("config.json").exists());
        assert!(!temp_dir.join("config.json.tmp").exists());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_validation_rejects_out_of_range_values() {
        let mut cfg = Config::default();
        cfg.animations.duration_ms = 2500;
        assert!(validate_config(&mut cfg).is_err());

        let mut cfg = Config::default();
        cfg.animations.stagger_ms = 250;
        assert!(validate_config(&mut cfg).is_err());

        let mut cfg = Config::default();
        cfg.animations.min_loading_screen_ms = 3500;
        assert!(validate_config(&mut cfg).is_err());

        let mut cfg = Config::default();
        cfg.general.max_results = 0;
        assert!(validate_config(&mut cfg).is_err());

        let mut cfg = Config::default();
        cfg.general.max_results = 11;
        assert!(validate_config(&mut cfg).is_err());

        let mut cfg = Config::default();
        cfg.crawler.fallback_interval_secs = 0;
        assert!(validate_config(&mut cfg).is_err());

        let mut cfg = Config::default();
        cfg.general.hotkey = "   ".to_string();
        assert!(validate_config(&mut cfg).is_err());

        let mut cfg = Config::default();
        cfg.animations.easing = "invalid-curve".to_string();
        assert!(validate_config(&mut cfg).is_err());
    }

    #[test]
    fn test_validation_sanitizes_extensions() {
        let mut exts = vec![
            ".PNG".to_string(),
            " png ".to_string(),
            "..jpg".to_string(),
            ".sys".to_string(),
        ];
        sanitize_extensions(&mut exts);
        assert_eq!(exts, vec!["png", "jpg", "sys"]);
    }

    #[test]
    fn test_validation_deduplicates_and_drops_nested_roots() {
        let temp_dir = std::env::temp_dir().join(format!("wf_test_cfg_roots_{}", std::process::id()));
        let parent = temp_dir.join("parent");
        let child = parent.join("child");
        let sibling = temp_dir.join("sibling");
        let _ = fs::create_dir_all(&child);
        let _ = fs::create_dir_all(&sibling);

        let mut roots = vec![
            parent.to_string_lossy().to_string(),
            child.to_string_lossy().to_string(),
            sibling.to_string_lossy().to_string(),
            parent.to_string_lossy().to_string(), // duplicate
        ];

        validate_roots(&mut roots).expect("validate roots");
        assert_eq!(roots.len(), 2);
        assert!(!roots.iter().any(|r| paths::is_same_path_ci(Path::new(r), &child)));
        assert!(roots.iter().any(|r| paths::is_same_path_ci(Path::new(r), &parent)));
        assert!(roots.iter().any(|r| paths::is_same_path_ci(Path::new(r), &sibling)));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_apply_patch_updates_only_specified_fields() {
        let base = Config::default();
        let patch = serde_json::json!({
            "animations": {
                "duration_ms": 350
            },
            "general": {
                "max_results": 10
            }
        });

        let updated = apply_patch(&base, patch).expect("apply patch");
        assert_eq!(updated.animations.duration_ms, 350);
        assert_eq!(updated.animations.stagger_ms, 20); // untouched
        assert_eq!(updated.general.max_results, 10);
        assert_eq!(updated.general.hotkey, "Alt+Space"); // untouched
    }

    #[test]
    fn test_load_partial_v2_and_invalid_schemas() {
        let temp_dir = std::env::temp_dir().join(format!("wf_test_cfg_v2_partial_{}", std::process::id()));
        let _ = fs::create_dir_all(&temp_dir);
        let cfg_path = temp_dir.join("config.json");

        // Partial v2 object without crawler must NOT be treated as v1 or overwritten.
        let partial_v2 = r#"{"animations": {"duration_ms": 300}}"#;
        fs::write(&cfg_path, partial_v2).unwrap();
        let (cfg, warn) = load(&temp_dir);
        assert!(warn.is_none());
        assert_eq!(cfg.animations.duration_ms, 300);
        assert_eq!(fs::read_to_string(&cfg_path).unwrap(), partial_v2);

        // Non-object JSON string must be rejected with .bak and NOT overwrite config.json.
        fs::write(&cfg_path, r#""just a string""#).unwrap();
        let (cfg, warn) = load(&temp_dir);
        assert!(warn.is_some());
        assert_eq!(cfg.animations.duration_ms, 150);
        assert_eq!(fs::read_to_string(&cfg_path).unwrap(), r#""just a string""#);
        assert_eq!(
            fs::read_to_string(temp_dir.join("config.json.bak")).unwrap(),
            r#""just a string""#
        );

        // Out-of-bounds value in v2 must also be rejected cleanly.
        fs::write(&cfg_path, r#"{"version": 2, "animations": {"duration_ms": 9999}}"#).unwrap();
        let (cfg, warn) = load(&temp_dir);
        assert!(warn.is_some());
        assert_eq!(cfg.animations.duration_ms, 150);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_validate_roots_case_only_duplicates_keep_one_copy() {
        let temp_dir = std::env::temp_dir().join(format!("wf_test_cfg_case_{}", std::process::id()));
        let work = temp_dir.join("WorkCaseTest");
        let _ = fs::create_dir_all(&work);

        let upper = work.to_string_lossy().to_string();
        let lower = upper.to_lowercase();
        let mut roots = vec![upper.clone(), lower];

        validate_roots(&mut roots).expect("validate case-only duplicate roots");
        assert_eq!(roots.len(), 1);
        assert!(paths::is_same_path_ci(Path::new(&roots[0]), &work));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_apply_patch_allows_unrelated_edits_when_saved_root_offline() {
        let mut base = Config::default();
        let offline_root = r"Z:\NonExistentOfflineArchive12345".to_string();
        base.crawler.roots = vec![offline_root.clone()];

        // Editing animations while saved root is offline must succeed and preserve the root.
        let updated = apply_patch(
            &base,
            serde_json::json!({ "animations": { "duration_ms": 220 } }),
        )
        .expect("unrelated patch should succeed with offline root");
        assert_eq!(updated.animations.duration_ms, 220);
        assert_eq!(updated.crawler.roots, vec![offline_root.clone()]);

        // Adding a brand-new nonexistent root must still fail validation.
        let err = apply_patch(
            &base,
            serde_json::json!({
                "crawler": {
                    "roots": [offline_root, r"Z:\AlsoMissingRoot67890"]
                }
            }),
        );
        assert!(err.is_err());
    }

    #[test]
    fn test_nested_roots_kept_when_max_depth_is_set_and_version_patch_rejected() {
        let temp_dir = std::env::temp_dir().join(format!("wf_test_cfg_depth_{}", std::process::id()));
        let parent = temp_dir.join("work");
        let child = parent.join("project");
        let _ = fs::create_dir_all(&child);

        let base = Config::default();
        let updated = apply_patch(
            &base,
            serde_json::json!({
                "crawler": {
                    "roots": [
                        parent.to_string_lossy().to_string(),
                        child.to_string_lossy().to_string()
                    ],
                    "max_depth": 1
                }
            }),
        )
        .expect("bounded max_depth should retain child root");
        assert_eq!(updated.crawler.roots.len(), 2);

        let ver_err = apply_patch(&base, serde_json::json!({ "version": 1 }));
        assert!(ver_err.is_err());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
