//! Locating the adb executable, the bundled APK and the scratch temp directory.
//!
//! The search order matches the legacy Python host (`host/paths.py:202-207` and
//! `244-248`). An explicit `--adb` path is handled by [`crate::adb::AdbConfig`]
//! before this module is consulted.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// File name of the adb executable on this platform.
#[cfg(windows)]
const ADB_EXE: &str = "adb.exe";
/// File name of the adb executable on this platform.
#[cfg(not(windows))]
const ADB_EXE: &str = "adb";

/// Locate the adb executable for `root`.
///
/// Candidates are checked in the legacy order and only existence is tested:
/// 1. `<root>/tools/platform-tools/<adb>`
/// 2. `adb` on `path_env` (`PATH` of the current process when `None`)
/// 3. `<root>/tools/sdk/platform-tools/<adb>`
#[must_use]
pub fn locate_adb(root: &Path, path_env: Option<&OsStr>) -> Option<PathBuf> {
    let bundled = root.join("tools").join("platform-tools").join(ADB_EXE);
    if bundled.exists() {
        return Some(bundled);
    }
    if let Some(from_path) = find_on_path(path_env) {
        return Some(from_path);
    }
    let sdk = root
        .join("tools")
        .join("sdk")
        .join("platform-tools")
        .join(ADB_EXE);
    if sdk.exists() {
        return Some(sdk);
    }
    None
}

/// Locate the bundled APK: `<root>/dist/DroidExtend.apk` first, then
/// `<root>/DroidExtend.apk`.
#[must_use]
pub fn locate_apk(root: &Path) -> Option<PathBuf> {
    let dist = root.join("dist").join("DroidExtend.apk");
    if dist.exists() {
        return Some(dist);
    }
    let root_apk = root.join("DroidExtend.apk");
    if root_apk.exists() {
        return Some(root_apk);
    }
    None
}

/// Default scratch directory for adb: `<root>/tools/tmp`.
#[must_use]
pub fn default_temp_dir(root: &Path) -> PathBuf {
    root.join("tools").join("tmp")
}

fn find_on_path(path_env: Option<&OsStr>) -> Option<PathBuf> {
    let value = match path_env {
        Some(value) => value.to_os_string(),
        None => std::env::var_os("PATH")?,
    };
    for dir in std::env::split_paths(&value) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(ADB_EXE);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempRoot {
        path: PathBuf,
    }

    impl TempRoot {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "dx-locator-test-{tag}-{}-{n}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp root");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, b"stub").expect("write stub");
    }

    #[test]
    fn empty_root_and_path_yield_none() {
        let root = TempRoot::new("empty");
        assert_eq!(locate_adb(root.path(), Some(OsStr::new(""))), None);
    }

    #[test]
    fn bundled_adb_wins_over_path_and_sdk() {
        let root = TempRoot::new("bundled");
        let bundled = root
            .path()
            .join("tools")
            .join("platform-tools")
            .join(ADB_EXE);
        let sdk = root
            .path()
            .join("tools")
            .join("sdk")
            .join("platform-tools")
            .join(ADB_EXE);
        let path_dir = root.path().join("path-dir");
        let from_path = path_dir.join(ADB_EXE);
        touch(&bundled);
        touch(&sdk);
        touch(&from_path);
        assert_eq!(
            locate_adb(root.path(), Some(path_dir.as_os_str())),
            Some(bundled)
        );
    }

    #[test]
    fn path_beats_sdk_but_loses_to_bundled() {
        let root = TempRoot::new("path");
        let sdk = root
            .path()
            .join("tools")
            .join("sdk")
            .join("platform-tools")
            .join(ADB_EXE);
        let path_dir = root.path().join("path-dir");
        let from_path = path_dir.join(ADB_EXE);
        touch(&sdk);
        touch(&from_path);
        assert_eq!(
            locate_adb(root.path(), Some(path_dir.as_os_str())),
            Some(from_path.clone())
        );
        let joined = format!(
            "{};{}",
            root.path().join("missing").display(),
            path_dir.display()
        );
        assert_eq!(
            locate_adb(root.path(), Some(OsStr::new(&joined))),
            Some(from_path)
        );
    }

    #[test]
    fn sdk_is_the_last_fallback() {
        let root = TempRoot::new("sdk");
        let sdk = root
            .path()
            .join("tools")
            .join("sdk")
            .join("platform-tools")
            .join(ADB_EXE);
        touch(&sdk);
        assert_eq!(locate_adb(root.path(), Some(OsStr::new(""))), Some(sdk));
    }

    #[test]
    fn empty_path_entries_are_ignored() {
        let root = TempRoot::new("empty-entries");
        assert_eq!(locate_adb(root.path(), Some(OsStr::new(";;"))), None);
        assert_eq!(locate_adb(root.path(), Some(OsStr::new("; ;"))), None);
    }

    #[test]
    fn locate_apk_prefers_dist_then_root() {
        let root = TempRoot::new("apk");
        assert_eq!(locate_apk(root.path()), None);
        let root_apk = root.path().join("DroidExtend.apk");
        touch(&root_apk);
        assert_eq!(locate_apk(root.path()), Some(root_apk));
        let dist_apk = root.path().join("dist").join("DroidExtend.apk");
        touch(&dist_apk);
        assert_eq!(locate_apk(root.path()), Some(dist_apk));
    }

    #[test]
    fn default_temp_dir_is_tools_tmp() {
        let root = TempRoot::new("tmp");
        assert_eq!(
            default_temp_dir(root.path()),
            root.path().join("tools").join("tmp")
        );
    }
}
