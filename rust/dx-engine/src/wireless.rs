//! Wireless LAN runtime state for the GUI backend.
//!
//! Owns the `dx-lan` discovery/pairing service for the lifetime of the GUI
//! process and remembers which device is selected in each device list. The
//! snapshot helpers produce the JSON consumed by the embedded frontend.
//!
//! The service is only started when the backend runs in a real process
//! (headless/unit-test backends never open sockets). When the listen ports
//! change in the settings the service is restarted with the new ports.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use dx_core::serde_json::{json, Value};
use dx_core::settings::Settings;
use dx_lan::{LanConfig, LanDevice, LanService, PairError, PairingStore, WIRELESS_FILE_NAME};

/// How long to wait before retrying a failed service start (e.g. port in use).
const RETRY_INTERVAL: Duration = Duration::from_secs(5);

/// Credentials needed to open a wireless session for one selected phone.
#[derive(Debug, Clone)]
pub struct WifiTarget {
    /// Phone `device_id` (32 hex, without the `wifi:` prefix).
    pub device_id: String,
    /// Display name announced by the phone.
    pub name: String,
    /// 32-byte pairing token from the store.
    pub token: Vec<u8>,
}

/// Wireless runtime state stored on the GUI backend.
pub struct WirelessState {
    service: Option<Arc<LanService>>,
    /// Device id selected in the Wi-Fi list (bare 32-hex id).
    pub selected_wifi: Option<String>,
    /// Serial selected in the USB list.
    pub selected_usb: Option<String>,
    last_error: Option<String>,
    last_try: Option<Instant>,
    tried: bool,
}

impl Default for WirelessState {
    fn default() -> Self {
        Self::new()
    }
}

impl WirelessState {
    /// Fresh state with no service started yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            service: None,
            selected_wifi: None,
            selected_usb: None,
            last_error: None,
            last_try: None,
            tried: false,
        }
    }

    /// True when the LAN discovery service is running.
    #[must_use]
    pub fn running(&self) -> bool {
        self.service
            .as_ref()
            .is_some_and(|service| service.is_running())
    }

    /// Last service start error, if any.
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// The running service, if any.
    #[must_use]
    pub fn service(&self) -> Option<Arc<LanService>> {
        self.service
            .as_ref()
            .filter(|service| service.is_running())
            .cloned()
    }

    /// Ensures the LAN service is running for the current settings.
    ///
    /// Headless/test backends never start it and get `Ok(None)`. A failed
    /// start is retried at most every [`RETRY_INTERVAL`].
    pub fn ensure(
        &mut self,
        settings: &Settings,
        data_dir: &Path,
        headless: bool,
    ) -> Result<Option<Arc<LanService>>, String> {
        if headless {
            return Ok(None);
        }
        if let Some(service) = self.service() {
            return Ok(Some(service));
        }
        let due = !self.tried
            || match self.last_try {
                Some(at) => at.elapsed() >= RETRY_INTERVAL,
                None => true,
            };
        if due {
            self.start(settings, data_dir);
        }
        match self.service() {
            Some(service) => Ok(Some(service)),
            None => Err(self
                .last_error
                .clone()
                .unwrap_or_else(|| "wireless service is not running".to_string())),
        }
    }

    fn start(&mut self, settings: &Settings, data_dir: &Path) {
        self.tried = true;
        self.last_try = Some(Instant::now());
        let store = PairingStore::open(data_dir.join(WIRELESS_FILE_NAME));
        let mut config = LanConfig::new();
        config.lan_port = settings.lan_port;
        config.host_port = settings.host_port;
        config.touch_port = settings.touch_port;
        match LanService::start(config, store) {
            Ok(service) => {
                self.service = Some(Arc::new(service));
                self.last_error = None;
            }
            Err(err) => {
                self.service = None;
                self.last_error = Some(err.to_string());
            }
        }
    }

    /// (Re)starts the service after the listen-port settings changed.
    pub fn restart(&mut self, settings: &Settings, data_dir: &Path) {
        self.stop();
        self.tried = false;
        self.start(settings, data_dir);
    }

    /// Stops the LAN service, if it is running.
    pub fn stop(&mut self) {
        if let Some(service) = self.service.take() {
            service.stop();
        }
    }

    /// Resolves the selected (or the first paired) Wi-Fi device and its token.
    ///
    /// # Errors
    ///
    /// Returns a human-readable (already localized by the caller when needed)
    /// explanation when the service is unavailable, nothing is selected, or
    /// the device has no saved token.
    pub fn target(
        &mut self,
        settings: &Settings,
        data_dir: &Path,
        headless: bool,
    ) -> Result<WifiTarget, String> {
        let service = self
            .ensure(settings, data_dir, headless)?
            .ok_or_else(|| "wireless service is disabled".to_string())?;
        let devices = service.devices();
        let mut chosen = self
            .selected_wifi
            .clone()
            .filter(|id| service.token_for(id).is_some());
        if chosen.is_none() {
            let mut paired = devices
                .iter()
                .filter(|device| service.token_for(&device.id).is_some());
            if let Some(first) = paired.next() {
                if paired.next().is_none() {
                    chosen = Some(first.id.clone());
                    self.selected_wifi = chosen.clone();
                }
            }
        }
        let Some(id) = chosen else {
            return Err("no paired wireless device is selected".to_string());
        };
        let Some(token) = service.token_for(&id) else {
            return Err("the selected wireless device has no pairing token".to_string());
        };
        let name = devices
            .iter()
            .find(|device| device.id == id)
            .map(|device| device.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.clone());
        Ok(WifiTarget {
            device_id: id,
            name,
            token,
        })
    }
}

/// Snapshot JSON for one discovered or paired phone.
#[must_use]
pub fn wifi_device_json(device: &LanDevice, connected: bool) -> Value {
    let state = if device.online {
        if device.paired {
            "ready"
        } else {
            "unpaired"
        }
    } else {
        "offline"
    };
    let meta = if device.ip.is_empty() {
        "Wi-Fi".to_string()
    } else {
        format!("{} · Wi-Fi", device.ip)
    };
    json!({
        "id": format!("wifi:{}", device.id),
        "link": "wifi",
        "name": device.name,
        "ip": device.ip,
        "meta": meta,
        "state": state,
        "paired": device.paired,
        "online": device.online,
        "connected": connected && device.paired && device.online,
        "pairing": device.pairing,
    })
}

/// Snapshot JSON for one `adb devices -l` row.
#[must_use]
pub fn usb_device_json(serial: &str, model: &str) -> Value {
    let model = model.trim();
    let name = if model.is_empty() || model == serial {
        serial.to_string()
    } else {
        model.to_string()
    };
    json!({
        "id": format!("usb:{serial}"),
        "link": "usb",
        "name": name,
        "meta": format!("USB · {serial}"),
        "state": "ready",
        "serial": serial,
    })
}

/// Snapshot JSON for the `wireless` block (IPs, ports and service state).
#[must_use]
pub fn info_json(service: Option<&LanService>, settings: &Settings, error: Option<&str>) -> Value {
    let ips = service.map(LanService::ips).unwrap_or_default();
    let error = if service.is_some() {
        Value::Null
    } else {
        error.map_or(Value::Null, |text| Value::String(text.to_string()))
    };
    json!({
        "ips": ips,
        "port": settings.lan_port,
        "hostPort": settings.host_port,
        "touchPort": settings.touch_port,
        "running": service.is_some(),
        "error": error,
    })
}

/// Localized pairing error: `(machine code, human message)`.
#[must_use]
pub fn pair_error_text(error: &PairError, lang: &str) -> (&'static str, String) {
    let en = lang == "en";
    match error {
        PairError::Code => (
            "code",
            if en {
                "The pairing code is wrong or has expired. Enter the new code shown on the phone."
                    .to_string()
            } else {
                "配对码错误或已过期，请重新输入手机上新显示的配对码。".to_string()
            },
        ),
        PairError::Expired => (
            "expired",
            if en {
                "The pairing code has expired. Refresh it on the phone and try again.".to_string()
            } else {
                "配对码已过期，请在手机上刷新配对码后再试。".to_string()
            },
        ),
        PairError::Locked => (
            "locked",
            if en {
                "Pairing is locked on the phone. Unlock it and try again.".to_string()
            } else {
                "手机端已锁定配对，请解锁后重试。".to_string()
            },
        ),
        PairError::Busy => (
            "busy",
            if en {
                "Another pairing is in progress. Wait a moment and try again.".to_string()
            } else {
                "正在处理另一个配对，请稍后再试。".to_string()
            },
        ),
        PairError::Timeout => (
            "timeout",
            if en {
                "The phone did not answer. Make sure its Wireless Connection page is open and try again.".to_string()
            } else {
                "手机没有响应。请确认手机端「无线连接」页已打开，并保持屏幕亮着，然后重试。"
                    .to_string()
            },
        ),
        PairError::NoDevice => (
            "no_device",
            if en {
                "That phone is no longer nearby. Refresh the list and try again.".to_string()
            } else {
                "这台手机不在附近了，请刷新列表后重试。".to_string()
            },
        ),
        PairError::Invalid => (
            "invalid",
            if en {
                "The pairing exchange failed verification. Refresh the code and try again."
                    .to_string()
            } else {
                "配对校验失败，请在手机上刷新配对码后重试。".to_string()
            },
        ),
        PairError::Io(detail) => (
            "io",
            if en {
                format!("Pairing failed: {detail}")
            } else {
                format!("配对失败：{detail}")
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(paired: bool, online: bool) -> LanDevice {
        LanDevice {
            id: "a".repeat(32),
            name: "Phone".to_string(),
            ip: "192.168.1.20".to_string(),
            port: 27185,
            paired,
            online,
            pairing: false,
        }
    }

    #[test]
    fn wifi_device_states_and_connected_flag() {
        let ready = wifi_device_json(&device(true, true), true);
        assert_eq!(ready["id"], format!("wifi:{}", "a".repeat(32)));
        assert_eq!(ready["state"], "ready");
        assert_eq!(ready["connected"], true);
        assert_eq!(ready["link"], "wifi");
        let unpaired = wifi_device_json(&device(false, true), true);
        assert_eq!(unpaired["state"], "unpaired");
        assert_eq!(unpaired["connected"], false);
        let offline = wifi_device_json(&device(true, false), true);
        assert_eq!(offline["state"], "offline");
        assert_eq!(offline["connected"], false);
    }

    #[test]
    fn usb_device_shape() {
        let usb = usb_device_json("abc123", "Pixel 9");
        assert_eq!(usb["id"], "usb:abc123");
        assert_eq!(usb["name"], "Pixel 9");
        assert_eq!(usb["meta"], "USB · abc123");
        let fallback = usb_device_json("abc123", "");
        assert_eq!(fallback["name"], "abc123");
    }

    #[test]
    fn info_shape_carries_ports() {
        let info = info_json(None, &Settings::defaults(), Some("port in use"));
        assert_eq!(info["port"], 27185);
        assert_eq!(info["hostPort"], 27183);
        assert_eq!(info["touchPort"], 27184);
        assert_eq!(info["running"], false);
        assert_eq!(info["error"], "port in use");
    }

    #[test]
    fn pair_errors_have_codes() {
        let (code, _) = pair_error_text(&PairError::Code, "zh");
        assert_eq!(code, "code");
        let (code, _) = pair_error_text(&PairError::Timeout, "en");
        assert_eq!(code, "timeout");
    }
}
