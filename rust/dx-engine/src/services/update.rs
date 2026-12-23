//! Update service: GitHub Releases checks and installer download.
//!
//! `update_check` runs synchronously (the `dx-update` HTTP budget is 8 s) and
//! publishes `update_changed` with the new phase. `update_install` is a
//! background task that checks, downloads and verifies the installer, leaving
//! the state in `ready_to_install`; the installer handoff (`run_installer`)
//! under the split process model is completed in stage 8, because it has to
//! coordinate stopping the Engine and restarting the UI process.

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use dx_core::clock::now_unix_ms;
use dx_engine_protocol::{
    ErrorCode, Event, ProtocolError, UpdatePhase, UpdateProgress, UpdateState,
};

use super::settings::SettingsService;
use super::{Core, VERSION};
use crate::tasks::TaskHandle;

/// Interval for `update_changed` progress publishes while downloading.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// Update service.
pub struct UpdateService {
    core: Arc<Core>,
    settings: Arc<SettingsService>,
    state: RwLock<UpdateState>,
}

/// Collapses line breaks so protocol error messages stay single-line.
fn single_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// Initial update state (idle, current version known).
fn idle_state() -> UpdateState {
    UpdateState {
        phase: UpdatePhase::Idle,
        current_version: VERSION.to_string(),
        latest_version: None,
        notes: None,
        release_url: None,
        progress: None,
        error: None,
        checked_at_ms: None,
    }
}

impl UpdateService {
    /// Creates the service in the `idle` phase.
    #[must_use]
    pub fn new(core: Arc<Core>, settings: Arc<SettingsService>) -> Self {
        Self {
            core,
            settings,
            state: RwLock::new(idle_state()),
        }
    }

    /// Current update state.
    #[must_use]
    pub fn snapshot(&self) -> UpdateState {
        self.state.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Stores a new state, bumps the snapshot revision and publishes
    /// `update_changed`.
    fn apply_state(&self, state: UpdateState) {
        {
            let mut guard = self.state.write().unwrap_or_else(|p| p.into_inner());
            *guard = state.clone();
        }
        self.core.bump_rev();
        self.core.publish(Event::UpdateChanged(Box::new(state)));
    }

    /// Checks GitHub Releases for a newer version and returns the new state.
    ///
    /// Blocking; a failed check moves to `error` and keeps the message in
    /// `UpdateState::error`.
    pub fn check(&self) -> UpdateState {
        let mut state = idle_state();
        state.phase = UpdatePhase::Checking;
        self.apply_state(state);
        let prerelease = self.settings.current().check_prerelease;
        self.core.logs().info("checking for updates");
        let result = dx_update::check(VERSION, prerelease);
        let now = now_unix_ms();
        if !result.ok {
            let error = ProtocolError::new(
                ErrorCode::Resource,
                format!("update check failed: {}", single_line(&result.error)),
            );
            let mut state = idle_state();
            state.phase = UpdatePhase::Error;
            state.error = Some(error.clone());
            self.apply_state(state);
            self.core.logs().warn(&format!(
                "update check failed: {}",
                single_line(&result.error)
            ));
            return self.snapshot();
        }
        let Some(info) = result.update else {
            // `ok` guarantees `update`; keep a defensive error if that changes.
            let error = ProtocolError::new(ErrorCode::Resource, "update check returned no data");
            let mut state = idle_state();
            state.phase = UpdatePhase::Error;
            state.error = Some(error);
            self.apply_state(state);
            return self.snapshot();
        };
        let mut state = idle_state();
        state.latest_version = Some(info.latest.clone());
        state.checked_at_ms = Some(now);
        if result.newer {
            state.phase = UpdatePhase::Available;
            state.notes = Some(info.notes);
            state.release_url = Some(info.url);
            self.core
                .logs()
                .info(&format!("update available: {}", info.latest));
        } else {
            state.phase = UpdatePhase::UpToDate;
            self.core
                .logs()
                .info(&format!("already up to date ({})", info.latest));
        }
        self.apply_state(state);
        self.snapshot()
    }

    /// Starts the `update_install` task: check, download, verify.
    ///
    /// The task leaves the state in `ready_to_install`; starting the installer
    /// is stage 8 work.
    pub fn start_install(self: &Arc<Self>, requested_version: Option<String>) -> TaskHandle {
        let service = Arc::clone(self);
        self.core.tasks().spawn("update_install", move |handle| {
            service.run_install(&handle, requested_version)
        })
    }

    fn run_install(
        &self,
        handle: &TaskHandle,
        requested_version: Option<String>,
    ) -> Result<(), ProtocolError> {
        let mut state = idle_state();
        state.phase = UpdatePhase::Checking;
        self.apply_state(state);

        let prerelease = self.settings.current().check_prerelease;
        let result = dx_update::check(VERSION, prerelease);
        let now = now_unix_ms();
        if !result.ok {
            let error = ProtocolError::new(
                ErrorCode::Resource,
                format!("update check failed: {}", single_line(&result.error)),
            );
            self.fail(error.clone());
            return Err(error);
        }
        let Some(info) = result.update else {
            let error = ProtocolError::new(ErrorCode::Resource, "update check returned no data");
            self.fail(error.clone());
            return Err(error);
        };
        if !result.newer {
            let mut state = idle_state();
            state.phase = UpdatePhase::UpToDate;
            state.latest_version = Some(info.latest.clone());
            state.checked_at_ms = Some(now);
            self.apply_state(state);
            return Err(ProtocolError::invalid_argument(
                "already running the latest version",
            ));
        }
        if let Some(want) = requested_version {
            if want != info.latest {
                let error = ProtocolError::invalid_argument(
                    "requested version is not the latest available release",
                );
                self.fail(error.clone());
                return Err(error);
            }
        }
        let Some(asset) = info.setup.as_ref() else {
            let error = ProtocolError::resource("release has no installer asset");
            self.fail(error.clone());
            return Err(error);
        };
        let safe_name = asset
            .name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default()
            .to_string();
        if !safe_name.starts_with(dx_update::SETUP_PREFIX)
            || !safe_name
                .to_ascii_lowercase()
                .ends_with(dx_update::SETUP_SUFFIX)
            || asset.sha256.trim().is_empty()
            || !dx_update::host_allowed(&asset.url)
        {
            let error = ProtocolError::resource("release installer asset is not usable");
            self.fail(error.clone());
            return Err(error);
        }
        let settings = self.settings.current();
        let work_dir = dx_update::update_dir(&settings.update_dir, &self.core.data_dir());
        std::fs::create_dir_all(&work_dir).map_err(|err| {
            let error = ProtocolError::new(
                ErrorCode::Resource,
                format!("create update directory: {err}"),
            );
            self.fail(error.clone());
            error
        })?;
        let dest = work_dir.join(&safe_name);

        let mut state = idle_state();
        state.phase = UpdatePhase::Downloading;
        state.latest_version = Some(info.latest.clone());
        state.notes = Some(info.notes.clone());
        state.release_url = Some(info.url.clone());
        state.checked_at_ms = Some(now);
        state.progress = Some(UpdateProgress {
            downloaded: 0,
            total: if asset.size > 0 {
                Some(asset.size)
            } else {
                None
            },
        });
        self.apply_state(state);

        let service = self;
        let mut last_emit = Instant::now() - PROGRESS_INTERVAL;
        let mut on_progress = |downloaded: u64, total: u64| {
            if last_emit.elapsed() < PROGRESS_INTERVAL && downloaded < total {
                return;
            }
            last_emit = Instant::now();
            let mut state = service.snapshot();
            state.phase = UpdatePhase::Downloading;
            state.progress = Some(UpdateProgress {
                downloaded,
                total: if total > 0 { Some(total) } else { None },
            });
            service.apply_state(state);
        };
        let cancel = || handle.is_cancelled();
        let result = dx_update::download(
            &asset.url,
            &dest,
            &asset.sha256,
            asset.size,
            &mut on_progress,
            &cancel,
        );
        if !result.ok {
            let error = ProtocolError::new(
                ErrorCode::Resource,
                format!("update download: {}", single_line(&result.error)),
            );
            self.fail(error.clone());
            return Err(error);
        }
        if result.path != dest {
            let error = ProtocolError::new(
                ErrorCode::Internal,
                "update download returned an unexpected path",
            );
            self.fail(error.clone());
            return Err(error);
        }
        let mut state = idle_state();
        state.phase = UpdatePhase::ReadyToInstall;
        state.latest_version = Some(info.latest.clone());
        state.notes = Some(info.notes.clone());
        state.release_url = Some(info.url.clone());
        state.checked_at_ms = Some(now_unix_ms());
        state.progress = Some(UpdateProgress {
            downloaded: asset
                .size
                .max(result.path.metadata().map(|m| m.len()).unwrap_or(0)),
            total: if asset.size > 0 {
                Some(asset.size)
            } else {
                None
            },
        });
        self.apply_state(state);
        self.core.logs().info(&format!(
            "update {} downloaded and verified; ready to install",
            info.latest
        ));
        Ok(())
    }

    /// Moves the state to `error` with the given cause.
    fn fail(&self, error: ProtocolError) {
        let mut state = idle_state();
        state.phase = UpdatePhase::Error;
        state.error = Some(error.clone());
        self.apply_state(state);
        self.core.logs().error(&format!(
            "update failed: {} ({:?})",
            error.message, error.code
        ));
    }
}
