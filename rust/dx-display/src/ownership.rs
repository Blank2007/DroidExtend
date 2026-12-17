//! One ownership predicate for display adapters, monitor ids and PnP nodes.
//!
//! ADR-006 requires that self-heal, fast cleanup, `cleanup_orphans` and
//! `--fix-display` share the same ownership rules: identity comes from PnP
//! hardware ids (`Root\MttVDD`) and the monitor id (`MTT1337`), never from a
//! fixed instance number such as `ROOT\DISPLAY\0001` and never from a fuzzy
//! description containing "virtual display".  Descriptions are only used to
//! *report* look-alike adapters we ignored.

use crate::types::{AdapterInfo, ForeignAdapter, MonitorRow, PnpNode};

/// Hardware id the MttVDD INF declares for our root-enumerated device node.
pub const OUR_HARDWARE_ID: &str = "Root\\MttVDD";

/// Monitor id fragment MttVDD hands Windows for its monitor subdevice.
pub const OUR_MONITOR_ID: &str = "MTT1337";

/// Keywords that identify another product's virtual display adapter.
///
/// Kept in sync with `win_display.FOREIGN_IDD` and `vdd.FOREIGN` in the Python
/// host.  Generic words such as "virtual display" are handled separately and
/// only count when the adapter is not ours.
pub const FOREIGN_KEYWORDS: &[&str] = &[
    "mumu",
    "parsec",
    "gameviewer",
    "netease",
    "uu remote",
    "oray",
    "todesk",
    "rustdesk",
    "sunshine",
    "apollo",
    "spacedesk",
    "usbmmidd",
    "virtual display adapter",
    "virtual monitor",
];

fn lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// Split a device identifier into tokens using device-id separators.
///
/// Identity tokens are compared as whole tokens, never as substrings: a bait
/// id such as `MONITOR\MTT1337X\...` or `Root\MttVDD-fake` must not be
/// mistaken for ours. Hyphens and underscores stay inside a token so that
/// `MONITOR\MTTVDD-fake\...` remains one component and is rejected.
fn tokens(id: &str) -> impl Iterator<Item = &str> {
    id.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
        .filter(|token| !token.is_empty())
}

/// True when a monitor device id carries the MttVDD monitor identity (`MTT1337`
/// or `MttVDD`) as a whole token.
#[must_use]
pub fn is_our_monitor_id(id: &str) -> bool {
    tokens(id).any(|token| {
        token.eq_ignore_ascii_case(OUR_MONITOR_ID) || token.eq_ignore_ascii_case("MttVDD")
    })
}

/// True when a PnP node's hardware ids identify our driver (`Root\MttVDD`).
///
/// Instance numbers are deliberately ignored: the same driver may enumerate as
/// `ROOT\DISPLAY\0000`, `0001`, `0002` or anything else depending on which
/// third-party virtual display drivers are installed.
#[must_use]
pub fn is_our_hardware_id(hardware_ids: &[String]) -> bool {
    hardware_ids
        .iter()
        .any(|id| id.trim().eq_ignore_ascii_case(OUR_HARDWARE_ID))
}

/// True when a PnP node is ours according to its hardware ids.
#[must_use]
pub fn is_our_node(node: &PnpNode) -> bool {
    is_our_hardware_id(&node.hardware_ids)
}

/// True when a GDI adapter is our MttVDD virtual display.
///
/// Accepted evidence, strongest first:
/// 1. the adapter device id is exactly `Root\MttVDD` (case-insensitive);
/// 2. one of its monitor subdevices reports the `MTT1337` / `MttVDD` monitor id.
///
/// A description alone never makes an adapter ours: MuMu, Parsec, GameViewer
/// and SpaceDesk all describe themselves as a virtual display.
#[must_use]
pub fn is_our_adapter(adapter: &AdapterInfo) -> bool {
    if adapter.id.trim().eq_ignore_ascii_case(OUR_HARDWARE_ID) {
        return true;
    }
    adapter.modes.iter().any(|m| is_our_monitor_id(&m.id))
}

/// True when an adapter looks like another product's virtual display and is
/// not ours.
#[must_use]
pub fn is_foreign_adapter(adapter: &AdapterInfo) -> bool {
    if is_our_adapter(adapter) {
        return false;
    }
    let mut blob = format!("{} {}", lower(&adapter.id), lower(&adapter.desc));
    for m in &adapter.modes {
        blob.push(' ');
        blob.push_str(&lower(&m.id));
        blob.push(' ');
        blob.push_str(&lower(&m.desc));
    }
    if FOREIGN_KEYWORDS
        .iter()
        .any(|keyword| blob.contains(keyword))
    {
        return true;
    }
    let desc = lower(&adapter.desc);
    desc.contains("virtual display") || desc.contains("virtual monitor")
}

/// Our adapters ranked best-first: attached before detached, adapters with a
/// monitor subdevice before those without.
#[must_use]
pub fn find_our_adapters(adapters: &[AdapterInfo]) -> Vec<&AdapterInfo> {
    let mut rows: Vec<&AdapterInfo> = adapters.iter().filter(|a| is_our_adapter(a)).collect();
    rows.sort_by_key(|a| (u8::from(!a.attached), u8::from(a.modes.is_empty())));
    rows
}

/// Best owned adapter, if any.
#[must_use]
pub fn find_our_adapter(adapters: &[AdapterInfo]) -> Option<&AdapterInfo> {
    find_our_adapters(adapters).into_iter().next()
}

/// Look-alike virtual display adapters that were ignored, for diagnostics.
#[must_use]
pub fn foreign_adapters(adapters: &[AdapterInfo]) -> Vec<ForeignAdapter> {
    adapters
        .iter()
        .filter(|a| is_foreign_adapter(a))
        .map(|a| ForeignAdapter {
            name: a.name.clone(),
            desc: a.desc.clone(),
        })
        .collect()
}

/// Live monitors that belong to an owned adapter.
#[must_use]
pub fn active_our_monitors(adapters: &[AdapterInfo], live: &[MonitorRow]) -> Vec<MonitorRow> {
    let ours: Vec<String> = find_our_adapters(adapters)
        .into_iter()
        .map(|a| lower(&a.name))
        .collect();
    live.iter()
        .filter(|m| ours.iter().any(|name| *name == lower(&m.name)))
        .cloned()
        .collect()
}

/// Owned virtual monitors that orphan cleanup may safely detach.
///
/// Only non-primary owned monitors are targets, and if detaching every target
/// would remove the last display (a desktop with only virtual screens), nothing
/// is touched: a black desktop is worse than an unused virtual screen.
#[must_use]
pub fn orphan_detach_targets(adapters: &[AdapterInfo], live: &[MonitorRow]) -> Vec<MonitorRow> {
    let targets: Vec<MonitorRow> = active_our_monitors(adapters, live)
        .into_iter()
        .filter(|m| !m.primary)
        .collect();
    if targets.len() >= live.len() {
        return Vec::new();
    }
    targets
}

/// True when a live monitor belongs to one of the given owned adapters.
#[must_use]
pub fn is_owned_live_monitor(adapters: &[AdapterInfo], live: &MonitorRow) -> bool {
    find_our_adapters(adapters)
        .into_iter()
        .any(|a| lower(&a.name) == lower(&live.name))
}

/// True when `device` names one of our display devices.
///
/// This is the ownership gate for mutating backend operations (`attach`,
/// `detach`, `retarget`): the name must match an owned adapter from
/// [`crate::win32`] enumeration, or a live monitor whose adapter/monitor id
/// proves MttVDD ownership. Physical displays and third-party virtual displays
/// are rejected before any Windows display API is called.
#[must_use]
pub fn is_owned_device(adapters: &[AdapterInfo], live: &[MonitorRow], device: &str) -> bool {
    let name = device.trim();
    if name.is_empty() {
        return false;
    }
    if find_our_adapters(adapters)
        .iter()
        .any(|a| a.name.eq_ignore_ascii_case(name))
    {
        return true;
    }
    live.iter().any(|m| {
        m.name.eq_ignore_ascii_case(name)
            && (is_our_hardware_id(std::slice::from_ref(&m.id)) || is_our_monitor_id(&m.id))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{DesktopRect, MonitorInfo};

    fn adapter(name: &str, desc: &str, id: &str, monitors: &[(&str, &str)]) -> AdapterInfo {
        AdapterInfo {
            name: name.to_string(),
            desc: desc.to_string(),
            flags: 0,
            id: id.to_string(),
            attached: false,
            primary: false,
            modes: monitors
                .iter()
                .map(|(desc, id)| MonitorInfo {
                    name: format!("MON-{id}"),
                    desc: desc.to_string(),
                    id: id.to_string(),
                })
                .collect(),
        }
    }

    fn live(name: &str, left: i32, primary: bool) -> MonitorRow {
        MonitorRow {
            name: name.to_string(),
            desc: "Virtual Display Driver".to_string(),
            id: "Root\\MttVDD".to_string(),
            primary,
            monitor: "MTT1337".to_string(),
            rect: DesktopRect {
                left,
                top: 0,
                right: left + 1920,
                bottom: 1080,
                width: 1920,
                height: 1080,
                hz: 60,
            },
        }
    }

    #[test]
    fn ours_by_hardware_id_or_monitor_id_only() {
        let by_id = adapter(
            "\\\\.\\DISPLAY3",
            "Virtual Display Driver",
            "Root\\MttVDD",
            &[],
        );
        let by_monitor = adapter(
            "\\\\.\\DISPLAY4",
            "Generic IDD",
            "ROOT\\DISPLAY\\0003",
            &[(
                "Mtt Virtual Display",
                "MONITOR\\MTT1337\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0001",
            )],
        );
        let look_alike = adapter(
            "\\\\.\\DISPLAY10",
            "GameViewer Virtual Display Adapter",
            "Root\\GameViewerIddDriver",
            &[],
        );
        let desc_only = adapter(
            "\\\\.\\DISPLAY5",
            "Virtual Display Driver",
            "Root\\OtherIdd",
            &[],
        );
        assert!(is_our_adapter(&by_id));
        assert!(is_our_adapter(&by_monitor));
        assert!(!is_our_adapter(&look_alike));
        assert!(
            !is_our_adapter(&desc_only),
            "description alone must never prove ownership"
        );
        assert!(is_foreign_adapter(&look_alike));
        assert!(is_foreign_adapter(&desc_only));
        assert!(!is_foreign_adapter(&by_id));
    }

    #[test]
    fn ownership_tokens_are_whole_values_not_substrings() {
        assert!(is_our_hardware_id(&["Root\\MttVDD".to_string()]));
        assert!(is_our_hardware_id(&[" root\\mttvdd ".to_string()]));
        for bait in [
            "Root\\MttVDD-fake",
            "Root\\MttVDD\\extra",
            "Root\\XRoot\\MttVDD",
            "Root\\NotMttVDD",
        ] {
            assert!(
                !is_our_hardware_id(&[bait.to_string()]),
                "hardware id bait must not be ours: {bait}"
            );
        }
        assert!(is_our_monitor_id(
            "MONITOR\\MTT1337\\{4d36e96e-e325-11ce-bfc1-08002be10318}\\0001"
        ));
        assert!(is_our_monitor_id("MONITOR\\MttVDD\\{guid}\\0001"));
        for bait in [
            "MONITOR\\MTT1337X\\{guid}\\0001",
            "MONITOR\\XMTT1337\\{guid}\\0001",
            "MONITOR\\MTTVDD-fake\\{guid}\\0001",
        ] {
            assert!(
                !is_our_monitor_id(bait),
                "monitor id bait must not be ours: {bait}"
            );
        }
        let bait_adapter = adapter(
            "\\\\.\\DISPLAY9",
            "Virtual Display Driver",
            "Root\\MttVDD-fake",
            &[],
        );
        assert!(!is_our_adapter(&bait_adapter));
    }

    #[test]
    fn owned_device_gate_accepts_only_mttvdd_devices() {
        let ours = adapter(
            "\\\\.\\DISPLAY31",
            "Virtual Display Driver",
            "Root\\MttVDD",
            &[],
        );
        let physical = adapter(
            "\\\\.\\DISPLAY1",
            "NVIDIA RTX 5070",
            "PCI\\VEN_10DE&DEV_2D18",
            &[],
        );
        let foreign = adapter(
            "\\\\.\\DISPLAY10",
            "GameViewer Virtual Display Adapter",
            "Root\\GameViewerIddDriver",
            &[],
        );
        let adapters = vec![physical.clone(), foreign.clone(), ours.clone()];
        let live_rows = vec![
            MonitorRow {
                name: "\\\\.\\DISPLAY1".to_string(),
                desc: "NVIDIA RTX 5070".to_string(),
                id: "PCI\\VEN_10DE&DEV_2D18".to_string(),
                primary: true,
                monitor: "BOE0D55".to_string(),
                rect: DesktopRect::default(),
            },
            MonitorRow {
                name: "\\\\.\\DISPLAY10".to_string(),
                desc: "GameViewer Virtual Display Adapter".to_string(),
                id: "Root\\GameViewerIddDriver".to_string(),
                primary: false,
                monitor: "GV".to_string(),
                rect: DesktopRect::default(),
            },
            live("\\\\.\\DISPLAY31", 2560, false),
        ];
        assert!(is_owned_device(&adapters, &live_rows, "\\\\.\\DISPLAY31"));
        assert!(is_owned_device(&adapters, &live_rows, "\\\\.\\display31"));
        assert!(!is_owned_device(&adapters, &live_rows, "\\\\.\\DISPLAY1"));
        assert!(!is_owned_device(&adapters, &live_rows, "\\\\.\\DISPLAY10"));
        assert!(!is_owned_device(&adapters, &live_rows, "\\\\.\\DISPLAY999"));
        assert!(!is_owned_device(&adapters, &live_rows, ""));
        // A live monitor whose adapter id proves MttVDD ownership is accepted
        // even when the adapter is no longer enumerated.
        let only_live: Vec<AdapterInfo> = Vec::new();
        let live_ours = vec![live("\\\\.\\DISPLAY44", 0, false)];
        assert!(is_owned_device(&only_live, &live_ours, "\\\\.\\DISPLAY44"));
        let live_foreign = vec![MonitorRow {
            name: "\\\\.\\DISPLAY45".to_string(),
            desc: "GameViewer Virtual Display Adapter".to_string(),
            id: "Root\\GameViewerIddDriver".to_string(),
            primary: false,
            monitor: "GV".to_string(),
            rect: DesktopRect::default(),
        }];
        assert!(!is_owned_device(
            &only_live,
            &live_foreign,
            "\\\\.\\DISPLAY45"
        ));
    }

    #[test]
    fn pnp_nodes_match_by_hardware_ids_not_instance_number() {
        let ours = PnpNode {
            id: "ROOT\\DISPLAY\\0002".to_string(),
            status: "OK".to_string(),
            name: "Virtual Display Driver".to_string(),
            hardware_ids: vec!["Root\\MttVDD".to_string()],
            started: true,
            problem: 0,
        };
        let other_at_0001 = PnpNode {
            id: "ROOT\\DISPLAY\\0001".to_string(),
            status: "OK".to_string(),
            name: "GameViewer Virtual Display Adapter".to_string(),
            hardware_ids: vec!["Root\\GameViewerIddDriver".to_string()],
            started: true,
            problem: 0,
        };
        assert!(is_our_node(&ours));
        assert!(!is_our_node(&other_at_0001));
        let empty = PnpNode {
            hardware_ids: Vec::new(),
            ..ours.clone()
        };
        assert!(!is_our_node(&empty));
    }

    #[test]
    fn owned_adapters_are_ranked_and_foreign_ones_excluded() {
        let mut detached = adapter(
            "\\\\.\\DISPLAY3",
            "Virtual Display Driver",
            "Root\\MttVDD",
            &[],
        );
        detached.modes = vec![MonitorInfo::default()];
        let mut attached = detached.clone();
        attached.name = "\\\\.\\DISPLAY4".to_string();
        attached.attached = true;
        let foreign = adapter(
            "\\\\.\\DISPLAY10",
            "GameViewer Virtual Display Adapter",
            "Root\\GameViewerIddDriver",
            &[],
        );
        let adapters = vec![foreign.clone(), detached.clone(), attached.clone()];
        assert_eq!(find_our_adapter(&adapters).unwrap().name, "\\\\.\\DISPLAY4");
        let foreigns = foreign_adapters(&adapters);
        assert_eq!(foreigns.len(), 1);
        assert_eq!(foreigns[0].name, "\\\\.\\DISPLAY10");
    }

    #[test]
    fn orphan_cleanup_never_removes_the_last_screen() {
        let ours_adapters = vec![adapter(
            "\\\\.\\DISPLAY3",
            "Virtual Display Driver",
            "Root\\MttVDD",
            &[],
        )];
        let physical = MonitorRow {
            name: "\\\\.\\DISPLAY1".to_string(),
            desc: "NVIDIA RTX 5070".to_string(),
            id: "PCI\\VEN_10DE".to_string(),
            primary: true,
            monitor: "BOE0D55".to_string(),
            rect: DesktopRect::default(),
        };
        let virtual_only = vec![live("\\\\.\\DISPLAY3", 2560, false)];
        assert!(orphan_detach_targets(&ours_adapters, &virtual_only).is_empty());
        let with_physical = vec![physical.clone(), live("\\\\.\\DISPLAY3", 2560, false)];
        let targets = orphan_detach_targets(&ours_adapters, &with_physical);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].name, "\\\\.\\DISPLAY3");
        let primary_virtual = vec![physical.clone(), live("\\\\.\\DISPLAY3", 0, true)];
        assert!(orphan_detach_targets(&ours_adapters, &primary_virtual).is_empty());
        let foreign_only = vec![
            physical,
            MonitorRow {
                name: "\\\\.\\DISPLAY10".to_string(),
                ..live("\\\\.\\DISPLAY10", 2560, false)
            },
        ];
        assert!(orphan_detach_targets(&ours_adapters, &foreign_only).is_empty());
    }
}
