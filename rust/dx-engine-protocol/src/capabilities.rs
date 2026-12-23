//! Capability negotiation: a small feature set exchanged during the handshake.
//!
//! Both peers send their [`Capabilities`] in `hello`; the active set is the
//! intersection. Unknown feature names from a newer build degrade to
//! [`Feature::Unknown`] and are ignored by [`Capabilities::intersection`].

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// A feature a peer may support; used to gate optional requests/events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    /// Device discovery, ADB, APK/USB driver installation and diagnostics.
    DeviceManagement,
    /// Virtual display attach/detach, VDD install and repair.
    DisplayManagement,
    /// Projection session start/stop and state.
    Projection,
    /// Touch reverse control and input options.
    InputControl,
    /// Settings read/update/reset.
    Settings,
    /// GitHub announcement check, cache and read state.
    Announcements,
    /// Update check, download, verify and install coordination.
    Updates,
    /// Diagnostic requests (link speed, cursor check, device diagnostics).
    Diagnostics,
    /// Engine log retrieval and log events.
    Logs,
    /// Task table, cancel and task answer requests.
    TaskControl,
    /// Engine-initiated ask prompts (`ask_changed` events, `task_answer`).
    Prompts,
    /// Feature name introduced by a newer peer; never advertised by `all()`.
    #[serde(other)]
    Unknown,
}

impl Feature {
    /// All features known to this build, in declaration order.
    pub const ALL: [Feature; 11] = [
        Self::DeviceManagement,
        Self::DisplayManagement,
        Self::Projection,
        Self::InputControl,
        Self::Settings,
        Self::Announcements,
        Self::Updates,
        Self::Diagnostics,
        Self::Logs,
        Self::TaskControl,
        Self::Prompts,
    ];

    /// Wire name (matches its serde representation).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DeviceManagement => "device_management",
            Self::DisplayManagement => "display_management",
            Self::Projection => "projection",
            Self::InputControl => "input_control",
            Self::Settings => "settings",
            Self::Announcements => "announcements",
            Self::Updates => "updates",
            Self::Diagnostics => "diagnostics",
            Self::Logs => "logs",
            Self::TaskControl => "task_control",
            Self::Prompts => "prompts",
            Self::Unknown => "unknown",
        }
    }
}

/// Sorted set of supported [`Feature`]s, serialized as a JSON array.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Capabilities {
    features: BTreeSet<Feature>,
}

impl Capabilities {
    /// Builds a set from any iterator of features.
    #[must_use]
    pub fn new(features: impl IntoIterator<Item = Feature>) -> Self {
        Self {
            features: features.into_iter().collect(),
        }
    }

    /// Every feature known to this build.
    #[must_use]
    pub fn all() -> Self {
        Self::new(Feature::ALL)
    }

    /// No features at all.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Whether `feature` is in the set.
    #[must_use]
    pub fn contains(&self, feature: Feature) -> bool {
        self.features.contains(&feature)
    }

    /// Adds a feature; returns `true` when it was not present before.
    pub fn insert(&mut self, feature: Feature) -> bool {
        self.features.insert(feature)
    }

    /// Number of features in the set.
    #[must_use]
    pub fn len(&self) -> usize {
        self.features.len()
    }

    /// Whether the set is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.features.is_empty()
    }

    /// Iterates the features in sorted order.
    pub fn iter(&self) -> impl Iterator<Item = Feature> + '_ {
        self.features.iter().copied()
    }

    /// Features supported by both peers (excluding [`Feature::Unknown`]).
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Self {
        Self {
            features: self
                .features
                .intersection(&other.features)
                .copied()
                .filter(|feature| *feature != Feature::Unknown)
                .collect(),
        }
    }

    /// Features supported by either peer (excluding [`Feature::Unknown`]).
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            features: self
                .features
                .union(&other.features)
                .copied()
                .filter(|feature| *feature != Feature::Unknown)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_names_match_serde() {
        for feature in Feature::ALL {
            let json = serde_json::to_string(&feature).expect("serialize");
            assert_eq!(json, format!("\"{}\"", feature.as_str()));
            let back: Feature = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(back, feature);
        }
        let unknown: Feature = serde_json::from_str("\"teleportation\"").expect("degrades");
        assert_eq!(unknown, Feature::Unknown);
        assert_eq!(Feature::Unknown.as_str(), "unknown");
    }

    #[test]
    fn json_is_a_sorted_array_and_round_trips() {
        let caps = Capabilities::new([Feature::Logs, Feature::DeviceManagement]);
        let json = serde_json::to_string(&caps).expect("serialize");
        assert_eq!(json, r#"["device_management","logs"]"#);
        let back: Capabilities = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, caps);
        assert_eq!(back.len(), 2);
        assert!(!back.is_empty());
        assert!(back.contains(Feature::Logs));
        assert!(!back.contains(Feature::Updates));
        assert_eq!(
            back.iter().collect::<Vec<_>>(),
            vec![Feature::DeviceManagement, Feature::Logs]
        );
    }

    #[test]
    fn unknown_features_are_ignored_in_negotiation() {
        let peer: Capabilities =
            serde_json::from_str(r#"["logs","teleportation"]"#).expect("deserialize");
        assert!(peer.contains(Feature::Unknown));
        assert_eq!(peer.len(), 2);
        let negotiated = Capabilities::all().intersection(&peer);
        assert!(negotiated.contains(Feature::Logs));
        assert!(!negotiated.contains(Feature::Unknown));
        assert_eq!(negotiated.len(), 1);
        // unknown does not leak through union either
        let merged = Capabilities::empty().union(&peer);
        assert_eq!(merged, Capabilities::new([Feature::Logs]));
    }

    #[test]
    fn all_contains_every_known_feature_once() {
        let all = Capabilities::all();
        assert_eq!(all.len(), Feature::ALL.len());
        assert!(!all.contains(Feature::Unknown));
        for feature in Feature::ALL {
            assert!(all.contains(feature), "{feature:?}");
        }
        assert!(Capabilities::empty().is_empty());
        let mut mutable = Capabilities::empty();
        assert!(mutable.insert(Feature::Updates));
        assert!(!mutable.insert(Feature::Updates));
        assert_eq!(mutable.len(), 1);
    }

    #[test]
    fn intersection_and_union() {
        let left = Capabilities::new([Feature::Logs, Feature::Updates, Feature::Settings]);
        let right = Capabilities::new([Feature::Logs, Feature::Settings, Feature::Prompts]);
        assert_eq!(
            left.intersection(&right),
            Capabilities::new([Feature::Logs, Feature::Settings])
        );
        assert_eq!(
            left.union(&right),
            Capabilities::new([
                Feature::Logs,
                Feature::Updates,
                Feature::Settings,
                Feature::Prompts
            ])
        );
        assert!(left.intersection(&Capabilities::empty()).is_empty());
    }
}
