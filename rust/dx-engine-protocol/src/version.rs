//! Protocol version (`MAJOR.MINOR`) and compatibility negotiation.
//!
//! The protocol version is independent of the application version. Two peers
//! are compatible when they share the major version and the peer's minor
//! version lies in the supported window; the negotiated version is the lower
//! minor. Incompatible peers receive a structured [`VersionConflict`] with an
//! upgrade guidance value (never a ready-made UI sentence).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{ProtocolError, UpgradeGuidance, VersionConflict};

/// Major protocol version implemented by this crate.
pub const PROTOCOL_MAJOR: u16 = 1;
/// Minor protocol version implemented by this crate.
pub const PROTOCOL_MINOR: u16 = 0;
/// Lowest minor version accepted within [`PROTOCOL_MAJOR`].
pub const SUPPORTED_MIN_MINOR: u16 = 0;
/// Highest minor version accepted within [`PROTOCOL_MAJOR`].
pub const SUPPORTED_MAX_MINOR: u16 = 0;

/// Protocol version carried by this build (`1.0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProtocolVersion {
    /// Major version; incompatible changes bump it.
    pub major: u16,
    /// Minor version; backward-compatible additions bump it.
    pub minor: u16,
}

/// The version window one side is able to speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportWindow {
    /// Major version spoken by this side.
    pub major: u16,
    /// Lowest minor version accepted for [`SupportWindow::major`].
    pub min_minor: u16,
    /// Highest minor version accepted for [`SupportWindow::major`].
    pub max_minor: u16,
}

/// Protocol version implemented by this build.
pub const PROTOCOL_VERSION: ProtocolVersion = ProtocolVersion::new(PROTOCOL_MAJOR, PROTOCOL_MINOR);

/// Compatibility window of this build (`1.x` with the minors declared above).
pub const SUPPORT_WINDOW: SupportWindow =
    SupportWindow::new(PROTOCOL_MAJOR, SUPPORTED_MIN_MINOR, SUPPORTED_MAX_MINOR);

/// Result of comparing a peer version against a [`SupportWindow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionCompatibility {
    /// Compatible; `negotiated` is the lower minor of both sides.
    Compatible {
        /// Version both sides use for the rest of the connection.
        negotiated: ProtocolVersion,
    },
    /// Same major version, but the peer minor is newer than supported here.
    PeerTooNew,
    /// Same major version, but the peer minor is older than supported here.
    PeerTooOld,
    /// Different major versions; the peers cannot talk at all.
    MajorMismatch,
}

/// Error returned when a version string cannot be parsed as `MAJOR.MINOR`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionParseError {
    /// The rejected input text.
    pub input: String,
}

impl fmt::Display for VersionParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid protocol version {:?} (expected MAJOR.MINOR, e.g. 1.0)",
            self.input
        )
    }
}

impl std::error::Error for VersionParseError {}

impl ProtocolVersion {
    /// Builds a version from its two components.
    #[must_use]
    pub const fn new(major: u16, minor: u16) -> Self {
        Self { major, minor }
    }

    /// Parses `MAJOR.MINOR` (decimal digits, one dot, no sign or whitespace).
    pub fn parse(text: &str) -> Result<Self, VersionParseError> {
        let rejected = || VersionParseError {
            input: text.to_string(),
        };
        let (major, minor) = text.split_once('.').ok_or_else(rejected)?;
        if major.is_empty()
            || minor.is_empty()
            || !major.bytes().all(|b| b.is_ascii_digit())
            || !minor.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(rejected());
        }
        let major = major.parse::<u16>().map_err(|_| rejected())?;
        let minor = minor.parse::<u16>().map_err(|_| rejected())?;
        Ok(Self { major, minor })
    }

    /// Classifies `peer` against this build's [`SUPPORT_WINDOW`].
    #[must_use]
    pub const fn compatibility_with(self, peer: Self) -> VersionCompatibility {
        SUPPORT_WINDOW.classify(peer)
    }

    /// Negotiates with `peer` using this build's [`SUPPORT_WINDOW`].
    pub fn negotiate(self, peer: Self) -> Result<Self, VersionConflict> {
        SUPPORT_WINDOW.negotiate(peer)
    }
}

impl fmt::Display for ProtocolVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

impl FromStr for ProtocolVersion {
    type Err = VersionParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<String> for ProtocolVersion {
    type Error = VersionParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<ProtocolVersion> for String {
    fn from(value: ProtocolVersion) -> Self {
        value.to_string()
    }
}

impl SupportWindow {
    /// Builds a compatibility window.
    ///
    /// The window is meaningful only when `min_minor <= max_minor`; callers
    /// with an inverted window simply get "too new" for every peer minor, and
    /// [`SupportWindow::negotiate`] rejects it explicitly.
    #[must_use]
    pub const fn new(major: u16, min_minor: u16, max_minor: u16) -> Self {
        Self {
            major,
            min_minor,
            max_minor,
        }
    }

    /// The local version reported in conflicts: the highest supported minor.
    #[must_use]
    pub const fn local_version(self) -> ProtocolVersion {
        ProtocolVersion::new(self.major, self.max_minor)
    }

    /// Classifies a peer version against this window.
    #[must_use]
    pub const fn classify(self, peer: ProtocolVersion) -> VersionCompatibility {
        if peer.major != self.major {
            return VersionCompatibility::MajorMismatch;
        }
        if peer.minor > self.max_minor {
            return VersionCompatibility::PeerTooNew;
        }
        if peer.minor < self.min_minor {
            return VersionCompatibility::PeerTooOld;
        }
        let negotiated_minor = if peer.minor < self.max_minor {
            peer.minor
        } else {
            self.max_minor
        };
        VersionCompatibility::Compatible {
            negotiated: ProtocolVersion::new(self.major, negotiated_minor),
        }
    }

    /// Negotiates a peer version; on incompatibility returns the structured
    /// conflict with upgrade guidance.
    pub fn negotiate(self, peer: ProtocolVersion) -> Result<ProtocolVersion, VersionConflict> {
        match self.classify(peer) {
            VersionCompatibility::Compatible { negotiated } => Ok(negotiated),
            VersionCompatibility::PeerTooNew => Err(VersionConflict {
                local: self.local_version(),
                peer,
                guidance: UpgradeGuidance::UpgradeApplication,
            }),
            VersionCompatibility::PeerTooOld => Err(VersionConflict {
                local: self.local_version(),
                peer,
                guidance: UpgradeGuidance::UpgradePeer,
            }),
            VersionCompatibility::MajorMismatch => Err(VersionConflict {
                local: self.local_version(),
                peer,
                guidance: UpgradeGuidance::IncompatibleBuilds,
            }),
        }
    }
}

impl VersionCompatibility {
    /// `true` for [`VersionCompatibility::Compatible`].
    #[must_use]
    pub const fn is_compatible(self) -> bool {
        matches!(self, Self::Compatible { .. })
    }

    /// Upgrade guidance for this comparison; `None` when compatible.
    #[must_use]
    pub const fn guidance(self) -> Option<UpgradeGuidance> {
        match self {
            Self::Compatible { .. } => None,
            Self::PeerTooNew => Some(UpgradeGuidance::UpgradeApplication),
            Self::PeerTooOld => Some(UpgradeGuidance::UpgradePeer),
            Self::MajorMismatch => Some(UpgradeGuidance::IncompatibleBuilds),
        }
    }
}

/// Negotiated version from a peer, or a `version_incompatible` protocol error.
pub fn check_peer_version(peer: ProtocolVersion) -> Result<ProtocolVersion, ProtocolError> {
    SUPPORT_WINDOW
        .negotiate(peer)
        .map_err(ProtocolError::version_incompatible)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_are_consistent() {
        assert_eq!(PROTOCOL_VERSION, ProtocolVersion::new(1, 0));
        assert_eq!(SUPPORT_WINDOW.major, PROTOCOL_MAJOR);
        assert_eq!(SUPPORT_WINDOW.min_minor, SUPPORTED_MIN_MINOR);
        assert_eq!(SUPPORT_WINDOW.max_minor, SUPPORTED_MAX_MINOR);
        assert_eq!(SUPPORT_WINDOW.local_version(), PROTOCOL_VERSION);
    }

    #[test]
    fn parse_and_display_round_trip() {
        for text in ["1.0", "0.0", "2.17", "65535.65535"] {
            let parsed = ProtocolVersion::parse(text).expect("valid");
            assert_eq!(parsed.to_string(), text);
            assert_eq!(text.parse::<ProtocolVersion>().expect("valid"), parsed);
        }
    }

    #[test]
    fn parse_rejects_malformed_versions() {
        for text in [
            "", "1", "1.", ".1", "1.0.0", " 1.0", "1.0 ", "1.0\n", "-1.0", "+1.0", "a.b", "1.-1",
            "70000.0", "1..0",
        ] {
            assert!(
                ProtocolVersion::parse(text).is_err(),
                "{text:?} must be rejected"
            );
        }
        let err = ProtocolVersion::parse("nope").expect_err("rejected");
        assert!(err.to_string().contains("nope"));
    }

    #[test]
    fn serde_uses_major_minor_string() {
        let version = ProtocolVersion::new(1, 0);
        let json = serde_json::to_string(&version).expect("serialize");
        assert_eq!(json, "\"1.0\"");
        let back: ProtocolVersion = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, version);
        assert!(serde_json::from_str::<ProtocolVersion>("\"1\"").is_err());
    }

    #[test]
    fn default_window_matrix() {
        // local = 1.0, supported window = major 1, minors [0, 0]
        let local = PROTOCOL_VERSION;
        assert_eq!(
            local.compatibility_with(ProtocolVersion::new(1, 0)),
            VersionCompatibility::Compatible {
                negotiated: ProtocolVersion::new(1, 0)
            }
        );
        assert_eq!(
            local.compatibility_with(ProtocolVersion::new(1, 1)),
            VersionCompatibility::PeerTooNew
        );
        assert_eq!(
            local.compatibility_with(ProtocolVersion::new(0, 0)),
            VersionCompatibility::MajorMismatch
        );
        assert_eq!(
            local.compatibility_with(ProtocolVersion::new(2, 0)),
            VersionCompatibility::MajorMismatch
        );
        assert_eq!(
            local.negotiate(ProtocolVersion::new(1, 0)).expect("ok"),
            ProtocolVersion::new(1, 0)
        );
        let conflict = local
            .negotiate(ProtocolVersion::new(1, 1))
            .expect_err("incompatible");
        assert_eq!(conflict.local, ProtocolVersion::new(1, 0));
        assert_eq!(conflict.peer, ProtocolVersion::new(1, 1));
        assert_eq!(conflict.guidance, UpgradeGuidance::UpgradeApplication);
    }

    #[test]
    fn wider_window_negotiation_matrix() {
        let window = SupportWindow::new(1, 1, 3);
        // compatible: peer minors inside [1, 3], negotiated = lower minor
        for minor in 1..=3 {
            let peer = ProtocolVersion::new(1, minor);
            let expected = ProtocolVersion::new(1, minor);
            assert_eq!(
                window.classify(peer),
                VersionCompatibility::Compatible {
                    negotiated: expected
                }
            );
            assert_eq!(window.negotiate(peer).expect("compatible"), expected);
        }
        // peer too old
        let old = ProtocolVersion::new(1, 0);
        assert_eq!(window.classify(old), VersionCompatibility::PeerTooOld);
        let conflict = window.negotiate(old).expect_err("too old");
        assert_eq!(conflict.local, ProtocolVersion::new(1, 3));
        assert_eq!(conflict.peer, old);
        assert_eq!(conflict.guidance, UpgradeGuidance::UpgradePeer);
        // peer too new
        let new = ProtocolVersion::new(1, 4);
        assert_eq!(window.classify(new), VersionCompatibility::PeerTooNew);
        assert_eq!(
            window.negotiate(new).expect_err("too new").guidance,
            UpgradeGuidance::UpgradeApplication
        );
        // major mismatch
        for major in [0u16, 2] {
            let peer = ProtocolVersion::new(major, 2);
            assert_eq!(window.classify(peer), VersionCompatibility::MajorMismatch);
            assert_eq!(
                window.negotiate(peer).expect_err("major").guidance,
                UpgradeGuidance::IncompatibleBuilds
            );
        }
    }

    #[test]
    fn guidance_values() {
        assert_eq!(
            VersionCompatibility::PeerTooNew.guidance(),
            Some(UpgradeGuidance::UpgradeApplication)
        );
        assert_eq!(
            VersionCompatibility::PeerTooOld.guidance(),
            Some(UpgradeGuidance::UpgradePeer)
        );
        assert_eq!(
            VersionCompatibility::MajorMismatch.guidance(),
            Some(UpgradeGuidance::IncompatibleBuilds)
        );
        assert_eq!(
            VersionCompatibility::Compatible {
                negotiated: PROTOCOL_VERSION
            }
            .guidance(),
            None
        );
        assert!(VersionCompatibility::Compatible {
            negotiated: PROTOCOL_VERSION
        }
        .is_compatible());
    }

    #[test]
    fn check_peer_version_maps_to_protocol_error() {
        assert_eq!(
            check_peer_version(ProtocolVersion::new(1, 0)).expect("compatible"),
            ProtocolVersion::new(1, 0)
        );
        let err = check_peer_version(ProtocolVersion::new(2, 0)).expect_err("incompatible");
        assert_eq!(err.code, crate::error::ErrorCode::VersionIncompatible);
        let context = err.context.expect("context");
        assert_eq!(
            context.version.expect("conflict").guidance,
            UpgradeGuidance::IncompatibleBuilds
        );
    }
}
