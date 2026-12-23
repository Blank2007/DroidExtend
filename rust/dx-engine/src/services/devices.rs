//! Device service: device discovery and diagnostics on top of `dx-device`.
//!
//! The service keeps the last successful device listing as the cached state
//! returned by `Engine` snapshots and `device_list`. A refresh queries `adb`
//! synchronously (the request timeout budget covers it) and publishes
//! `device_changed` only when the listing actually differs.

use std::sync::{Arc, RwLock};

use dx_core::clock::now_unix_ms;
use dx_device::adb::{Adb, AdbConfig};
use dx_device::diagnose::diagnose;
use dx_device::transport::CancelToken;
use dx_engine_protocol::{DeviceList, DeviceState, DeviceSummary, ErrorCode, ProtocolError};

use super::{map_error, not_migrated, Core};
use crate::tasks::TaskHandle;

/// Device service.
pub struct DeviceService {
    core: Arc<Core>,
    config: AdbConfig,
    cache: RwLock<DeviceList>,
}

/// Maps an `adb devices` state token onto the protocol enum.
fn map_state(raw: &str) -> DeviceState {
    match raw.trim() {
        "device" => DeviceState::Connected,
        "offline" => DeviceState::Offline,
        "unauthorized" => DeviceState::Unauthorized,
        "connecting" | "authorizing" => DeviceState::Connecting,
        _ => DeviceState::Unknown,
    }
}

impl DeviceService {
    /// Creates the service with an empty cached listing.
    #[must_use]
    pub fn new(core: Arc<Core>) -> Self {
        let config = AdbConfig::from_path_resolver(core.resolver());
        Self {
            core,
            config,
            cache: RwLock::new(DeviceList {
                devices: Vec::new(),
                updated_at_ms: now_unix_ms(),
            }),
        }
    }

    /// Cached device listing (no device I/O).
    #[must_use]
    pub fn list(&self) -> DeviceList {
        self.cache.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    /// Queries `adb devices`, updates the cache and publishes `device_changed`
    /// when the listing changed.
    ///
    /// # Errors
    ///
    /// `resource` when `adb` cannot be located or the query fails.
    pub fn refresh(&self) -> Result<DeviceList, ProtocolError> {
        let adb = Adb::new(self.config.clone())
            .map_err(|err| map_error(ErrorCode::Resource, "adb", &err))?;
        let cancel = CancelToken::new();
        let listing = adb
            .devices(&cancel)
            .map_err(|err| map_error(ErrorCode::Resource, "adb devices", &err))?;
        let mut devices = Vec::with_capacity(listing.devices.len());
        let mut selected_done = false;
        for device in &listing.devices {
            let state = map_state(&device.state);
            let mut summary = DeviceSummary {
                serial: device.serial.clone(),
                state,
                model: None,
                android_version: None,
                screen_width: None,
                screen_height: None,
                selected: false,
            };
            if state == DeviceState::Connected && !selected_done {
                summary.selected = true;
                selected_done = true;
                let info = adb.phone_info(&device.serial, &cancel);
                if !info.model.trim().is_empty() {
                    summary.model = Some(info.model.clone());
                }
                if !info.android_release.trim().is_empty() {
                    summary.android_version = Some(info.android_release.clone());
                }
            }
            devices.push(summary);
        }
        let next = DeviceList {
            devices,
            updated_at_ms: now_unix_ms(),
        };
        let changed = {
            let mut cache = self.cache.write().unwrap_or_else(|p| p.into_inner());
            let changed = cache.devices != next.devices;
            *cache = next.clone();
            changed
        };
        if changed {
            self.core.bump_rev();
            self.core
                .publish(dx_engine_protocol::Event::DeviceChanged(Box::new(
                    next.clone(),
                )));
            self.core.logs().info(&format!(
                "device list changed: {} device(s)",
                next.devices.len()
            ));
        }
        Ok(next)
    }

    /// Starts the device diagnostics task.
    ///
    /// The report is written line by line into the Engine log (`logs_get` /
    /// `logs` events); the task itself completes with no extra payload.
    pub fn start_diagnose(&self) -> TaskHandle {
        let core = Arc::clone(&self.core);
        let tasks = Arc::clone(self.core.tasks());
        let config = self.config.clone();
        tasks.spawn("device_diagnose", move |handle| {
            core.logs().info("device diagnostics started");
            let cancel = CancelToken::new();
            let report = diagnose(&config, &cancel);
            for line in &report.lines {
                core.logs().info(&line.text);
            }
            if handle.is_cancelled() {
                core.logs().info("device diagnostics cancelled");
            } else {
                core.logs().info(&format!(
                    "device diagnostics finished ({} line(s))",
                    report.lines.len()
                ));
            }
            Ok(())
        })
    }

    /// APK installation is still owned by the UI process (stage 5).
    ///
    /// # Errors
    ///
    /// Always `resource` until the flow is migrated.
    pub fn install_apk(&self) -> Result<(), ProtocolError> {
        Err(not_migrated("device_install_apk"))
    }

    /// USB driver installation is still owned by the UI process (stage 5).
    ///
    /// # Errors
    ///
    /// Always `resource` until the flow is migrated.
    pub fn install_usb_driver(&self) -> Result<(), ProtocolError> {
        Err(not_migrated("device_install_usb_driver"))
    }
}
