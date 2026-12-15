//! Path resolution and data-directory management for the DroidExtend host.
//!
//! Everything the program writes lives in one data folder: the
//! `%DROIDEXTEND_HOME%` directory when that directory is usable, otherwise the
//! directory holding the running executable. This module also implements the
//! one-time migration from the pre-1.6.5 pointer layout
//! (`%LOCALAPPDATA%\DroidExtend\data_dir.txt` or the same file under the user
//! home directory) and cleanup of the scratch files older versions left in
//! `%TEMP%`.
//!
//! All path logic is driven by an explicit [`PathEnvironment`] so tests never
//! touch the real user profile, and [`PathResolver`] caches the resolved data
//! directory in a thread-safe cell.
//!
//! Unlike the old Python implementation, a failed migration keeps the pointer
//! file so the next start can retry instead of silently forgetting old data.

use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};

use crate::error::Result;

/// Name of the settings document inside the data directory.
pub const SETTINGS_FILE: &str = "settings.json";

/// Name of the application log inside the data directory.
pub const LOG_FILE: &str = "DroidExtend.log";

/// Probe file used by [`is_usable_data_dir`] to test write access.
pub const WRITE_PROBE_FILE: &str = ".de-write-test";

/// Home-relative directory of the pre-2.x settings layout.
pub const LEGACY_SETTINGS_DIR: &str = ".droidextend";

/// Directory name (under `%LOCALAPPDATA%` or the home directory) that held the
/// moved-data pointer in 1.6.5 and earlier.
pub const POINTER_DIR: &str = "DroidExtend";

/// Pointer file name that recorded a moved data directory.
pub const POINTER_FILE: &str = "data_dir.txt";

/// Subdirectory of the program directory that receives the boot log.
pub const BOOT_LOG_DIR: &str = "logs";

/// Primary boot log file name inside [`BOOT_LOG_DIR`].
pub const BOOT_LOG_FILE: &str = "boot.log";

/// Fallback boot log name written directly under the temp, home or program
/// directory.
pub const FALLBACK_BOOT_LOG_FILE: &str = "DroidExtend-boot.log";

/// Files that 1.6.5 and earlier stored in the moved data directory, in the
/// order they are migrated.
pub const OLD_DATA_FILES: [&str; 4] = [
    "settings.json",
    "DroidExtend.log",
    "vdd_off.log",
    "vdd_install.log",
];

/// Scratch items that 1.6.5 and earlier wrote into `%TEMP%`, in the order they
/// are cleaned.
pub const OLD_TEMP_ITEMS: [&str; 4] = [
    "droidextend_update",
    "droidextend_vdd_elevate.ps1",
    "droidextend_vdd_restart.ps1",
    "droidextend_vdd_toggle.ps1",
];

/// A single file or item operation that failed during migration or cleanup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFailure {
    /// Name of the item that failed.
    pub name: String,
    /// Human-readable error message.
    pub message: String,
}

/// Result of migrating data from the old pointer layout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataDirMigration {
    /// Pointer file that was inspected, if one existed.
    pub pointer_path: Option<PathBuf>,
    /// Directory the pointer pointed at, when its content was non-empty.
    pub source_dir: Option<PathBuf>,
    /// Directory the migration copied into (the resolved data directory).
    pub target_dir: Option<PathBuf>,
    /// File names copied from the old directory into the target directory.
    pub moved: Vec<String>,
    /// File names skipped because the target already had an entry with that name.
    pub skipped_existing: Vec<String>,
    /// File names skipped because the source did not contain them, or because no
    /// usable source directory existed.
    pub skipped_missing: Vec<String>,
    /// Failures recorded during the migration; when non-empty the pointer is kept.
    pub failed: Vec<FileFailure>,
    /// Whether the pointer file was removed.
    pub pointer_removed: bool,
    /// Error message from reading or removing the pointer, if that failed.
    pub pointer_error: Option<String>,
}

impl DataDirMigration {
    /// Returns `true` when at least one operation recorded a failure.
    #[must_use]
    pub fn has_failures(&self) -> bool {
        !self.failed.is_empty()
    }

    /// Returns `true` when a pointer existed and is still on disk after the
    /// migration, so a later start can retry.
    #[must_use]
    pub fn pointer_kept(&self) -> bool {
        self.pointer_path.is_some() && !self.pointer_removed
    }
}

/// Result of cleaning old scratch items from the temporary directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TempCleanReport {
    /// Temporary directory that was cleaned, or `None` when no temp directory
    /// was configured.
    pub temp_dir: Option<PathBuf>,
    /// Names of the old TEMP items that were removed.
    pub removed: Vec<String>,
    /// Items that could not be removed.
    pub failed: Vec<FileFailure>,
}

/// Snapshot of the process environment and program directory used by
/// [`PathResolver`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathEnvironment {
    /// Directory holding the running executable; used when no usable override
    /// exists.
    pub root: PathBuf,
    /// User home directory (`USERPROFILE` or `HOME`).
    pub home_dir: Option<PathBuf>,
    /// `%LOCALAPPDATA%` directory.
    pub local_app_data: Option<PathBuf>,
    /// Temporary directory (`TEMP` or `TMP`).
    pub temp_dir: Option<PathBuf>,
    /// `%DROIDEXTEND_HOME%` override for the data directory.
    pub env_data_dir: Option<PathBuf>,
}

impl PathEnvironment {
    /// Build an environment snapshot from the current process variables.
    ///
    /// Empty variable values are treated as unset.
    #[must_use]
    pub fn from_process(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            home_dir: first_env(&["USERPROFILE", "HOME"]),
            local_app_data: env_value("LOCALAPPDATA"),
            temp_dir: first_env(&["TEMP", "TMP"]),
            env_data_dir: env_value("DROIDEXTEND_HOME"),
        }
    }
}

/// Resolves data, settings, log, pointer and boot-log paths.
///
/// The resolved data directory is cached in a thread-safe cell shared by clones,
/// matching the old Python process-wide cache.
#[derive(Debug, Clone)]
pub struct PathResolver {
    env: PathEnvironment,
    data_dir_cache: Arc<OnceLock<PathBuf>>,
}

impl PathResolver {
    /// Create a resolver from an explicit environment snapshot.
    #[must_use]
    pub fn new(env: PathEnvironment) -> Self {
        Self {
            env,
            data_dir_cache: Arc::new(OnceLock::new()),
        }
    }

    /// Create a resolver from the current process environment, rooted at
    /// [`program_dir`].
    #[must_use]
    pub fn from_process() -> Self {
        Self::new(PathEnvironment::from_process(program_dir()))
    }

    /// The program directory used when no usable data-directory override exists.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.env.root
    }

    /// The directory holding settings, logs and scratch files.
    ///
    /// `%DROIDEXTEND_HOME%` wins when it is an existing, writable directory;
    /// the returned path is made absolute and lexically normalized without
    /// requiring `canonicalize` to succeed. Otherwise the program directory is
    /// returned. The override directory is never created.
    #[must_use]
    pub fn data_dir(&self) -> PathBuf {
        self.data_dir_cache
            .get_or_init(|| self.resolve_data_dir())
            .clone()
    }

    fn resolve_data_dir(&self) -> PathBuf {
        if let Some(candidate) = &self.env.env_data_dir {
            if is_usable_data_dir(candidate) {
                return absolute_path(candidate);
            }
        }
        self.env.root.clone()
    }

    /// Path of `settings.json` inside [`Self::data_dir`].
    #[must_use]
    pub fn settings_path(&self) -> PathBuf {
        self.data_dir().join(SETTINGS_FILE)
    }

    /// Path of the application log inside [`Self::data_dir`].
    #[must_use]
    pub fn log_path(&self) -> PathBuf {
        self.data_dir().join(LOG_FILE)
    }

    /// Path of the legacy `~/.droidextend/settings.json`, when a home directory
    /// is known.
    #[must_use]
    pub fn legacy_settings_path(&self) -> Option<PathBuf> {
        self.env
            .home_dir
            .as_ref()
            .map(|home| home.join(LEGACY_SETTINGS_DIR).join(SETTINGS_FILE))
    }

    /// Candidate pointer files in priority order: local app data first, then
    /// the home directory. Duplicates (by normalized, case-folded path on
    /// Windows) are removed.
    #[must_use]
    pub fn pointer_candidates(&self) -> Vec<PathBuf> {
        let mut candidates = Vec::new();
        let mut seen = Vec::new();
        for base in [
            self.env.local_app_data.as_deref(),
            self.env.home_dir.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            let candidate = base.join(POINTER_DIR).join(POINTER_FILE);
            let key = normcase_key(&candidate);
            if !seen.contains(&key) {
                seen.push(key);
                candidates.push(candidate);
            }
        }
        candidates
    }

    /// The first existing pointer file among [`Self::pointer_candidates`].
    #[must_use]
    pub fn old_data_pointer(&self) -> Option<PathBuf> {
        self.pointer_candidates()
            .into_iter()
            .find(|candidate| candidate.exists())
    }

    /// Candidate boot-log locations: `root/logs/boot.log` first, then
    /// `DroidExtend-boot.log` under the temp directory (falling back to the home
    /// directory or the program directory).
    #[must_use]
    pub fn boot_log_candidates(&self) -> Vec<PathBuf> {
        let primary = self.env.root.join(BOOT_LOG_DIR).join(BOOT_LOG_FILE);
        let fallback_base = self
            .env
            .temp_dir
            .as_deref()
            .or(self.env.home_dir.as_deref())
            .unwrap_or(self.env.root.as_path());
        let fallback = fallback_base.join(FALLBACK_BOOT_LOG_FILE);
        vec![primary, fallback]
    }

    /// Remove the old scratch items from the configured temporary directory.
    #[must_use]
    pub fn clean_old_temp(&self) -> TempCleanReport {
        let mut report = TempCleanReport::default();
        let Some(temp_dir) = self.env.temp_dir.clone() else {
            return report;
        };
        report.temp_dir = Some(temp_dir.clone());
        for name in OLD_TEMP_ITEMS {
            let path = temp_dir.join(name);
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(err) => {
                    report.failed.push(FileFailure {
                        name: name.to_string(),
                        message: err.to_string(),
                    });
                    continue;
                }
            };
            let outcome = if metadata.file_type().is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            match outcome {
                Ok(()) => report.removed.push(name.to_string()),
                Err(err) => report.failed.push(FileFailure {
                    name: name.to_string(),
                    message: err.to_string(),
                }),
            }
        }
        report
    }

    /// Copy data from the directory recorded in the old pointer file into the
    /// current data directory, then remove the pointer.
    ///
    /// The old files are copied, never moved. An existing target file is never
    /// overwritten. When any copy fails the pointer is kept so the next start
    /// can retry; the report records what happened.
    pub fn migrate_old_data_dir(&self) -> Result<DataDirMigration> {
        let target_dir = self.data_dir();
        let mut report = DataDirMigration {
            target_dir: Some(target_dir.clone()),
            ..DataDirMigration::default()
        };

        let Some(pointer_path) = self.old_data_pointer() else {
            return Ok(report);
        };
        report.pointer_path = Some(pointer_path.clone());

        let raw = match std::fs::read(&pointer_path) {
            Ok(bytes) => bytes,
            Err(err) => {
                Self::record_pointer_read_failure(&mut report, err.to_string());
                return Ok(report);
            }
        };
        let text = match String::from_utf8(raw) {
            Ok(text) => text,
            Err(err) => {
                Self::record_pointer_read_failure(&mut report, err.to_string());
                return Ok(report);
            }
        };
        let old_text = text.strip_prefix('\u{feff}').unwrap_or(&text).trim();
        if old_text.is_empty() {
            record_all_missing(&mut report);
            Self::remove_pointer(&pointer_path, &mut report);
            return Ok(report);
        }

        let old_dir = PathBuf::from(old_text);
        report.source_dir = Some(old_dir.clone());
        if !old_dir.is_dir() {
            record_all_missing(&mut report);
            Self::remove_pointer(&pointer_path, &mut report);
            return Ok(report);
        }
        if normcase_key(&old_dir) == normcase_key(&target_dir) {
            Self::remove_pointer(&pointer_path, &mut report);
            return Ok(report);
        }

        if !target_dir.is_dir() {
            if let Err(err) = std::fs::create_dir_all(&target_dir) {
                report.failed.push(FileFailure {
                    name: "target_dir".to_string(),
                    message: err.to_string(),
                });
            }
        }

        for name in OLD_DATA_FILES {
            let source = old_dir.join(name);
            let target = target_dir.join(name);
            let metadata = match std::fs::metadata(&source) {
                Ok(metadata) => metadata,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    report.skipped_missing.push(name.to_string());
                    continue;
                }
                Err(err) => {
                    report.failed.push(FileFailure {
                        name: name.to_string(),
                        message: err.to_string(),
                    });
                    continue;
                }
            };
            if !metadata.is_file() {
                report.failed.push(FileFailure {
                    name: name.to_string(),
                    message: "source is not a regular file".to_string(),
                });
                continue;
            }
            if std::fs::symlink_metadata(&target).is_ok() {
                report.skipped_existing.push(name.to_string());
                continue;
            }
            match std::fs::copy(&source, &target) {
                Ok(_) => report.moved.push(name.to_string()),
                Err(err) => report.failed.push(FileFailure {
                    name: name.to_string(),
                    message: err.to_string(),
                }),
            }
        }

        if report.failed.is_empty() {
            Self::remove_pointer(&pointer_path, &mut report);
        }
        Ok(report)
    }

    fn record_pointer_read_failure(report: &mut DataDirMigration, message: String) {
        report.failed.push(FileFailure {
            name: POINTER_FILE.to_string(),
            message: message.clone(),
        });
        report.pointer_error = Some(message);
    }

    fn remove_pointer(pointer_path: &Path, report: &mut DataDirMigration) {
        match std::fs::remove_file(pointer_path) {
            Ok(()) => {
                report.pointer_removed = true;
                report.pointer_error = None;
            }
            Err(err) => {
                report.pointer_removed = false;
                report.pointer_error = Some(err.to_string());
            }
        }
    }
}

/// Returns the directory holding the running executable as an absolute path.
///
/// Falls back to the current working directory when the executable path cannot
/// be determined. Never panics.
#[must_use]
pub fn program_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if !parent.as_os_str().is_empty() {
                return absolute_path(parent);
            }
        }
    }
    match std::env::current_dir() {
        Ok(cwd) => absolute_path(&cwd),
        Err(_) => PathBuf::from("."),
    }
}

/// Returns `true` when `path` is a directory we can write into.
///
/// The check creates, writes and deletes `path/.de-write-test`. It never creates
/// the directory itself and never panics; a missing path, a non-directory or a
/// failed probe all return `false`. The probe file is removed on a best-effort
/// basis whether or not the write succeeded.
#[must_use]
pub fn is_usable_data_dir(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    let probe = path.join(WRITE_PROBE_FILE);
    let write_ok = match std::fs::File::create(&probe) {
        Ok(mut file) => file.write_all(b"probe").and_then(|()| file.flush()).is_ok(),
        Err(_) => false,
    };
    let remove_ok = std::fs::remove_file(&probe).is_ok();
    write_ok && remove_ok
}

fn record_all_missing(report: &mut DataDirMigration) {
    for name in OLD_DATA_FILES {
        report.skipped_missing.push(name.to_string());
    }
}

fn env_value(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn first_env(names: &[&str]) -> Option<PathBuf> {
    names.iter().copied().find_map(env_value)
}

fn absolute_path(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => return normalize_path(path),
        }
    };
    normalize_path(&absolute)
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    let _ = normalized.pop();
                } else if !path.is_absolute() {
                    normalized.push(component.as_os_str());
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

#[cfg(windows)]
fn normcase_key(path: &Path) -> String {
    absolute_path(path).to_string_lossy().to_lowercase()
}

#[cfg(not(windows))]
fn normcase_key(path: &Path) -> String {
    absolute_path(path).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(tag: &str) -> Self {
            let id = NEXT_TEST_DIR.fetch_add(1, Ordering::SeqCst);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "dx-core-paths-{tag}-{}-{id}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap_or_else(|err| {
                panic!(
                    "create test dir {} (temp={}): {err}",
                    path.display(),
                    std::env::temp_dir().display()
                )
            });
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn child(&self, relative: &str) -> PathBuf {
            self.path.join(relative)
        }

        fn make_dir(&self, relative: &str) -> PathBuf {
            let path = self.child(relative);
            fs::create_dir_all(&path).expect("create test directory");
            path
        }

        fn write(&self, relative: &str, content: &[u8]) -> PathBuf {
            let path = self.child(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent directory");
            }
            fs::write(&path, content).expect("write test file");
            path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn base_env(root: &Path) -> PathEnvironment {
        PathEnvironment {
            root: root.to_path_buf(),
            home_dir: None,
            local_app_data: None,
            temp_dir: None,
            env_data_dir: None,
        }
    }

    fn pointer_path(local_app_data: &Path) -> PathBuf {
        local_app_data.join(POINTER_DIR).join(POINTER_FILE)
    }

    fn write_pointer(local_app_data: &Path, target: impl AsRef<Path>) -> PathBuf {
        let path = pointer_path(local_app_data);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create pointer dir");
        }
        fs::write(&path, target.as_ref().to_string_lossy().as_bytes()).expect("write pointer");
        path
    }

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn usable_data_dir_accepts_writable_directory_without_residue() {
        let dir = TestDir::new("usable");
        let probe = dir.path().join(WRITE_PROBE_FILE);
        assert!(is_usable_data_dir(dir.path()));
        assert!(!probe.exists());
    }

    #[test]
    fn usable_data_dir_rejects_missing_path_and_does_not_create_it() {
        let dir = TestDir::new("usable-missing");
        let missing = dir.child("not-there");
        assert!(!is_usable_data_dir(&missing));
        assert!(!missing.exists());
    }

    #[test]
    fn usable_data_dir_rejects_file_path() {
        let dir = TestDir::new("usable-file");
        let file = dir.write("plain.txt", b"x");
        assert!(!is_usable_data_dir(&file));
        assert_eq!(fs::read(&file).expect("read file"), b"x");
    }

    #[test]
    fn usable_data_dir_rejects_blocked_probe() {
        let dir = TestDir::new("usable-blocked");
        let env_dir = dir.make_dir("env");
        let probe_dir = env_dir.join(WRITE_PROBE_FILE);
        fs::create_dir_all(&probe_dir).expect("create probe blocker");
        assert!(!is_usable_data_dir(&env_dir));
        assert!(probe_dir.is_dir());
    }

    #[test]
    fn data_dir_adopts_usable_env_dir_and_normalizes_it() {
        let dir = TestDir::new("data-adopt");
        let root = dir.make_dir("root");
        let env_dir = dir.make_dir("env");
        let _nested = dir.make_dir("env/sub");
        let resolver = PathResolver::new(PathEnvironment {
            env_data_dir: Some(env_dir.clone()),
            ..base_env(&root)
        });
        assert_eq!(resolver.root(), root.as_path());
        let got = resolver.data_dir();
        assert_eq!(got, env_dir);
        assert!(got.is_absolute());
        assert_eq!(resolver.settings_path(), env_dir.join(SETTINGS_FILE));
        assert_eq!(resolver.log_path(), env_dir.join(LOG_FILE));
        assert!(!env_dir.join(WRITE_PROBE_FILE).exists());

        let messy = env_dir.join("sub").join("..");
        let messy_resolver = PathResolver::new(PathEnvironment {
            env_data_dir: Some(messy),
            ..base_env(&root)
        });
        assert_eq!(messy_resolver.data_dir(), env_dir);
    }

    #[test]
    fn data_dir_falls_back_to_root_when_env_dir_is_unusable() {
        let dir = TestDir::new("data-fallback");
        let root = dir.make_dir("root");

        let missing = dir.child("missing-env");
        let missing_resolver = PathResolver::new(PathEnvironment {
            env_data_dir: Some(missing.clone()),
            ..base_env(&root)
        });
        assert_eq!(missing_resolver.data_dir(), root);
        assert!(!missing.exists());

        let file = dir.write("env-file", b"x");
        let file_resolver = PathResolver::new(PathEnvironment {
            env_data_dir: Some(file),
            ..base_env(&root)
        });
        assert_eq!(file_resolver.data_dir(), root);

        let blocked = dir.make_dir("blocked-env");
        let probe_dir = blocked.join(WRITE_PROBE_FILE);
        fs::create_dir_all(&probe_dir).expect("create probe blocker");
        let blocked_resolver = PathResolver::new(PathEnvironment {
            env_data_dir: Some(blocked.clone()),
            ..base_env(&root)
        });
        assert_eq!(blocked_resolver.data_dir(), root);
        assert!(probe_dir.is_dir());
        assert_eq!(blocked_resolver.settings_path(), root.join(SETTINGS_FILE));
    }

    #[test]
    fn data_dir_cache_is_stable_and_shared_with_clones() {
        let dir = TestDir::new("data-cache");
        let root = dir.make_dir("root");
        let env_dir = dir.make_dir("env");
        let resolver = PathResolver::new(PathEnvironment {
            env_data_dir: Some(env_dir.clone()),
            ..base_env(&root)
        });
        let clone = resolver.clone();
        let first = resolver.data_dir();
        assert_eq!(first, env_dir);
        fs::remove_dir_all(&env_dir).expect("remove env dir");
        assert_eq!(resolver.data_dir(), env_dir);
        assert_eq!(clone.data_dir(), env_dir);
    }

    #[test]
    fn data_dir_cache_is_thread_safe() {
        let dir = TestDir::new("data-threads");
        let root = dir.make_dir("root");
        let env_dir = dir.make_dir("env");
        let resolver = PathResolver::new(PathEnvironment {
            env_data_dir: Some(env_dir.clone()),
            ..base_env(&root)
        });
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let clone = resolver.clone();
                std::thread::spawn(move || clone.data_dir())
            })
            .collect();
        for handle in handles {
            assert_eq!(handle.join().expect("thread"), env_dir);
        }
    }

    #[test]
    fn paths_join_data_dir_and_legacy_path() {
        let dir = TestDir::new("paths-join");
        let root = dir.make_dir("root");
        let home = dir.make_dir("home");
        let resolver = PathResolver::new(PathEnvironment {
            home_dir: Some(home.clone()),
            ..base_env(&root)
        });
        assert_eq!(resolver.settings_path(), root.join(SETTINGS_FILE));
        assert_eq!(resolver.log_path(), root.join(LOG_FILE));
        assert_eq!(
            resolver.legacy_settings_path(),
            Some(home.join(LEGACY_SETTINGS_DIR).join(SETTINGS_FILE))
        );
        let without_home = PathResolver::new(base_env(&root));
        assert_eq!(without_home.legacy_settings_path(), None);
    }

    #[test]
    fn pointer_candidates_order_and_dedup() {
        let dir = TestDir::new("pointer-candidates");
        let root = dir.make_dir("root");
        let home = dir.make_dir("home");
        let local = dir.make_dir("local");

        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            home_dir: Some(home.clone()),
            ..base_env(&root)
        });
        assert_eq!(
            resolver.pointer_candidates(),
            vec![
                local.join(POINTER_DIR).join(POINTER_FILE),
                home.join(POINTER_DIR).join(POINTER_FILE),
            ]
        );

        let dedup = PathResolver::new(PathEnvironment {
            local_app_data: Some(home.clone()),
            home_dir: Some(home.clone()),
            ..base_env(&root)
        });
        assert_eq!(
            dedup.pointer_candidates(),
            vec![home.join(POINTER_DIR).join(POINTER_FILE)]
        );

        let only_home = PathResolver::new(PathEnvironment {
            home_dir: Some(home.clone()),
            ..base_env(&root)
        });
        assert_eq!(
            only_home.pointer_candidates(),
            vec![home.join(POINTER_DIR).join(POINTER_FILE)]
        );

        let only_local = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        assert_eq!(
            only_local.pointer_candidates(),
            vec![local.join(POINTER_DIR).join(POINTER_FILE)]
        );

        let none = PathResolver::new(base_env(&root));
        assert!(none.pointer_candidates().is_empty());

        #[cfg(windows)]
        {
            let upper = PathBuf::from(home.to_string_lossy().to_uppercase());
            let case_dedup = PathResolver::new(PathEnvironment {
                local_app_data: Some(upper),
                home_dir: Some(home.clone()),
                ..base_env(&root)
            });
            assert_eq!(case_dedup.pointer_candidates().len(), 1);
        }
    }

    #[test]
    fn old_data_pointer_prefers_first_existing_candidate() {
        let dir = TestDir::new("old-pointer");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let home = dir.make_dir("home");
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            home_dir: Some(home.clone()),
            ..base_env(&root)
        });
        assert_eq!(resolver.old_data_pointer(), None);

        let home_pointer = home.join(POINTER_DIR).join(POINTER_FILE);
        fs::create_dir_all(home_pointer.parent().expect("pointer parent"))
            .expect("create home pointer dir");
        fs::write(&home_pointer, "path").expect("write home pointer");
        assert_eq!(resolver.old_data_pointer(), Some(home_pointer.clone()));

        let local_pointer = write_pointer(&local, "path");
        assert_eq!(resolver.old_data_pointer(), Some(local_pointer));
    }

    #[test]
    fn boot_log_candidates_with_and_without_temp() {
        let dir = TestDir::new("boot");
        let root = dir.make_dir("root");
        let home = dir.make_dir("home");
        let temp = dir.make_dir("temp");
        let primary = root.join(BOOT_LOG_DIR).join(BOOT_LOG_FILE);

        let with_temp = PathResolver::new(PathEnvironment {
            home_dir: Some(home.clone()),
            temp_dir: Some(temp.clone()),
            ..base_env(&root)
        });
        assert_eq!(
            with_temp.boot_log_candidates(),
            vec![primary.clone(), temp.join(FALLBACK_BOOT_LOG_FILE)]
        );

        let with_home = PathResolver::new(PathEnvironment {
            home_dir: Some(home.clone()),
            ..base_env(&root)
        });
        assert_eq!(
            with_home.boot_log_candidates(),
            vec![primary.clone(), home.join(FALLBACK_BOOT_LOG_FILE)]
        );

        let bare = PathResolver::new(base_env(&root));
        assert_eq!(
            bare.boot_log_candidates(),
            vec![primary, root.join(FALLBACK_BOOT_LOG_FILE)]
        );
    }

    #[test]
    fn absolute_path_and_normcase_normalization() {
        let cwd = std::env::current_dir().expect("current dir");
        let relative = absolute_path(Path::new("relative/../other/file"));
        assert_eq!(relative, normalize_path(&cwd.join("other/file")));
        assert!(relative.is_absolute());

        let trailing = absolute_path(&cwd.join(".").join("sub").join(".."));
        assert_eq!(trailing, normalize_path(&cwd));
        assert_eq!(
            normalize_path(Path::new("a/../../b")),
            PathBuf::from("../b")
        );

        #[cfg(windows)]
        {
            assert_eq!(
                absolute_path(Path::new(r"C:\Temp\a\..\b\.\c")),
                PathBuf::from(r"C:\Temp\b\c")
            );
            assert_eq!(
                normcase_key(Path::new(r"C:\Temp\Data")),
                normcase_key(Path::new(r"c:/temp/data/"))
            );
            assert_ne!(
                normcase_key(Path::new(r"C:\Temp\Data")),
                normcase_key(Path::new(r"C:\Temp\Other"))
            );
        }
        #[cfg(not(windows))]
        {
            assert_eq!(
                normcase_key(Path::new("/tmp/Data")),
                normcase_key(Path::new("/tmp/Data"))
            );
            assert_ne!(
                normcase_key(Path::new("/tmp/Data")),
                normcase_key(Path::new("/tmp/data"))
            );
        }
    }

    #[test]
    fn env_lookup_prefers_first_non_empty_value() {
        let first = format!("DX_PATHS_TEST_FIRST_{}", std::process::id());
        let second = format!("DX_PATHS_TEST_SECOND_{}", std::process::id());
        std::env::remove_var(&first);
        std::env::remove_var(&second);
        assert_eq!(first_env(&[first.as_str(), second.as_str()]), None);

        std::env::set_var(&first, "");
        std::env::set_var(&second, "fallback");
        assert_eq!(env_value(&first), None);
        assert_eq!(
            first_env(&[first.as_str(), second.as_str()]),
            Some(PathBuf::from("fallback"))
        );

        std::env::set_var(&first, "primary");
        assert_eq!(
            first_env(&[first.as_str(), second.as_str()]),
            Some(PathBuf::from("primary"))
        );

        std::env::remove_var(&first);
        std::env::remove_var(&second);
    }

    #[test]
    fn from_process_keeps_given_root() {
        let dir = TestDir::new("from-process");
        let env = PathEnvironment::from_process(dir.path());
        assert_eq!(env.root, dir.path());
    }

    #[test]
    fn program_dir_is_absolute_existing_directory() {
        let dir = program_dir();
        assert!(dir.is_absolute());
        assert!(dir.is_dir());
        let resolver = PathResolver::from_process();
        assert_eq!(resolver.root(), dir.as_path());
    }

    #[test]
    fn migrate_without_pointer_is_noop() {
        let dir = TestDir::new("migrate-noop");
        let root = dir.make_dir("root");
        let resolver = PathResolver::new(base_env(&root));
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(
            report,
            DataDirMigration {
                target_dir: Some(root.clone()),
                ..DataDirMigration::default()
            }
        );
        assert!(!report.pointer_removed);
        assert!(!report.pointer_kept());
        assert!(!report.has_failures());
        assert!(fs::read_dir(&root).expect("read root").next().is_none());
    }

    #[test]
    fn migrate_copies_old_files_and_removes_pointer() {
        let dir = TestDir::new("migrate-happy");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        for name in OLD_DATA_FILES {
            fs::write(old.join(name), format!("content-{name}")).expect("write old file");
        }
        fs::write(old.join("other.txt"), "ignore").expect("write unrelated file");
        let pointer = write_pointer(&local, &old);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.pointer_path, Some(pointer.clone()));
        assert_eq!(report.source_dir, Some(old.clone()));
        assert_eq!(report.target_dir, Some(root.clone()));
        assert_eq!(report.moved, names(&OLD_DATA_FILES));
        assert!(report.skipped_existing.is_empty());
        assert!(report.skipped_missing.is_empty());
        assert!(report.failed.is_empty());
        assert!(report.pointer_removed);
        assert!(!report.pointer_kept());
        assert!(!report.has_failures());
        assert!(!pointer.exists());
        for name in OLD_DATA_FILES {
            assert_eq!(
                fs::read_to_string(root.join(name)).expect("read target"),
                format!("content-{name}")
            );
            assert_eq!(
                fs::read_to_string(old.join(name)).expect("read source"),
                format!("content-{name}")
            );
        }
        assert!(!root.join("other.txt").exists());
        assert_eq!(
            fs::read_to_string(old.join("other.txt")).expect("read unrelated"),
            "ignore"
        );
    }

    #[test]
    fn migrate_skips_existing_target_files_without_overwriting() {
        let dir = TestDir::new("migrate-existing");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        fs::write(old.join("settings.json"), "old-settings").expect("write old settings");
        fs::write(old.join("DroidExtend.log"), "old-log").expect("write old log");
        fs::write(root.join("settings.json"), "new-settings").expect("write target settings");
        let pointer = write_pointer(&local, &old);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.skipped_existing, vec!["settings.json".to_string()]);
        assert_eq!(report.moved, vec!["DroidExtend.log".to_string()]);
        assert_eq!(
            report.skipped_missing,
            vec!["vdd_off.log".to_string(), "vdd_install.log".to_string()]
        );
        assert!(report.failed.is_empty());
        assert!(report.pointer_removed);
        assert!(!pointer.exists());
        assert_eq!(
            fs::read_to_string(root.join("settings.json")).expect("read target settings"),
            "new-settings"
        );
        assert_eq!(
            fs::read_to_string(root.join("DroidExtend.log")).expect("read target log"),
            "old-log"
        );
        assert_eq!(
            fs::read_to_string(old.join("settings.json")).expect("read old settings"),
            "old-settings"
        );
    }

    #[test]
    fn migrate_records_missing_sources_and_removes_pointer() {
        let dir = TestDir::new("migrate-missing");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        fs::write(old.join("settings.json"), "settings").expect("write old settings");
        let pointer = write_pointer(&local, &old);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.moved, vec!["settings.json".to_string()]);
        assert_eq!(
            report.skipped_missing,
            vec![
                "DroidExtend.log".to_string(),
                "vdd_off.log".to_string(),
                "vdd_install.log".to_string(),
            ]
        );
        assert!(report.failed.is_empty());
        assert!(report.pointer_removed);
        assert!(!pointer.exists());
    }

    #[test]
    fn migrate_same_directory_removes_pointer_without_copying() {
        let dir = TestDir::new("migrate-same");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        let _sub = dir.make_dir("old/sub");
        fs::write(old.join(SETTINGS_FILE), "keep").expect("write old settings");
        let messy = format!(
            "{}{}sub{}..",
            old.display(),
            std::path::MAIN_SEPARATOR,
            std::path::MAIN_SEPARATOR
        );
        let pointer = write_pointer(&local, &messy);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            env_data_dir: Some(old.clone()),
            ..base_env(&root)
        });
        assert_eq!(resolver.data_dir(), old);
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.source_dir, Some(PathBuf::from(&messy)));
        assert!(report.moved.is_empty());
        assert!(report.skipped_existing.is_empty());
        assert!(report.skipped_missing.is_empty());
        assert!(report.failed.is_empty());
        assert!(report.pointer_removed);
        assert!(!report.has_failures());
        assert!(!pointer.exists());
        assert_eq!(
            fs::read_to_string(old.join(SETTINGS_FILE)).expect("read old settings"),
            "keep"
        );
        assert!(!root.join(SETTINGS_FILE).exists());
    }

    #[cfg(windows)]
    #[test]
    fn migrate_same_directory_ignores_case_on_windows() {
        let dir = TestDir::new("migrate-same-case");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        fs::write(old.join(SETTINGS_FILE), "keep").expect("write old settings");
        let upper = PathBuf::from(old.to_string_lossy().to_uppercase());
        let pointer = write_pointer(&local, &upper);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            env_data_dir: Some(old.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert!(report.moved.is_empty());
        assert!(report.skipped_existing.is_empty());
        assert!(report.skipped_missing.is_empty());
        assert!(report.failed.is_empty());
        assert!(report.pointer_removed);
        assert!(!pointer.exists());
        assert_eq!(
            fs::read_to_string(old.join(SETTINGS_FILE)).expect("read old settings"),
            "keep"
        );
    }

    #[test]
    fn migrate_empty_pointer_removes_pointer_without_failures() {
        let dir = TestDir::new("migrate-empty");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let pointer = pointer_path(&local);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        for content in ["", "   \r\n\t "] {
            write_pointer(&local, content);
            let report = resolver.migrate_old_data_dir().expect("migration ok");
            assert_eq!(report.pointer_path, Some(pointer.clone()));
            assert_eq!(report.source_dir, None);
            assert_eq!(report.target_dir, Some(root.clone()));
            assert!(report.moved.is_empty());
            assert!(report.skipped_existing.is_empty());
            assert_eq!(report.skipped_missing, names(&OLD_DATA_FILES));
            assert!(report.failed.is_empty());
            assert!(report.pointer_error.is_none());
            assert!(report.pointer_removed);
            assert!(!report.pointer_kept());
            assert!(!pointer.exists());
        }
    }

    #[test]
    fn migrate_missing_source_directory_removes_pointer() {
        let dir = TestDir::new("migrate-missing-dir");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let missing = dir.child("missing-old");
        let pointer = write_pointer(&local, &missing);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.source_dir, Some(missing));
        assert!(report.moved.is_empty());
        assert_eq!(report.skipped_missing, names(&OLD_DATA_FILES));
        assert!(report.failed.is_empty());
        assert!(report.pointer_error.is_none());
        assert!(report.pointer_removed);
        assert!(!report.pointer_kept());
        assert!(!pointer.exists());
    }

    #[test]
    fn migrate_pointer_with_bom_and_whitespace_is_accepted() {
        let dir = TestDir::new("migrate-bom");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        fs::write(old.join(SETTINGS_FILE), "bom-settings").expect("write old settings");
        let pointer = pointer_path(&local);
        fs::create_dir_all(pointer.parent().expect("pointer parent")).expect("pointer dir");
        let content = format!("\u{feff}  \r\n{}\r\n\t", old.display());
        fs::write(&pointer, content.as_bytes()).expect("write pointer");
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.source_dir, Some(old.clone()));
        assert_eq!(report.moved, vec!["settings.json".to_string()]);
        assert!(report.failed.is_empty());
        assert!(report.pointer_removed);
        assert!(!pointer.exists());
        assert_eq!(
            fs::read_to_string(root.join("settings.json")).expect("read target"),
            "bom-settings"
        );
    }

    #[test]
    fn migrate_failure_keeps_pointer_and_reports_non_regular_source() {
        let dir = TestDir::new("migrate-fail-src");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        fs::create_dir_all(old.join("settings.json")).expect("make source directory");
        fs::write(old.join("DroidExtend.log"), "log").expect("write old log");
        let pointer = write_pointer(&local, &old);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(
            report.failed,
            vec![FileFailure {
                name: "settings.json".to_string(),
                message: "source is not a regular file".to_string(),
            }]
        );
        assert_eq!(report.moved, vec!["DroidExtend.log".to_string()]);
        assert_eq!(
            report.skipped_missing,
            vec!["vdd_off.log".to_string(), "vdd_install.log".to_string()]
        );
        assert!(!report.pointer_removed);
        assert!(report.pointer_kept());
        assert!(report.has_failures());
        assert!(report.pointer_error.is_none());
        assert!(pointer.exists());
        assert!(old.join("settings.json").is_dir());
        assert!(old.join("DroidExtend.log").exists());
    }

    #[test]
    fn migrate_pointer_directory_records_error_and_keeps_pointer() {
        let dir = TestDir::new("migrate-ptr-dir");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let pointer = pointer_path(&local);
        fs::create_dir_all(&pointer).expect("create pointer directory");
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.pointer_path, Some(pointer.clone()));
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].name, POINTER_FILE);
        assert!(!report.failed[0].message.is_empty());
        assert!(report.pointer_error.is_some());
        assert!(!report.pointer_removed);
        assert!(report.pointer_kept());
        assert!(report.has_failures());
        assert!(pointer.is_dir());
    }

    #[test]
    fn migrate_invalid_utf8_pointer_records_error_and_keeps_pointer() {
        let dir = TestDir::new("migrate-bad-utf8");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let pointer = pointer_path(&local);
        fs::create_dir_all(pointer.parent().expect("pointer parent")).expect("pointer dir");
        fs::write(&pointer, [0xFFu8, 0xFE, 0x80]).expect("write invalid pointer");
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].name, POINTER_FILE);
        assert!(report.pointer_error.is_some());
        assert!(!report.pointer_removed);
        assert!(report.pointer_kept());
        assert!(pointer.exists());
    }

    #[test]
    fn migrate_creates_missing_target_directory() {
        let dir = TestDir::new("migrate-create-target");
        let root = dir.child("target/nested");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        for name in OLD_DATA_FILES {
            fs::write(old.join(name), name.as_bytes()).expect("write old file");
        }
        let pointer = write_pointer(&local, &old);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        assert!(!root.exists());
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.target_dir, Some(root.clone()));
        assert_eq!(report.moved, names(&OLD_DATA_FILES));
        assert!(report.failed.is_empty());
        assert!(report.pointer_removed);
        assert!(!pointer.exists());
        assert!(root.is_dir());
        for name in OLD_DATA_FILES {
            assert_eq!(
                fs::read(root.join(name)).expect("read target"),
                name.as_bytes()
            );
        }
    }

    #[test]
    fn migrate_target_creation_failure_keeps_pointer() {
        let dir = TestDir::new("migrate-target-fail");
        let blocker = dir.write("blocker", b"not a directory");
        let root = blocker.join("nested");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        fs::write(old.join(SETTINGS_FILE), "settings").expect("write old settings");
        let pointer = write_pointer(&local, &old);
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert!(report
            .failed
            .iter()
            .any(|failure| failure.name == "target_dir"));
        assert!(report.pointer_error.is_none());
        assert!(!report.pointer_removed);
        assert!(report.pointer_kept());
        assert!(pointer.exists());
        assert_eq!(
            fs::read_to_string(old.join(SETTINGS_FILE)).expect("read old settings"),
            "settings"
        );
    }

    #[test]
    fn migrate_uses_first_pointer_candidate_only() {
        let dir = TestDir::new("migrate-two-pointers");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let home = dir.make_dir("home");
        let local_old = dir.make_dir("local-old");
        let home_old = dir.make_dir("home-old");
        fs::write(local_old.join(SETTINGS_FILE), "from-local").expect("write local settings");
        fs::write(home_old.join(SETTINGS_FILE), "from-home").expect("write home settings");
        let local_pointer = write_pointer(&local, &local_old);
        let home_pointer = home.join(POINTER_DIR).join(POINTER_FILE);
        fs::create_dir_all(home_pointer.parent().expect("home pointer parent"))
            .expect("create home pointer dir");
        fs::write(&home_pointer, home_old.to_string_lossy().as_bytes())
            .expect("write home pointer");
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            home_dir: Some(home.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.source_dir, Some(local_old));
        assert_eq!(report.moved, vec![SETTINGS_FILE.to_string()]);
        assert_eq!(
            fs::read_to_string(root.join(SETTINGS_FILE)).expect("read target"),
            "from-local"
        );
        assert!(!local_pointer.exists());
        assert!(home_pointer.exists());
    }

    #[cfg(windows)]
    #[test]
    fn migrate_removal_failure_records_pointer_error_and_keeps_pointer() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = TestDir::new("migrate-remove-fail");
        let root = dir.make_dir("root");
        let local = dir.make_dir("local");
        let old = dir.make_dir("old");
        fs::write(old.join(SETTINGS_FILE), "settings").expect("write old settings");
        let pointer = write_pointer(&local, &old);
        // Keep a handle that allows reading but not deleting so the pointer can
        // be read yet its removal fails.
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(&pointer)
            .expect("lock pointer");
        let resolver = PathResolver::new(PathEnvironment {
            local_app_data: Some(local.clone()),
            ..base_env(&root)
        });
        let report = resolver.migrate_old_data_dir().expect("migration ok");
        assert_eq!(report.moved, vec![SETTINGS_FILE.to_string()]);
        assert!(report.failed.is_empty());
        assert!(!report.pointer_removed);
        assert!(report.pointer_kept());
        assert!(report.pointer_error.is_some());
        assert!(pointer.exists());
    }

    #[test]
    fn clean_temp_removes_old_items_and_keeps_unrelated() {
        let dir = TestDir::new("clean-temp");
        let root = dir.make_dir("root");
        let temp = dir.make_dir("temp");
        let update_dir = temp.join(OLD_TEMP_ITEMS[0]);
        fs::create_dir_all(update_dir.join("nested")).expect("create update dir");
        fs::write(update_dir.join("nested").join("file.txt"), "x").expect("write nested");
        for name in OLD_TEMP_ITEMS.iter().skip(1) {
            fs::write(temp.join(name), "script").expect("write temp script");
        }
        let unrelated_file = temp.join("unrelated.txt");
        fs::write(&unrelated_file, "keep").expect("write unrelated file");
        let unrelated_dir = temp.join("other_dir");
        fs::create_dir_all(&unrelated_dir).expect("create unrelated dir");
        fs::write(unrelated_dir.join("keep.txt"), "x").expect("write unrelated nested");
        let resolver = PathResolver::new(PathEnvironment {
            temp_dir: Some(temp.clone()),
            ..base_env(&root)
        });
        let report = resolver.clean_old_temp();
        assert_eq!(report.temp_dir, Some(temp.clone()));
        assert_eq!(report.removed, names(&OLD_TEMP_ITEMS));
        assert!(report.failed.is_empty());
        for name in OLD_TEMP_ITEMS {
            assert!(!temp.join(name).exists());
        }
        assert!(unrelated_file.exists());
        assert!(unrelated_dir.join("keep.txt").exists());
    }

    #[test]
    fn clean_temp_missing_items_and_no_temp_dir() {
        let dir = TestDir::new("clean-temp-missing");
        let root = dir.make_dir("root");
        let temp = dir.make_dir("temp");
        let unrelated = temp.join("unrelated.txt");
        fs::write(&unrelated, "keep").expect("write unrelated");
        let resolver = PathResolver::new(PathEnvironment {
            temp_dir: Some(temp.clone()),
            ..base_env(&root)
        });
        let report = resolver.clean_old_temp();
        assert_eq!(report.temp_dir, Some(temp));
        assert!(report.removed.is_empty());
        assert!(report.failed.is_empty());
        assert!(unrelated.exists());

        let no_temp = PathResolver::new(base_env(&root));
        assert_eq!(no_temp.clean_old_temp(), TempCleanReport::default());
    }

    #[cfg(windows)]
    #[test]
    fn clean_temp_records_failures() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = TestDir::new("clean-temp-fail");
        let root = dir.make_dir("root");
        let temp = dir.make_dir("temp");
        let item = temp.join("droidextend_vdd_toggle.ps1");
        fs::write(&item, "script").expect("write script");
        // Keep a handle without delete sharing so removing the item fails.
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&item)
            .expect("lock item");
        let resolver = PathResolver::new(PathEnvironment {
            temp_dir: Some(temp.clone()),
            ..base_env(&root)
        });
        let report = resolver.clean_old_temp();
        assert_eq!(report.temp_dir, Some(temp));
        assert!(report.removed.is_empty());
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].name, "droidextend_vdd_toggle.ps1");
        assert!(item.exists());
    }
}
