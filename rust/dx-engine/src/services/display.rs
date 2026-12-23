//! Display service: virtual display state and operations on top of `dx-display`.
//!
//! `display_attach` / `display_detach` / `display_vdd_on` / `display_vdd_off`
//! run synchronously because each is a short topology or PnP operation.
//! Driver installation, removal, orphan cleanup and "fix" are still owned by
//! the UI process in stage 4 and return a structured `resource` error.

use std::sync::{Arc, RwLock};

use dx_core::clock::now_unix_ms;
use dx_core::settings::Settings;
use dx_display::display::DisplayBackend;
use dx_display::types::{ApplyRequest, Position, VddState};
use dx_engine_protocol::{DisplayMode, DisplayState, ErrorCode, Event, ProtocolError};

use super::{map_error, not_migrated, Core};
use crate::tasks::TaskHandle;

/// Display service.
pub struct DisplayService {
    core: Arc<Core>,
    backend: DisplayBackend,
    cache: RwLock<DisplayState>,
}

/// Empty display state used before the first refresh.
fn idle_state() -> DisplayState {
    DisplayState {
        attached: false,
        display_id: None,
        mode: None,
        vdd_installed: None,
        available_modes: Vec::new(),
        updated_at_ms: now_unix_ms(),
    }
}

impl DisplayService {
    /// Creates the service and takes an initial state snapshot.
    #[must_use]
    pub fn new(core: Arc<Core>) -> Self {
        let backend = DisplayBackend::from_resolver(core.resolver());
        let service = Self {
            core,
            backend,
            cache: RwLock::new(idle_state()),
        };
        let state = service.read_state();
        *service.cache.write().unwrap_or_else(|p| p.into_inner()) = state;
        service
    }

    /// Cached display state (no device I/O).
    #[must_use]
    pub fn state(&self) -> DisplayState {
        self.cache.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Reads the current VDD status and desktop monitors into a DTO.
    fn read_state(&self) -> DisplayState {
        let status = self.backend.status();
        let monitors = self.backend.monitors();
        let adapter = status.adapter;
        let attached = adapter.as_ref().is_some_and(|a| a.attached);
        let display_id = adapter.as_ref().map(|a| a.name.clone());
        let mode = adapter
            .as_ref()
            .and_then(|a| monitors.iter().find(|m| m.name == a.name))
            .map(|m| DisplayMode {
                width: m.rect.width,
                height: m.rect.height,
                refresh_hz: 0,
                label: format!("{}x{}", m.rect.width, m.rect.height),
            });
        DisplayState {
            attached,
            display_id,
            mode,
            vdd_installed: Some(!matches!(status.state, VddState::Missing)),
            available_modes: Vec::new(),
            updated_at_ms: now_unix_ms(),
        }
    }

    /// Re-reads the display state and publishes `display_changed` on change.
    pub fn refresh(&self) -> DisplayState {
        let state = self.read_state();
        let changed = {
            let mut cache = self.cache.write().unwrap_or_else(|p| p.into_inner());
            let changed = cache.attached != state.attached
                || cache.display_id != state.display_id
                || cache.mode != state.mode
                || cache.vdd_installed != state.vdd_installed;
            *cache = DisplayState {
                updated_at_ms: cache.updated_at_ms,
                ..state.clone()
            };
            if changed {
                cache.updated_at_ms = state.updated_at_ms;
            }
            changed
        };
        if changed {
            self.core.bump_rev();
            self.core
                .publish(Event::DisplayChanged(Box::new(state.clone())));
            self.core.logs().info(&format!(
                "display state changed: attached={} display={}",
                state.attached,
                state.display_id.as_deref().unwrap_or("-")
            ));
        }
        state
    }

    /// Attaches the virtual display as an extended desktop.
    ///
    /// # Errors
    ///
    /// `invalid_argument` for unusable dimensions; `resource` when the display
    /// backend cannot attach the device.
    pub fn attach(
        &self,
        width: u32,
        height: u32,
        refresh_hz: u32,
        settings: &Settings,
    ) -> Result<DisplayState, ProtocolError> {
        if !(320..=16_384).contains(&width) || !(200..=16_384).contains(&height) {
            return Err(ProtocolError::invalid_argument(
                "display dimensions are out of range",
            ));
        }
        if refresh_hz == 0 || refresh_hz > 1_000 {
            return Err(ProtocolError::invalid_argument(
                "display refresh rate is out of range",
            ));
        }
        let position = if settings.position == "custom" {
            Position::parse(&format!("{},{}", settings.pos_x, settings.pos_y))
                .unwrap_or(Position::Right)
        } else {
            Position::parse(&settings.position).unwrap_or(Position::Right)
        };
        let req = ApplyRequest {
            width,
            height,
            hz: refresh_hz,
            position,
            gap: 0,
        };
        let mut say = |line: &str| self.core.logs().info(line);
        self.backend
            .extend(&req, &mut say)
            .map_err(|err| map_error(ErrorCode::Resource, "display extend", &err))?;
        self.core.logs().info(&format!(
            "virtual display attached at {width}x{height}@{refresh_hz}"
        ));
        Ok(self.refresh())
    }

    /// Detaches the virtual display from the desktop.
    ///
    /// # Errors
    ///
    /// `not_found` when no virtual display is attached; `resource` when the
    /// backend rejects the detach.
    pub fn detach(&self) -> Result<DisplayState, ProtocolError> {
        let state = self.state();
        let name = state.display_id.clone().or_else(|| {
            self.backend
                .status()
                .adapter
                .map(|adapter| adapter.name.clone())
        });
        let Some(name) = name else {
            return Err(ProtocolError::not_found("no virtual display is attached"));
        };
        let detached = self
            .backend
            .detach(&name)
            .map_err(|err| map_error(ErrorCode::Resource, "display detach", &err))?;
        if !detached {
            return Err(ProtocolError::not_found("no virtual display is attached"));
        }
        self.core.logs().info("virtual display detached");
        Ok(self.refresh())
    }

    /// Turns the virtual display driver on or off.
    ///
    /// # Errors
    ///
    /// `resource` when the PnP operation failed (message from the driver
    /// helper, never a path or credential).
    pub fn set_vdd_enabled(&self, on: bool) -> Result<DisplayState, ProtocolError> {
        let mut say = |line: &str| self.core.logs().info(line);
        let op = self.backend.set_enabled(on, &mut say);
        if !op.ok {
            self.core.logs().error(&format!(
                "virtual display driver {} failed: {}",
                if on { "enable" } else { "disable" },
                op.message
            ));
            return Err(ProtocolError::resource(format!(
                "virtual display driver {} failed: {}",
                if on { "enable" } else { "disable" },
                op.message
            )));
        }
        self.core.logs().info(&format!(
            "virtual display driver {}",
            if on { "enabled" } else { "disabled" }
        ));
        Ok(self.refresh())
    }

    /// Starts the driver installation task.
    pub fn start_install(&self) -> TaskHandle {
        self.spawn_driver_task("display_install", true)
    }

    /// Starts the driver removal task.
    pub fn start_uninstall(&self) -> TaskHandle {
        self.spawn_driver_task("display_uninstall", false)
    }

    fn spawn_driver_task(&self, kind: &'static str, install: bool) -> TaskHandle {
        let core = Arc::clone(&self.core);
        let tasks = Arc::clone(self.core.tasks());
        let backend = self.backend.clone();
        tasks.spawn(kind, move |_handle| {
            core.logs().info(&format!("{kind} started"));
            let mut say = |line: &str| core.logs().info(line);
            let op = if install {
                backend.install(&mut say)
            } else {
                backend.uninstall(&mut say)
            };
            if op.ok {
                core.logs().info(&format!("{kind} finished"));
                Ok(())
            } else {
                core.logs().error(&format!("{kind} failed: {}", op.message));
                Err(ProtocolError::resource(format!(
                    "{kind} failed: {}",
                    op.message
                )))
            }
        })
    }

    /// Orphan cleanup is still owned by the UI process (stage 5).
    ///
    /// # Errors
    ///
    /// Always `resource` until the flow is migrated.
    pub fn cleanup_orphans(&self) -> Result<(), ProtocolError> {
        Err(not_migrated("display_cleanup_orphans"))
    }

    /// Display "fix" is still owned by the UI process (stage 5).
    ///
    /// # Errors
    ///
    /// Always `resource` until the flow is migrated.
    pub fn start_fix(&self) -> Result<(), ProtocolError> {
        Err(not_migrated("display_fix"))
    }
}
